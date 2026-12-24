use crate::http::{clean_error, request_with_retry, HttpError};
use crate::model::{EndpointConfig, SearchRequest, SearchResponse, SearchResult, SourceStatus};
use crate::util::{
    build_id, build_magnet, clamp_limit, clean_magnet, clean_metadata_query, clean_title,
    detect_category, enrich_result, extract_info_hash, extract_seeders, extract_size_bytes,
    format_date, html_unescape, imdb_id, normalize_category, normalize_hash, normalize_title,
    parse_date, parse_format, parse_quality, parse_release_year, parse_season_only, parse_year,
    replace_imdb_id, season_episode, strip_year_from_query, title_matches_query, url_encode,
};
use chrono::{TimeZone, Utc};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use url::Url;

const DEFAULT_CINEMETA_URL: &str = "https://v3-cinemeta.strem.io";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Torrentio,
    Eztv,
    InternetArchive,
    TorrentsCsv,
    Knaben,
    Apibay,
    Prowlarr,
    Jackett,
    Torznab,
}

#[derive(Clone)]
struct Job {
    name: String,
    kind: Kind,
    url: String,
    key: String,
    configured: bool,
}

#[derive(Default)]
struct ProviderOutcome {
    name: String,
    results: Vec<SearchResult>,
    error: Option<String>,
    elapsed_ms: i64,
}

// ---------------- Circuit Breaker ----------------

struct CircuitState {
    failures: usize,
    opened_at: Option<Instant>,
}

fn breaker_map() -> &'static Mutex<HashMap<String, CircuitState>> {
    static MAP: OnceLock<Mutex<HashMap<String, CircuitState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_local_test_url(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")
}

fn breaker_allow(key: &str, url: &str) -> bool {
    if is_local_test_url(url) {
        return true;
    }
    let mut map = breaker_map().lock().unwrap();
    let Some(state) = map.get_mut(key) else {
        return true;
    };
    let Some(opened_at) = state.opened_at else {
        return true;
    };
    if opened_at.elapsed() >= Duration::from_secs(30) {
        // Half-open probe.
        state.opened_at = None;
        state.failures = 3;
        return true;
    }
    false
}

fn breaker_record_success(key: &str, url: &str) {
    if is_local_test_url(url) {
        return;
    }
    let mut map = breaker_map().lock().unwrap();
    map.remove(key);
}

fn breaker_record_failure(key: &str, url: &str) {
    if is_local_test_url(url) {
        return;
    }
    let mut map = breaker_map().lock().unwrap();
    let entry = map.entry(key.to_string()).or_insert(CircuitState {
        failures: 0,
        opened_at: None,
    });
    entry.failures += 1;
    if entry.failures >= 4 {
        entry.opened_at = Some(Instant::now());
    }
}

// ---------------- Search Cache ----------------

struct CacheEntry {
    response: SearchResponse,
    expires_at: Instant,
}

fn search_cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_get(key: &str) -> Option<SearchResponse> {
    let mut cache = search_cache().lock().unwrap();
    let entry = cache.get(key)?;
    if Instant::now() >= entry.expires_at {
        cache.remove(key);
        return None;
    }
    let mut resp = entry.response.clone();
    resp.cached = true;
    Some(resp)
}

fn cache_put(key: String, response: SearchResponse) {
    let mut cache = search_cache().lock().unwrap();
    if cache.len() >= 64 {
        let now = Instant::now();
        cache.retain(|_, v| v.expires_at > now);
        if cache.len() >= 64 {
            if let Some(first) = cache.keys().next().cloned() {
                cache.remove(&first);
            }
        }
    }
    cache.insert(
        key,
        CacheEntry {
            response,
            expires_at: Instant::now() + Duration::from_secs(60),
        },
    );
}

// ---------------- Progressive Search Sessions ----------------

struct SearchSession {
    cancel: Arc<AtomicBool>,
    snapshot: Mutex<SearchResponse>,
    created_at: Instant,
    finished_at: Mutex<Option<Instant>>,
}

fn sessions() -> &'static Mutex<HashMap<String, Arc<SearchSession>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Arc<SearchSession>>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_search_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("s-{}", n)
}

fn cleanup_sessions() {
    let mut map = sessions().lock().unwrap();
    let now = Instant::now();
    map.retain(|_, session| {
        let finished = *session.finished_at.lock().unwrap();
        match finished {
            Some(at) => now.duration_since(at) < Duration::from_secs(60),
            None => now.duration_since(session.created_at) < Duration::from_secs(120),
        }
    });
}

// ---------------- Public Entrypoints ----------------

pub fn handle_search(request: &Value) -> Result<SearchResponse, String> {
    let session = create_search_session(request)?;
    loop {
        let snapshot = session.snapshot.lock().unwrap().clone();
        if !snapshot.in_progress {
            return Ok(snapshot);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn handle_start_search(request: &Value) -> Result<SearchResponse, String> {
    let session = create_search_session(request)?;
    let snapshot = session.snapshot.lock().unwrap().clone();
    Ok(snapshot)
}

pub fn handle_poll_search(request: &Value) -> Result<SearchResponse, String> {
    let search_id = request
        .get("searchId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if search_id.is_empty() {
        return Err("Missing search ID.".into());
    }
    let session = {
        let map = sessions().lock().unwrap();
        map.get(search_id).cloned()
    };
    let Some(session) = session else {
        return Err("Search session expired or not found.".into());
    };
    let snapshot = session.snapshot.lock().unwrap().clone();
    Ok(snapshot)
}

pub fn handle_cancel_search(request: &Value) -> Result<bool, String> {
    let search_id = request
        .get("searchId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if search_id.is_empty() {
        return Ok(false);
    }
    let session = {
        let map = sessions().lock().unwrap();
        map.get(search_id).cloned()
    };
    let Some(session) = session else {
        return Ok(false);
    };
    session.cancel.store(true, Ordering::Relaxed);
    {
        let mut snap = session.snapshot.lock().unwrap();
        snap.cancelled = true;
    }
    Ok(true)
}

fn create_search_session(request: &Value) -> Result<Arc<SearchSession>, String> {
    cleanup_sessions();

    let req: SearchRequest = serde_json::from_value(request.clone())
        .map_err(|_| "Invalid search request.".to_string())?;
    let query = req.query.trim().to_string();
    if query.is_empty() {
        return Err("Enter something to search for.".into());
    }
    if query.chars().count() > 200 {
        return Err("The search query is too long.".into());
    }
    let category = normalize_category(&req.category).to_string();
    let limit = clamp_limit(req.limit);
    let timeout = Duration::from_millis(if req.timeout_ms == 0 {
        12_000
    } else {
        req.timeout_ms.clamp(1_000, 30_000)
    });

    let torrentio_url = normalize_torrentio_base(&req.torrentio_url);
    let cinemeta_url = if req.cinemeta_url.trim().is_empty() {
        DEFAULT_CINEMETA_URL.to_string()
    } else {
        req.cinemeta_url.trim().trim_end_matches('/').to_string()
    };
    let eztv_url = req.eztv_url.trim().trim_end_matches('/').to_string();
    let archive_url = req
        .internet_archive_url
        .trim()
        .trim_end_matches('/')
        .to_string();
    let torrents_csv_url = req
        .torrents_csv_url
        .trim()
        .trim_end_matches('/')
        .to_string();
    let knaben_url = req.knaben_url.trim().trim_end_matches('/').to_string();
    let apibay_url = req.apibay_url.trim().trim_end_matches('/').to_string();

    let mut jobs: Vec<Job> = Vec::new();
    jobs.push(Job {
        name: "torrentio".into(),
        kind: Kind::Torrentio,
        url: torrentio_url.clone(),
        key: String::new(),
        configured: !torrentio_url.is_empty(),
    });
    jobs.push(Job {
        name: "eztv".into(),
        kind: Kind::Eztv,
        url: eztv_url.clone(),
        key: String::new(),
        configured: !eztv_url.is_empty(),
    });
    jobs.push(Job {
        name: "internetarchive".into(),
        kind: Kind::InternetArchive,
        url: archive_url.clone(),
        key: String::new(),
        configured: !archive_url.is_empty(),
    });
    jobs.push(Job {
        name: "torrents-csv".into(),
        kind: Kind::TorrentsCsv,
        url: torrents_csv_url.clone(),
        key: String::new(),
        configured: !torrents_csv_url.is_empty(),
    });
    jobs.push(Job {
        name: "knaben".into(),
        kind: Kind::Knaben,
        url: knaben_url.clone(),
        key: String::new(),
        configured: !knaben_url.is_empty(),
    });
    jobs.push(Job {
        name: "apibay".into(),
        kind: Kind::Apibay,
        url: apibay_url.clone(),
        key: String::new(),
        configured: !apibay_url.is_empty(),
    });
    push_endpoint_job(&mut jobs, "prowlarr", Kind::Prowlarr, req.prowlarr.as_ref());
    push_endpoint_job(&mut jobs, "jackett", Kind::Jackett, req.jackett.as_ref());
    for endpoint in &req.torznab {
        let name = if endpoint.name.trim().is_empty() {
            "torznab".to_string()
        } else {
            endpoint.name.trim().to_string()
        };
        let configured = !endpoint.url.trim().is_empty() && !endpoint.api_key.trim().is_empty();
        jobs.push(Job {
            name,
            kind: Kind::Torznab,
            url: endpoint.url.trim().to_string(),
            key: endpoint.api_key.trim().to_string(),
            configured,
        });
    }

    let cache_key = build_cache_key(&query, &category, limit, &jobs);
    let search_id = next_search_id();

    if !req.bypass_cache {
        if let Some(mut cached) = cache_get(&cache_key) {
            cached.search_id = search_id.clone();
            cached.in_progress = false;
            cached.cancelled = false;
            let session = Arc::new(SearchSession {
                cancel: Arc::new(AtomicBool::new(false)),
                snapshot: Mutex::new(cached),
                created_at: Instant::now(),
                finished_at: Mutex::new(Some(Instant::now())),
            });
            sessions().lock().unwrap().insert(search_id, session.clone());
            return Ok(session);
        }
    }

    let mut initial_statuses: Vec<SourceStatus> = Vec::new();
    let mut runnable_jobs: Vec<Job> = Vec::new();
    let mut configured_count = 0usize;

    for job in jobs {
        if !job.configured {
            initial_statuses.push(SourceStatus {
                name: job.name,
                configured: false,
                ok: false,
                error: "disabled".into(),
                elapsed_ms: 0,
                count: 0,
                pending: false,
                circuit_open: false,
            });
            continue;
        }
        configured_count += 1;
        let bkey = format!("{}|{}", job.name, job.url);
        if !breaker_allow(&bkey, &job.url) {
            initial_statuses.push(SourceStatus {
                name: job.name,
                configured: true,
                ok: false,
                error: "temporarily paused after repeated failures".into(),
                elapsed_ms: 0,
                count: 0,
                pending: false,
                circuit_open: true,
            });
            continue;
        }
        initial_statuses.push(SourceStatus {
            name: job.name.clone(),
            configured: true,
            ok: false,
            error: String::new(),
            elapsed_ms: 0,
            count: 0,
            pending: true,
            circuit_open: false,
        });
        runnable_jobs.push(job);
    }

    initial_statuses.sort_by(|a, b| a.name.cmp(&b.name));
    let completed_initial = configured_count.saturating_sub(runnable_jobs.len());
    let in_progress_initial = !runnable_jobs.is_empty();

    let initial_response = SearchResponse {
        search_id: search_id.clone(),
        query: query.clone(),
        category: category.clone(),
        results: Vec::new(),
        sources: initial_statuses,
        partial: false,
        cached: false,
        in_progress: in_progress_initial,
        cancelled: false,
        completed_sources: completed_initial,
        total_sources: configured_count,
        took_ms: 0,
    };

    let session = Arc::new(SearchSession {
        cancel: Arc::new(AtomicBool::new(false)),
        snapshot: Mutex::new(initial_response),
        created_at: Instant::now(),
        finished_at: Mutex::new(if in_progress_initial {
            None
        } else {
            Some(Instant::now())
        }),
    });
    sessions()
        .lock()
        .unwrap()
        .insert(search_id.clone(), session.clone());

    if !runnable_jobs.is_empty() {
        let session_bg = session.clone();
        std::thread::spawn(move || {
            run_search_coordinator(
                session_bg,
                runnable_jobs,
                query,
                category,
                limit,
                timeout,
                cinemeta_url,
                cache_key,
                configured_count,
            );
        });
    }

    Ok(session)
}

#[allow(clippy::too_many_arguments)]
fn run_search_coordinator(
    session: Arc<SearchSession>,
    jobs: Vec<Job>,
    query: String,
    category: String,
    limit: usize,
    timeout: Duration,
    cinemeta_url: String,
    cache_key: String,
    total_configured: usize,
) {
    let started = Instant::now();
    let total = jobs.len();
    // One shared metadata pass: Torrentio, EZTV and the title-based providers
    // all use the same cached result.
    let search_query = resolve_search_phrase(
        &cinemeta_url,
        &query,
        timeout.min(Duration::from_secs(4)),
        Some(session.cancel.as_ref()),
    );
    let (tx, rx) = mpsc::channel::<ProviderOutcome>();
    // Provider requests share what is left of the search budget after the
    // metadata pass, so no request outlives the window the UI waits for.
    let per_request_timeout = timeout
        .saturating_sub(started.elapsed())
        .min(Duration::from_secs(10))
        .max(Duration::from_secs(3));
    let active_sem = Arc::new(Mutex::new(0usize));
    let max_conc = 6usize;

    for job in jobs {
        let tx = tx.clone();
        let query = query.clone();
        let search_query = search_query.clone();
        let category = category.clone();
        let cinemeta_url = cinemeta_url.clone();
        let cancel = session.cancel.clone();
        let sem = active_sem.clone();

        std::thread::spawn(move || {
            // Bounded concurrency guard.
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(ProviderOutcome {
                        name: job.name,
                        results: Vec::new(),
                        error: Some("Search cancelled.".into()),
                        elapsed_ms: 0,
                    });
                    return;
                }
                {
                    let mut count = sem.lock().unwrap();
                    if *count < max_conc {
                        *count += 1;
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(15));
            }

            let provider_started = Instant::now();
            let bkey = format!("{}|{}", job.name, job.url);
            // Torrentio and EZTV take the IMDb ID directly; every other source
            // is a title search and gets the resolved title instead.
            let text: &str = match job.kind {
                Kind::Torrentio | Kind::Eztv => &query,
                _ => &search_query,
            };
            let result = match job.kind {
                Kind::Torrentio => search_torrentio(
                    &job.url,
                    &cinemeta_url,
                    &query,
                    &category,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::Eztv => search_eztv(
                    &job.url,
                    &cinemeta_url,
                    &query,
                    &category,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::InternetArchive => search_internet_archive(
                    &job.url,
                    text,
                    &category,
                    limit,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::TorrentsCsv => search_torrents_csv(
                    &job.url,
                    text,
                    limit,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::Knaben => search_knaben(
                    &job.url,
                    text,
                    &category,
                    limit,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::Apibay => search_apibay(
                    &job.url,
                    text,
                    &category,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::Prowlarr => search_prowlarr(
                    &job.url,
                    &job.key,
                    text,
                    &category,
                    limit,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::Jackett => search_torznab(
                    &job.url,
                    &job.key,
                    &job.name,
                    true,
                    text,
                    &category,
                    limit,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
                Kind::Torznab => search_torznab(
                    &job.url,
                    &job.key,
                    &job.name,
                    false,
                    text,
                    &category,
                    limit,
                    per_request_timeout,
                    Some(cancel.as_ref()),
                ),
            };

            {
                let mut count = sem.lock().unwrap();
                *count = count.saturating_sub(1);
            }

            let cancelled = cancel.load(Ordering::Relaxed);
            let outcome = match result {
                Ok(results) => {
                    breaker_record_success(&bkey, &job.url);
                    ProviderOutcome {
                        name: job.name,
                        results,
                        error: None,
                        elapsed_ms: provider_started.elapsed().as_millis() as i64,
                    }
                }
                Err(error) => {
                    if !cancelled && error != "Search cancelled." {
                        breaker_record_failure(&bkey, &job.url);
                    }
                    ProviderOutcome {
                        name: job.name,
                        results: Vec::new(),
                        error: Some(clean_error(&error)),
                        elapsed_ms: provider_started.elapsed().as_millis() as i64,
                    }
                }
            };
            let _ = tx.send(outcome);
        });
    }
    drop(tx);

    let deadline = Instant::now() + timeout;
    let mut received = 0usize;
    let mut accumulated: Vec<SearchResult> = Vec::new();
    let mut provider_counts: HashMap<String, usize> = HashMap::new();

    while received < total {
        if session.cancel.load(Ordering::Relaxed) {
            break;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        let slice = remaining.min(Duration::from_millis(80));
        match rx.recv_timeout(slice) {
            Ok(mut outcome) => {
                received += 1;
                let normalized_items =
                    normalize_outcome_results(&mut outcome, &search_query, &category);
                let count = normalized_items.len();
                provider_counts.insert(outcome.name.clone(), count);
                accumulated.extend(normalized_items);

                let mut snap = session.snapshot.lock().unwrap();
                for st in snap.sources.iter_mut() {
                    if st.name == outcome.name {
                        st.pending = false;
                        st.ok = outcome.error.is_none();
                        st.error = outcome.error.clone().unwrap_or_default();
                        st.elapsed_ms = outcome.elapsed_ms;
                        st.count = if st.ok { count } else { 0 };
                    }
                }
                let mut deduped = deduplicate(accumulated.clone());
                sort_results(&mut deduped);
                if deduped.len() > limit {
                    deduped.truncate(limit);
                }
                snap.results = deduped;
                snap.completed_sources = snap
                    .sources
                    .iter()
                    .filter(|s| s.configured && !s.pending)
                    .count();
                snap.total_sources = total_configured;
                snap.took_ms = started.elapsed().as_millis() as i64;
                snap.partial = compute_partial(&snap.sources);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let was_cancelled = session.cancel.load(Ordering::Relaxed);
    let final_snapshot = {
        let mut snap = session.snapshot.lock().unwrap();
        let elapsed = started.elapsed().as_millis() as i64;
        for st in snap.sources.iter_mut() {
            if st.configured && st.pending {
                st.pending = false;
                st.ok = false;
                st.error = if was_cancelled {
                    "cancelled".into()
                } else {
                    "search timed out".into()
                };
                st.elapsed_ms = elapsed;
                st.count = 0;
            }
        }
        let mut deduped = deduplicate(accumulated);
        sort_results(&mut deduped);
        if deduped.len() > limit {
            deduped.truncate(limit);
        }
        snap.results = deduped;
        snap.in_progress = false;
        snap.cancelled = was_cancelled;
        snap.completed_sources = snap
            .sources
            .iter()
            .filter(|s| s.configured && !s.pending)
            .count();
        snap.total_sources = total_configured;
        snap.took_ms = elapsed;
        snap.partial = compute_partial(&snap.sources);
        snap.clone()
    };

    *session.finished_at.lock().unwrap() = Some(Instant::now());

    let any_ok = final_snapshot
        .sources
        .iter()
        .any(|s| s.configured && s.ok);
    if !was_cancelled && any_ok && !final_snapshot.partial {
        cache_put(cache_key, final_snapshot);
    }
}

fn compute_partial(sources: &[SourceStatus]) -> bool {
    let mut any_ok = false;
    let mut any_failed = false;
    for status in sources {
        if !status.configured || status.pending {
            continue;
        }
        if status.ok {
            any_ok = true;
        } else {
            any_failed = true;
        }
    }
    any_ok && any_failed
}

fn normalize_outcome_results(
    outcome: &mut ProviderOutcome,
    query: &str,
    category: &str,
) -> Vec<SearchResult> {
    let (query_season, query_episode) = season_episode(query);
    let query_season_only = if query_season == 0 {
        parse_season_only(query)
    } else {
        0
    };
    let mut out = Vec::new();
    for mut item in outcome.results.drain(..) {
        item.title = clean_title(&item.title);
        if item.title.is_empty() {
            continue;
        }
        if item.source.trim().is_empty() {
            item.source = outcome.name.clone();
        }
        if !item.magnet.is_empty() {
            item.magnet = clean_magnet(&item.magnet);
        }
        if item.info_hash.is_empty() {
            item.info_hash = extract_info_hash(&item.magnet).to_lowercase();
        } else {
            item.info_hash = normalize_hash(&item.info_hash);
        }
        if item.magnet.is_empty() && !item.info_hash.is_empty() {
            item.magnet = build_magnet(&item.info_hash, &item.title, &[]);
        }
        if item.magnet.is_empty() && item.torrent_url.is_empty() {
            continue;
        }
        if item.category == "all" || item.category.is_empty() {
            item.category = detect_category(&item.title, "").to_string();
        }
        if category != "all" && item.category != "all" && item.category != category {
            continue;
        }
        enrich_result(&mut item);
        if query_season > 0 && query_episode > 0 {
            if item.season > 0
                && item.episode > 0
                && (item.season != query_season || item.episode != query_episode)
            {
                continue;
            }
            if item.season > 0 && item.episode == 0 && item.season != query_season {
                continue;
            }
        } else if query_season_only > 0 && item.season > 0 && item.season != query_season_only {
            continue;
        }
        item.score = score_result(&item, query, category);
        if item.id.is_empty() {
            item.id = build_id(&[
                &item.source,
                &item.info_hash,
                &item.magnet,
                &item.torrent_url,
                &item.title,
                &item.size_bytes.to_string(),
            ]);
        }
        out.push(item);
    }
    out
}

fn build_cache_key(query: &str, category: &str, limit: usize, jobs: &[Job]) -> String {
    let mut parts = vec![
        query.to_lowercase(),
        category.to_string(),
        limit.to_string(),
    ];
    for job in jobs {
        if job.configured {
            parts.push(format!("{}={}", job.name, job.url));
        }
    }
    parts.join("\x00")
}

fn push_endpoint_job(jobs: &mut Vec<Job>, name: &str, kind: Kind, config: Option<&EndpointConfig>) {
    let url = config.map(|c| c.url.trim().to_string()).unwrap_or_default();
    let key = config
        .map(|c| c.api_key.trim().to_string())
        .unwrap_or_default();
    jobs.push(Job {
        name: name.into(),
        kind,
        configured: !url.is_empty() && !key.is_empty(),
        url,
        key,
    });
}

fn normalize_torrentio_base(raw: &str) -> String {
    let mut trimmed = raw.trim().trim_end_matches('/').to_string();
    if trimmed.to_lowercase().ends_with("/manifest.json") {
        let len = trimmed.len() - "/manifest.json".len();
        trimmed.truncate(len);
        trimmed = trimmed.trim_end_matches('/').to_string();
    }
    trimmed
}

fn append_query(base: &str, params: &[(&str, &str)]) -> Result<String, String> {
    let mut url = Url::parse(base).map_err(|_| "Invalid source URL.".to_string())?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in params {
            query.append_pair(key, value);
        }
    }
    Ok(url.to_string())
}

fn user_agent() -> &'static str {
    "CineBridge-Android/1.0"
}

// ---------------- Shared Cinemeta Resolver ----------------

#[derive(Clone)]
struct CinemetaItem {
    id: String,
    imdb_id: String,
    name: String,
    release_info: String,
    kind: String,
}

struct CinemetaCacheEntry {
    items: Vec<CinemetaItem>,
    expires_at: Instant,
}

fn cinemeta_cache() -> &'static Mutex<HashMap<String, CinemetaCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CinemetaCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn search_cinemeta(
    cinemeta_base: &str,
    query: &str,
    media_type: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<CinemetaItem>, String> {
    let key = format!(
        "{}\x00{}\x00{}",
        cinemeta_base,
        media_type,
        query.to_lowercase()
    );
    {
        let mut cache = cinemeta_cache().lock().unwrap();
        if let Some(entry) = cache.get(&key) {
            if Instant::now() < entry.expires_at {
                return Ok(entry.items.clone());
            }
            cache.remove(&key);
        }
    }

    let encoded: String = query
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{:02X}", byte)
            }
        })
        .collect();
    let url = format!(
        "{}/catalog/{}/top/search={}.json",
        cinemeta_base.trim_end_matches('/'),
        media_type,
        encoded
    );
    let response = request_with_retry(
        "GET",
        &url,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "Cinemeta",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let mut items = Vec::new();
    if let Some(metas) = data.get("metas").and_then(|v| v.as_array()) {
        for meta in metas {
            let mut id = value_str(meta, "imdb_id").trim().to_lowercase();
            if id.is_empty() {
                id = value_str(meta, "id").trim().to_lowercase();
            }
            if !id.starts_with("tt") {
                continue;
            }
            let name = value_str(meta, "name").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let kind = {
                let raw = value_str(meta, "type").trim().to_string();
                if raw.is_empty() {
                    media_type.to_string()
                } else {
                    raw
                }
            };
            items.push(CinemetaItem {
                id: id.clone(),
                imdb_id: id,
                name,
                release_info: value_str(meta, "releaseInfo").trim().to_string(),
                kind,
            });
        }
    }

    let mut cache = cinemeta_cache().lock().unwrap();
    if cache.len() >= 256 {
        let now = Instant::now();
        cache.retain(|_, v| v.expires_at > now);
        if cache.len() >= 256 {
            if let Some(k) = cache.keys().next().cloned() {
                cache.remove(&k);
            }
        }
    }
    cache.insert(
        key,
        CinemetaCacheEntry {
            items: items.clone(),
            expires_at: Instant::now() + Duration::from_secs(600),
        },
    );
    Ok(items)
}

/// Resolves the real metadata (name, year, type) of an IMDb ID. Torrentio
/// ignores the media type in the stream URL: `/stream/movie/tt...json` returns
/// the same streams as the series path, so an unverified ID can label a series
/// as a movie (and vice versa). One cheap metadata lookup fixes the type, the
/// title and the release year at the same time.
fn resolve_imdb_target(
    cinemeta_base: &str,
    imdb: &str,
    _category: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Option<CinemetaItem>, String> {
    let cache_key = format!("imdb\x00{}\x00{}", cinemeta_base, imdb);
    {
        let mut cache = cinemeta_cache().lock().unwrap();
        if let Some(entry) = cache.get(&cache_key) {
            if Instant::now() < entry.expires_at {
                return Ok(entry.items.first().cloned());
            }
            cache.remove(&cache_key);
        }
    }

    // Series first: Cinemeta occasionally holds a conflicting movie stub for a
    // series ID (tt0903747 resolves to an unrelated "Mirror (1975)" movie), and
    // the reverse case does not occur. A real movie ID simply has no series
    // entry, so the movie lookup runs only for actual movies.
    let order: [&str; 2] = ["series", "movie"];
    let started = Instant::now();
    let mut first_err: Option<String> = None;
    for media_type in order {
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break;
        }
        let attempt_timeout = remaining.min(Duration::from_secs(6));
        match fetch_cinemeta_meta(cinemeta_base, imdb, media_type, attempt_timeout, cancel) {
            Ok(Some(item)) => {
                let mut cache = cinemeta_cache().lock().unwrap();
                cache.insert(
                    cache_key,
                    CinemetaCacheEntry {
                        items: vec![item.clone()],
                        expires_at: Instant::now() + Duration::from_secs(600),
                    },
                );
                return Ok(Some(item));
            }
            Ok(None) => continue,
            Err(error) => {
                if first_err.is_none() {
                    first_err = Some(error);
                }
            }
        }
    }

    match first_err {
        Some(error) => Err(error),
        None => {
            // Remember unknown IDs briefly so a search does not look the same
            // missing title up once per provider.
            let mut cache = cinemeta_cache().lock().unwrap();
            cache.insert(
                cache_key,
                CinemetaCacheEntry {
                    items: Vec::new(),
                    expires_at: Instant::now() + Duration::from_secs(120),
                },
            );
            Ok(None)
        }
    }
}

/// Builds the text that title-based providers can actually search. A bare IMDb
/// ID returns nothing from them, so the resolved title replaces the ID.
fn resolve_search_phrase(
    cinemeta_base: &str,
    query: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> String {
    let Some(id) = imdb_id(query) else {
        return query.to_string();
    };
    let Ok(Some(item)) = resolve_imdb_target(cinemeta_base, &id, "all", timeout, cancel) else {
        return query.to_string();
    };
    let named = replace_imdb_id(query, &item.name);
    if named.trim().is_empty() {
        query.to_string()
    } else {
        named
    }
}

fn fetch_cinemeta_meta(
    cinemeta_base: &str,
    imdb: &str,
    media_type: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Option<CinemetaItem>, String> {
    let url = format!(
        "{}/meta/{}/{}.json",
        cinemeta_base.trim_end_matches('/'),
        media_type,
        imdb
    );
    let response = request_with_retry(
        "GET",
        &url,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "Cinemeta",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;
    let data = response.json()?;
    // Cinemeta answers an unknown ID with `{}` and a wrong media type with an
    // empty meta object, so a missing name means "no such title here".
    let Some(meta) = data.get("meta").filter(|m| !m.is_null()) else {
        return Ok(None);
    };
    let name = value_str(meta, "name").trim().to_string();
    if name.is_empty() {
        return Ok(None);
    }
    let raw_id = value_str(meta, "imdb_id").trim().to_lowercase();
    let id = if raw_id.starts_with("tt") {
        raw_id
    } else {
        let raw = value_str(meta, "id").trim().to_lowercase();
        if raw.starts_with("tt") {
            raw
        } else {
            imdb.to_string()
        }
    };
    let kind = {
        let raw = value_str(meta, "type").trim().to_lowercase();
        if raw == "movie" || raw == "series" {
            raw
        } else {
            media_type.to_string()
        }
    };
    Ok(Some(CinemetaItem {
        id: id.clone(),
        imdb_id: id,
        name,
        release_info: value_str(meta, "releaseInfo").trim().to_string(),
        kind,
    }))
}

fn resolve_cinemeta_targets(
    cinemeta_base: &str,
    query: &str,
    category: &str,
    max_per_type: usize,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<CinemetaItem>, String> {
    let clean = clean_metadata_query(query);
    let clean_no_year = strip_year_from_query(&clean);
    let query_year = parse_year(query);

    let media_types: Vec<&str> = match category {
        "movie" => vec!["movie"],
        "tv" | "anime" => vec!["series"],
        _ => vec!["movie", "series"],
    };

    let fetch_for_type = |media_type: &str| -> Result<Vec<CinemetaItem>, String> {
        let mut items = search_cinemeta(cinemeta_base, &clean, media_type, timeout, cancel)?;
        if items.is_empty() && !clean_no_year.is_empty() && clean_no_year != clean {
            items = search_cinemeta(cinemeta_base, &clean_no_year, media_type, timeout, cancel)?;
        }
        let target_query = if !clean_no_year.is_empty() {
            &clean_no_year
        } else {
            &clean
        };
        Ok(select_meta_targets(
            items,
            target_query,
            query_year,
            media_type,
            max_per_type,
        ))
    };

    if media_types.len() == 1 {
        return fetch_for_type(media_types[0]);
    }

    let results: Vec<Result<Vec<CinemetaItem>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = media_types
            .iter()
            .map(|&mt| scope.spawn(move || fetch_for_type(mt)))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("Cinemeta lookup stopped unexpectedly.".into()))
            })
            .collect()
    });

    let mut out = Vec::new();
    let mut seen: HashMap<String, ()> = HashMap::new();
    let mut first_err: Option<String> = None;
    let mut any_ok = false;

    for res in results {
        match res {
            Ok(items) => {
                any_ok = true;
                for item in items {
                    let key = format!("{}:{}", item.kind, item.imdb_id);
                    if seen.insert(key, ()).is_none() {
                        out.push(item);
                    }
                }
            }
            Err(err) => {
                if first_err.is_none() {
                    first_err = Some(err);
                }
            }
        }
    }

    if !any_ok {
        if let Some(err) = first_err {
            return Err(err);
        }
    }
    Ok(out)
}

fn select_meta_targets(
    items: Vec<CinemetaItem>,
    query: &str,
    query_year: i32,
    media_type: &str,
    limit: usize,
) -> Vec<CinemetaItem> {
    if limit == 0 {
        return Vec::new();
    }
    let mut scored: Vec<(i32, CinemetaItem)> = Vec::new();
    for mut item in items {
        if item.imdb_id.is_empty() || item.name.is_empty() {
            continue;
        }
        let mut score = meta_match_score(&item.name, query);
        if score <= 0 {
            continue;
        }
        if query_year > 0 {
            let rel_year = parse_year(&item.release_info);
            if rel_year > 0 {
                if rel_year == query_year {
                    score += 18;
                } else {
                    score -= 10;
                }
            }
        }
        if item.kind.is_empty() {
            item.kind = media_type.to_string();
        }
        scored.push((score, item));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));

    let mut out = Vec::new();
    for (_, item) in &scored {
        if is_metadata_noise(&item.name) {
            continue;
        }
        out.push(item.clone());
        if out.len() >= limit {
            return out;
        }
    }
    if !out.is_empty() {
        return out;
    }
    for (_, item) in scored.into_iter().take(limit) {
        out.push(item);
    }
    out
}

fn meta_match_score(name: &str, query: &str) -> i32 {
    let n = normalize_title(name);
    let q = normalize_title(&clean_metadata_query(query));
    if n.is_empty() || q.is_empty() {
        return 0;
    }
    if n == q {
        return 100;
    }
    if n.starts_with(&q) {
        return 85;
    }
    if n.contains(&q) {
        return 70;
    }
    let mut significant = 0;
    let mut matched = 0;
    for token in q.split_whitespace() {
        if token.len() < 2 || matches!(token, "the" | "a" | "an" | "of" | "and" | "or" | "in" | "on" | "for" | "to") {
            continue;
        }
        significant += 1;
        if n.split_whitespace().any(|w| w == token || w.contains(token)) {
            matched += 1;
        }
    }
    if significant == 0 {
        return 0;
    }
    if matched == significant {
        return 55;
    }
    if matched * 2 >= significant {
        return 30;
    }
    0
}

fn is_metadata_noise(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    let markers = [
        "making of:",
        "making of ",
        "behind the scenes",
        "featurette",
        "bloopers",
        "deleted scenes",
        "interview with",
    ];
    markers.iter().any(|m| lower.contains(m))
        || lower.starts_with("trailer:")
        || lower.starts_with("teaser:")
}

// ---------------- Torrentio ----------------

fn search_torrentio(
    base_url: &str,
    cinemeta_base: &str,
    query: &str,
    category: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    let base_url = normalize_torrentio_base(base_url);
    let direct_imdb = imdb_id(query);
    let (season, episode) = season_episode(query);
    let season_only = if season == 0 {
        parse_season_only(query)
    } else {
        0
    };
    let has_episode = season > 0 && episode > 0;
    let effective_season = if season > 0 { season } else { season_only };
    let started = Instant::now();
    let mut targets: Vec<CinemetaItem> = Vec::new();
    if let Some(ref id) = direct_imdb {
        let meta_timeout = timeout
            .saturating_sub(started.elapsed())
            .max(Duration::from_secs(3));
        match resolve_imdb_target(cinemeta_base, id, category, meta_timeout, cancel) {
            Ok(Some(mut item)) => {
                // An episode or season query always needs the series path.
                if has_episode || season_only > 0 {
                    item.kind = "series".into();
                }
                targets.push(item);
            }
            Ok(None) => {
                // The metadata service does not know this ID. Torrentio would
                // answer with an unrelated name match, so report a real zero.
                return Ok(Vec::new());
            }
            Err(_) => {
                // Metadata unreachable: keep the previous category-based guess.
                let kind = if category == "movie" {
                    "movie"
                } else if category == "tv" || category == "anime" {
                    "series"
                } else {
                    ""
                };
                if kind.is_empty() {
                    for probe in ["movie", "series"] {
                        targets.push(CinemetaItem {
                            id: id.clone(),
                            imdb_id: id.clone(),
                            name: id.clone(),
                            release_info: String::new(),
                            kind: probe.into(),
                        });
                    }
                } else {
                    targets.push(CinemetaItem {
                        id: id.clone(),
                        imdb_id: id.clone(),
                        name: id.clone(),
                        release_info: String::new(),
                        kind: kind.into(),
                    });
                }
            }
        }
    } else {
        let max_per_type = if category == "all" { 2 } else { 3 };
        targets = resolve_cinemeta_targets(
            cinemeta_base,
            query,
            category,
            max_per_type,
            timeout,
            cancel,
        )?;
        // If user asked for a specific season/episode with "all" category, drop movie targets.
        if has_episode || season_only > 0 {
            targets.retain(|t| t.kind == "series");
        }
    }

    if targets.is_empty() {
        return Ok(Vec::new());
    }

    // Torrentio needs up to two sequential requests (metadata, then streams).
    // The streams call only gets what is left of the provider budget, so the
    // coordinator deadline never cuts off a request that is still in flight.
    let stream_timeout = timeout
        .saturating_sub(started.elapsed())
        .max(Duration::from_secs(2));

    let target_results: Vec<(CinemetaItem, Result<Vec<TorrentioStream>, String>)> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = targets
                .into_iter()
                .map(|target| {
                    let base = base_url.clone();
                    scope.spawn(move || {
                        let stream_url = if target.kind == "series" && has_episode {
                            format!(
                                "{}/stream/series/{}:{}:{}.json",
                                base, target.id, season, episode
                            )
                        } else if target.kind == "series" && effective_season > 0 {
                            format!(
                                "{}/stream/series/{}:{}:1.json",
                                base, target.id, effective_season
                            )
                        } else if target.kind == "series" {
                            format!("{}/stream/series/{}.json", base, target.id)
                        } else {
                            format!("{}/stream/movie/{}.json", base, target.id)
                        };
                        let streams =
                            fetch_torrentio_streams(&stream_url, stream_timeout, cancel);
                        (target, streams)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle.join().unwrap_or_else(|_| {
                        (
                            CinemetaItem {
                                id: String::new(),
                                imdb_id: String::new(),
                                name: String::new(),
                                release_info: String::new(),
                                kind: String::new(),
                            },
                            Err("Torrentio lookup stopped unexpectedly.".to_string()),
                        )
                    })
                })
                .collect()
        });

    let mut output: Vec<SearchResult> = Vec::new();
    let mut hashes: HashMap<String, ()> = HashMap::new();
    let mut any_ok = false;
    let mut first_err: Option<String> = None;

    for (target, result) in target_results {
        let streams = match result {
            Ok(streams) => {
                any_ok = true;
                streams
            }
            Err(error) => {
                if first_err.is_none() {
                    first_err = Some(error);
                }
                continue;
            }
        };
        let target_year = {
            let y = parse_year(&target.release_info);
            if y > 0 {
                y
            } else {
                parse_release_year(&target.name)
            }
        };
        for stream in streams {
            let Some(item) = torrentio_result(
                stream,
                &target,
                target_year,
                category,
                effective_season,
                episode,
                has_episode,
            ) else {
                continue;
            };
            let key = if !item.info_hash.is_empty() {
                item.info_hash.clone()
            } else {
                item.magnet.clone()
            };
            if key.is_empty() || hashes.insert(key, ()).is_some() {
                continue;
            }
            output.push(item);
        }
    }

    if !any_ok {
        if let Some(err) = first_err {
            return Err(err);
        }
    }
    Ok(output)
}

struct TorrentioStream {
    name: String,
    title: String,
    info_hash: String,
    filename: String,
    binge_group: String,
    video_size: i64,
    trackers: Vec<String>,
}

fn fetch_torrentio_streams(
    url: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<TorrentioStream>, String> {
    let response = request_with_retry(
        "GET",
        url,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "Torrentio",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let mut out = Vec::new();
    if let Some(streams) = data.get("streams").and_then(|v| v.as_array()) {
        for stream in streams {
            let hints = stream.get("behaviorHints");
            let trackers = stream
                .get("sources")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str())
                        .filter_map(|s| s.strip_prefix("tracker:"))
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            out.push(TorrentioStream {
                name: value_str(stream, "name"),
                title: value_str(stream, "title"),
                info_hash: value_str(stream, "infoHash"),
                filename: hints.map(|h| value_str(h, "filename")).unwrap_or_default(),
                binge_group: hints.map(|h| value_str(h, "bingeGroup")).unwrap_or_default(),
                video_size: hints
                    .and_then(|h| h.get("videoSize"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                trackers,
            });
        }
    }
    Ok(out)
}

fn torrentio_result(
    stream: TorrentioStream,
    target: &CinemetaItem,
    target_year: i32,
    category: &str,
    effective_season: i32,
    episode: i32,
    has_episode: bool,
) -> Option<SearchResult> {
    let info_hash = normalize_hash(&stream.info_hash);
    if info_hash.is_empty() {
        return None;
    }
    let mut title = stream.filename.trim().to_string();
    if title.is_empty() {
        let normalized = stream.title.replace("\r\n", "\n");
        for line in normalized.split('\n') {
            let line = line.trim();
            if line.is_empty() || line.starts_with('👤') || line.contains("⚙") {
                continue;
            }
            title = line.to_string();
            break;
        }
    }
    if title.is_empty() {
        title = target.name.trim().to_string();
    }
    if title.is_empty() {
        title = info_hash.clone();
    }
    title = clean_title(&title);

    let seeders = extract_seeders(&stream.title);
    let size = if stream.video_size > 0 {
        stream.video_size
    } else {
        extract_size_bytes(&stream.title)
    };
    let magnet = build_magnet(&info_hash, &title, &stream.trackers);
    let mut result = SearchResult {
        title: title.clone(),
        source: "torrentio".into(),
        source_id: target.imdb_id.clone(),
        category: if target.kind == "series" {
            if category == "anime" {
                "anime".into()
            } else {
                "tv".into()
            }
        } else if category != "all" {
            category.to_string()
        } else {
            detect_category(&title, "movie").to_string()
        },
        size_bytes: size,
        seeders,
        magnet,
        info_hash: info_hash.clone(),
        imdb_id: target.imdb_id.clone(),
        ..SearchResult::default()
    };
    enrich_result(&mut result);

    // Recover quality/format from Torrentio stream.name & stream.title when filename lacked them.
    let extra_meta = format!("{} {} {}", stream.name, stream.title, stream.binge_group);
    if result.quality.is_empty() {
        result.quality = parse_quality(&extra_meta);
    }
    if result.format.is_empty() {
        result.format = parse_format(&extra_meta);
    }
    if target_year > 0 {
        result.year = target_year;
    }
    if has_episode && result.season == 0 && result.episode == 0 {
        // Only label an unmarked release with the requested episode when the
        // name does not describe a whole season instead. Season packs keep
        // episode 0 so the card does not claim an episode it does not hold.
        let named_season = parse_season_only(&title);
        if named_season == 0 || named_season == effective_season {
            result.season = effective_season;
            result.episode = episode;
        } else {
            result.season = named_season;
        }
    } else if effective_season > 0 && result.season == 0 {
        result.season = effective_season;
    }

    result.id = build_id(&["torrentio", &info_hash, "", "", &title, &size.to_string()]);
    Some(result)
}

// ---------------- EZTV ----------------

fn search_eztv(
    base_url: &str,
    cinemeta_base: &str,
    query: &str,
    category: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    if category == "movie" {
        return Ok(Vec::new());
    }
    let (query_season, query_episode) = season_episode(query);
    let exact_episode = query_season > 0 && query_episode > 0;
    let query_season_only = if !exact_episode {
        parse_season_only(query)
    } else {
        0
    };

    let mut imdb = imdb_id(query).unwrap_or_default();
    let mut series_name = String::new();
    if imdb.is_empty() {
        let targets =
            resolve_cinemeta_targets(cinemeta_base, query, "tv", 1, timeout, cancel)?;
        if let Some(first) = targets.first() {
            imdb = first.imdb_id.clone();
            series_name = first.name.clone();
        }
    }
    if imdb.is_empty() {
        return Ok(Vec::new());
    }
    let numeric_id = imdb.trim_start_matches("tt").trim();
    if numeric_id.is_empty() {
        return Ok(Vec::new());
    }

    let endpoint = append_query(
        &format!("{}/api/get-torrents", base_url.trim_end_matches('/')),
        &[("imdb_id", numeric_id), ("limit", "100")],
    )?;
    let response = request_with_retry(
        "GET",
        &endpoint,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "EZTV",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let Some(torrents) = data.get("torrents").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for item in torrents {
        let raw_title = value_str(item, "title");
        let raw_filename = value_str(item, "filename");
        let title = clean_title(if !raw_title.trim().is_empty() {
            &raw_title
        } else {
            &raw_filename
        });
        if title.is_empty() {
            continue;
        }
        if !series_name.is_empty() && !title_matches_query(&title, &series_name) {
            continue;
        }
        let mut season = value_i32(item, "season");
        let mut episode = value_i32(item, "episode");
        if season == 0 || episode == 0 {
            let (s, e) = season_episode(&title);
            if s > 0 && e > 0 {
                season = s;
                episode = e;
            }
        }
        if exact_episode {
            if season == 0 || episode == 0 || season != query_season || episode != query_episode {
                continue;
            }
        } else if query_season_only > 0 && season > 0 && season != query_season_only {
            continue;
        }

        let mut info_hash = normalize_hash(&value_str(item, "hash"));
        let mut magnet = clean_magnet(&value_str(item, "magnet_url"));
        if magnet.is_empty() && !info_hash.is_empty() {
            magnet = build_magnet(&info_hash, &title, &[]);
        }
        if magnet.is_empty() {
            continue;
        }
        if info_hash.is_empty() {
            info_hash = extract_info_hash(&magnet);
        }
        let size_bytes = value_i64(item, "size_bytes").max(0);
        let seeds = item
            .get("seeds")
            .and_then(|v| v.as_i64())
            .map(|s| s.max(0));
        let peers = item
            .get("peers")
            .and_then(|v| v.as_i64())
            .map(|p| p.max(0));
        let published_at = item
            .get("date_released_unix")
            .and_then(|v| v.as_i64())
            .filter(|&ts| ts > 0)
            .and_then(|ts| Utc.timestamp_opt(ts, 0).single())
            .map(format_date)
            .unwrap_or_default();

        let mut result = SearchResult {
            title,
            source: "eztv".into(),
            source_id: imdb.clone(),
            category: "tv".into(),
            size_bytes,
            seeders: seeds,
            leechers: peers,
            magnet,
            info_hash,
            published_at,
            season,
            episode,
            imdb_id: imdb.clone(),
            ..SearchResult::default()
        };
        enrich_result(&mut result);
        if result.season == 0 {
            result.season = season;
        }
        if result.episode == 0 {
            result.episode = episode;
        }
        result.id = build_id(&[
            "eztv",
            &result.info_hash,
            &result.magnet,
            &result.title,
            &result.size_bytes.to_string(),
        ]);
        out.push(result);
    }
    Ok(out)
}

// ---------------- Internet Archive ----------------

fn search_internet_archive(
    base_url: &str,
    query: &str,
    category: &str,
    limit: usize,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    if imdb_id(query).is_some() && clean_metadata_query(query) == query.trim() {
        return Ok(Vec::new());
    }
    let cleaned = clean_metadata_query(query);
    let q_year = parse_year(query);
    let mut title_q = cleaned.clone();
    if q_year > 0 && parse_year(&title_q) == 0 {
        title_q = format!("{} {}", title_q, q_year).trim().to_string();
    }
    let lucene_title = sanitize_lucene(&title_q);
    if lucene_title.is_empty() {
        return Ok(Vec::new());
    }
    let lucene = format!(
        "title:(\"{}\") AND mediatype:(movies) AND (collection:(feature_films) OR collection:(classic_tv) OR collection:(opensource_movies) OR licenseurl:(*publicdomain*) OR licenseurl:(*creativecommons*))",
        lucene_title
    );
    let limit_str = limit.to_string();
    let endpoint = append_query(
        &format!("{}/advancedsearch.php", base_url.trim_end_matches('/')),
        &[
            ("q", &lucene),
            ("fl[]", "identifier"),
            ("fl[]", "title"),
            ("fl[]", "year"),
            ("fl[]", "item_size"),
            ("fl[]", "publicdate"),
            ("rows", &limit_str),
            ("page", "1"),
            ("output", "json"),
        ],
    )?;

    let response = request_with_retry(
        "GET",
        &endpoint,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "Internet Archive",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let Some(docs) = data
        .get("response")
        .and_then(|r| r.get("docs"))
        .and_then(|d| d.as_array())
    else {
        return Ok(Vec::new());
    };

    let base = base_url.trim_end_matches('/');
    let mut out = Vec::new();
    for doc in docs {
        let identifier = value_str(doc, "identifier").trim().to_string();
        let title = clean_title(&value_str(doc, "title"));
        if identifier.is_empty() || title.is_empty() || !likely_public_archive_title(&title) {
            continue;
        }
        let escaped_id = url_encode(&identifier);
        let year = value_i32(doc, "year");
        let size_bytes = value_i64(doc, "item_size").max(0);
        let published_at = parse_date(&value_str(doc, "publicdate"))
            .map(format_date)
            .unwrap_or_default();
        let detected = detect_category(&title, if category == "tv" { "tv" } else { "movie" });

        let mut result = SearchResult {
            title,
            source: "internetarchive".into(),
            source_id: identifier,
            category: detected.to_string(),
            size_bytes,
            seeders: None,
            leechers: None,
            torrent_url: format!("{}/download/{}/{}_archive.torrent", base, escaped_id, escaped_id),
            info_url: format!("{}/details/{}", base, escaped_id),
            published_at,
            year,
            ..SearchResult::default()
        };
        enrich_result(&mut result);
        if result.year == 0 && year > 0 {
            result.year = year;
        }
        result.id = build_id(&[
            "internetarchive",
            &result.torrent_url,
            &result.title,
            &result.size_bytes.to_string(),
        ]);
        out.push(result);
    }
    Ok(out)
}

fn sanitize_lucene(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(
            ch,
            '"' | '\\'
                | ':'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '^'
                | '~'
                | '?'
                | '*'
                | '|'
                | '&'
                | '!'
                | '/'
        ) {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn likely_public_archive_title(title: &str) -> bool {
    let lower = title.to_lowercase();
    let noise = [
        "trailer",
        "teaser",
        "interview",
        "commentary",
        "making of",
        "behind the scenes",
        "soundtrack",
        "review",
        "reaction",
        "fan film",
        "fan edit",
        "podcast",
    ];
    !noise.iter().any(|n| lower.contains(n))
}

// ---------------- Torrents-CSV ----------------

fn search_torrents_csv(
    base_url: &str,
    query: &str,
    limit: usize,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    if imdb_id(query).is_some() && clean_metadata_query(query) == query.trim() {
        return Ok(Vec::new());
    }
    let limit_str = limit.min(100).to_string();
    let endpoint = append_query(
        &format!("{}/service/search", base_url.trim_end_matches('/')),
        &[("q", query), ("size", &limit_str)],
    )?;
    let response = request_with_retry(
        "GET",
        &endpoint,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "Torrents-CSV",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let Some(torrents) = data.get("torrents").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for item in torrents {
        let title = clean_title(&value_str(item, "name"));
        let info_hash = normalize_hash(&value_str(item, "infohash"));
        if title.is_empty() || info_hash.is_empty() {
            continue;
        }
        if !title_matches_query(&title, query) {
            continue;
        }
        let size_bytes = value_i64(item, "size_bytes").max(0);
        let seeders = item
            .get("seeders")
            .and_then(|v| v.as_i64())
            .map(|s| s.max(0));
        let leechers = item
            .get("leechers")
            .and_then(|v| v.as_i64())
            .map(|l| l.max(0));
        let published_at = item
            .get("created_unix")
            .and_then(|v| v.as_i64())
            .filter(|&ts| ts > 0)
            .and_then(|ts| Utc.timestamp_opt(ts, 0).single())
            .map(format_date)
            .unwrap_or_default();
        let magnet = build_magnet(&info_hash, &title, &[]);
        let source_id = item
            .get("id")
            .and_then(|v| v.as_i64())
            .map(|id| id.to_string())
            .unwrap_or_default();

        let mut result = SearchResult {
            title,
            source: "torrents-csv".into(),
            source_id,
            category: detect_category(&value_str(item, "name"), "").to_string(),
            size_bytes,
            seeders,
            leechers,
            magnet,
            info_hash,
            published_at,
            ..SearchResult::default()
        };
        enrich_result(&mut result);
        result.id = build_id(&[
            "torrents-csv",
            &result.info_hash,
            &result.title,
            &result.size_bytes.to_string(),
        ]);
        out.push(result);
    }
    Ok(out)
}

// ---------------- Knaben ----------------

fn search_knaben(
    base_url: &str,
    query: &str,
    category: &str,
    limit: usize,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    let cats: Vec<i64> = match category {
        "movie" => vec![3_000_000],
        "tv" => vec![2_000_000],
        "anime" => vec![6_000_000],
        _ => Vec::new(),
    };
    let mut payload = json!({
        "search_field": "title",
        "query": query,
        "size": limit.min(60),
        "hide_unsafe": true,
    });
    if !cats.is_empty() {
        payload
            .as_object_mut()
            .unwrap()
            .insert("categories".into(), json!(cats));
    }
    let body = serde_json::to_vec(&payload).map_err(|_| "Could not encode Knaben request.".to_string())?;
    let response = request_with_retry(
        "POST",
        base_url.trim_end_matches('/'),
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        Some((&body, "application/json")),
        "Knaben",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let Some(hits) = data.get("hits").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let direct_imdb = imdb_id(query);
    let mut out = Vec::new();
    for hit in hits {
        let title = clean_title(&value_str(hit, "title"));
        if title.is_empty() {
            continue;
        }
        if direct_imdb.is_none() && !title_matches_query(&title, query) {
            continue;
        }
        let mut info_hash = normalize_hash(&value_str(hit, "hash"));
        let mut magnet = clean_magnet(&value_str(hit, "magnetUrl"));
        let torrent_url = value_str(hit, "link").trim().to_string();
        if info_hash.is_empty() {
            info_hash = extract_info_hash(&magnet);
        }
        if magnet.is_empty() && !info_hash.is_empty() {
            magnet = build_magnet(&info_hash, &title, &[]);
        }
        if magnet.is_empty() && torrent_url.is_empty() {
            continue;
        }
        let size_bytes = value_i64(hit, "bytes").max(0);
        let seeders = hit
            .get("seeders")
            .and_then(|v| v.as_i64())
            .map(|s| s.max(0));
        let leechers = hit
            .get("peers")
            .and_then(|v| v.as_i64())
            .map(|p| p.max(0));
        let published_at = parse_date(&value_str(hit, "date"))
            .map(format_date)
            .unwrap_or_default();
        let cat_hint = value_str(hit, "category");
        let tracker = value_str(hit, "tracker");
        let info_url = value_str(hit, "details").trim().to_string();

        let mut result = SearchResult {
            title: title.clone(),
            source: "knaben".into(),
            source_id: tracker,
            category: detect_category(&title, &cat_hint).to_string(),
            size_bytes,
            seeders,
            leechers,
            magnet,
            torrent_url,
            info_url,
            info_hash,
            published_at,
            ..SearchResult::default()
        };
        enrich_result(&mut result);
        result.id = build_id(&[
            "knaben",
            &result.info_hash,
            &result.magnet,
            &result.title,
            &result.size_bytes.to_string(),
        ]);
        out.push(result);
    }
    Ok(out)
}

// ---------------- APIBay ----------------

fn search_apibay(
    base_url: &str,
    query: &str,
    _category: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    // cat=200 covers all video categories (including 207 HD Movies, 211 UHD/4K Movies, 208 HD TV, 212 UHD TV).
    let cat = "200";
    let endpoint = append_query(
        &format!("{}/q.php", base_url.trim_end_matches('/')),
        &[("q", query), ("cat", cat)],
    )?;
    let response = request_with_retry(
        "GET",
        &endpoint,
        &[("Accept", "application/json"), ("User-Agent", user_agent())],
        None,
        "APIBay",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let Some(items) = data.as_array() else {
        return Ok(Vec::new());
    };

    let direct_imdb = imdb_id(query);
    let mut out = Vec::new();
    for item in items {
        let id_str = value_str(item, "id");
        let raw_hash = value_str(item, "info_hash");
        let title = clean_title(&value_str(item, "name"));
        if id_str == "0"
            || raw_hash.chars().all(|c| c == '0')
            || title.eq_ignore_ascii_case("No results returned")
        {
            continue;
        }
        let info_hash = normalize_hash(&raw_hash);
        if title.is_empty() || info_hash.is_empty() {
            continue;
        }
        if direct_imdb.is_none() && !title_matches_query(&title, query) {
            continue;
        }
        let size_bytes = value_i64(item, "size").max(0);
        let seeders = parse_opt_i64(item, "seeders");
        let leechers = parse_opt_i64(item, "leechers");
        let added = value_i64(item, "added");
        let published_at = if added > 0 {
            Utc.timestamp_opt(added, 0)
                .single()
                .map(format_date)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let cat_num = value_str(item, "category");
        let cat_hint = match cat_num.as_str() {
            "201" | "202" | "207" | "209" | "211" => "movie",
            "205" | "208" | "212" => "tv",
            _ => "",
        };
        let imdb = value_str(item, "imdb").trim().to_lowercase();
        let magnet = build_magnet(&info_hash, &title, &[]);

        let mut result = SearchResult {
            title: title.clone(),
            source: "apibay".into(),
            source_id: id_str,
            category: detect_category(&title, cat_hint).to_string(),
            size_bytes,
            seeders,
            leechers,
            magnet,
            info_hash,
            published_at,
            imdb_id: if imdb.starts_with("tt") {
                imdb
            } else {
                String::new()
            },
            ..SearchResult::default()
        };
        enrich_result(&mut result);
        result.id = build_id(&[
            "apibay",
            &result.info_hash,
            &result.title,
            &result.size_bytes.to_string(),
        ]);
        out.push(result);
    }
    Ok(out)
}

// ---------------- Prowlarr ----------------

fn search_prowlarr(
    base_url: &str,
    api_key: &str,
    query: &str,
    category: &str,
    limit: usize,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    let endpoint = format!("{}/api/v1/search", base_url.trim().trim_end_matches('/'));
    let limit = limit.to_string();
    let mut params: Vec<(&str, &str)> = vec![
        ("query", query),
        ("type", "search"),
        ("limit", limit.as_str()),
    ];
    let cats = prowlarr_categories(category);
    if !cats.is_empty() {
        params.push(("categories", cats.as_str()));
    }
    let url = append_query(&endpoint, &params)?;
    let response = request_with_retry(
        "GET",
        &url,
        &[("X-Api-Key", api_key), ("User-Agent", user_agent())],
        None,
        "Prowlarr",
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let data = response.json()?;
    let Some(items) = data.as_array() else {
        return Err("Prowlarr returned an unexpected response.".into());
    };
    let mut out = Vec::new();
    for item in items {
        let title = clean_title(&value_str(item, "title"));
        if title.is_empty() {
            continue;
        }
        let mut result = SearchResult {
            title: title.clone(),
            source: "prowlarr".into(),
            size_bytes: item.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
            seeders: item.get("seeders").and_then(|v| v.as_i64()),
            leechers: item.get("leechers").and_then(|v| v.as_i64()),
            info_url: value_str(item, "infoUrl"),
            torrent_url: value_str(item, "downloadUrl"),
            magnet: clean_magnet(&value_str(item, "magnetUrl")),
            info_hash: normalize_hash(&value_str(item, "infoHash")),
            ..SearchResult::default()
        };
        if result.info_hash.is_empty() {
            result.info_hash = extract_info_hash(&result.magnet);
        }
        let guid = value_str(item, "guid");
        if result.magnet.is_empty() && guid.to_lowercase().starts_with("magnet:?") {
            result.magnet = clean_magnet(&guid);
            if result.info_hash.is_empty() {
                result.info_hash = extract_info_hash(&result.magnet);
            }
        }
        let mut hint = String::new();
        if let Some(categories) = item.get("categories").and_then(|v| v.as_array()) {
            for cat in categories {
                hint.push(' ');
                hint.push_str(&value_str(cat, "name"));
            }
        }
        result.category = detect_category(&result.title, &hint).to_string();
        if let Some(published) = parse_date(&value_str(item, "publishDate")) {
            result.published_at = format_date(published);
        }
        let indexer = value_str(item, "indexer");
        if !indexer.is_empty() {
            result.source_id = indexer;
        } else if let Some(id) = item.get("indexerId").and_then(|v| v.as_i64()) {
            result.source_id = id.to_string();
        }
        result.id = build_id(&[
            "prowlarr",
            &result.info_hash,
            &result.magnet,
            &result.torrent_url,
            &result.title,
            &result.size_bytes.to_string(),
            &result.source_id,
        ]);
        out.push(result);
    }
    Ok(out)
}

fn prowlarr_categories(category: &str) -> String {
    match category {
        "movie" => "2000".into(),
        "tv" => "5000".into(),
        "anime" => "5070".into(),
        _ => String::new(),
    }
}

// ---------------- Torznab / Jackett ----------------

#[allow(clippy::too_many_arguments)]
fn search_torznab(
    base_url: &str,
    api_key: &str,
    name: &str,
    jackett: bool,
    query: &str,
    category: &str,
    limit: usize,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<SearchResult>, String> {
    let base = base_url.trim().trim_end_matches('/');
    let endpoint = if jackett {
        format!("{}/api/v2.0/indexers/all/results/torznab/api", base)
    } else if base.to_lowercase().contains("/api") {
        base.to_string()
    } else {
        format!("{}/api", base)
    };
    let limit = limit.to_string();
    let mut params: Vec<(&str, &str)> = vec![
        ("t", "search"),
        ("q", query),
        ("limit", limit.as_str()),
        ("apikey", api_key),
    ];
    let cats = torznab_categories(category);
    if !cats.is_empty() {
        params.push(("cat", cats.as_str()));
    }
    let url = append_query(&endpoint, &params)?;
    let response = request_with_retry(
        "GET",
        &url,
        &[("User-Agent", user_agent())],
        None,
        name,
        timeout,
        1,
        cancel,
    )
    .map_err(HttpError::into_message)?;

    let body = response.text();
    let items = parse_torznab(&body)?;
    let mut out = Vec::new();
    for item in items {
        if item.title.trim().is_empty() {
            continue;
        }
        let mut result = SearchResult {
            title: clean_title(&html_unescape(item.title.trim())),
            source: name.to_string(),
            info_hash: normalize_hash(
                item.attrs
                    .get("infohash")
                    .map(String::as_str)
                    .unwrap_or(""),
            ),
            magnet: clean_magnet(
                item.attrs
                    .get("magneturl")
                    .map(String::as_str)
                    .unwrap_or(""),
            ),
            torrent_url: item.enclosure_url.trim().to_string(),
            info_url: item.comments.trim().to_string(),
            ..SearchResult::default()
        };
        if result.info_url.is_empty() {
            let guid = item.guid.trim();
            let link = item.link.trim();
            if guid.starts_with("http") {
                result.info_url = guid.to_string();
            } else if link.starts_with("http") && !looks_like_torrent_url(link) {
                result.info_url = link.to_string();
            }
        }
        if result.torrent_url.is_empty() {
            let link = item.link.trim();
            if link.to_lowercase().starts_with("magnet:?") {
                result.magnet = clean_magnet(link);
            } else if looks_like_torrent_url(link) {
                result.torrent_url = link.to_string();
            }
        }
        if result.magnet.is_empty() && item.guid.to_lowercase().starts_with("magnet:?") {
            result.magnet = clean_magnet(&item.guid);
        }
        if result.info_hash.is_empty() {
            result.info_hash = extract_info_hash(&result.magnet);
        }
        if let Some(size) = item.attrs.get("size") {
            result.size_bytes = parse_i64(size);
        }
        if result.size_bytes == 0 {
            result.size_bytes = parse_i64(&item.enclosure_length);
        }
        if result.size_bytes == 0 {
            result.size_bytes = parse_i64(&item.size);
        }
        result.seeders = item.attrs.get("seeders").map(|v| parse_i64(v));
        result.leechers = item.attrs.get("leechers").map(|v| parse_i64(v));
        let hint = item
            .attrs
            .get("category")
            .or_else(|| item.attrs.get("type"))
            .map(String::as_str)
            .unwrap_or("");
        result.category = detect_category(&result.title, hint).to_string();
        if let Some(date) = parse_date(&item.pub_date) {
            result.published_at = format_date(date);
        }
        if let Some(indexer) = item.attrs.get("jackettindexer") {
            if !indexer.trim().is_empty() {
                result.source = format!("{}/{}", name, indexer.trim());
                result.source_id = indexer.trim().to_string();
            }
        } else if let Some(indexer) = item.attrs.get("indexer") {
            result.source_id = indexer.trim().to_string();
        }
        result.id = build_id(&[
            &result.source,
            &result.info_hash,
            &result.magnet,
            &result.torrent_url,
            &result.title,
            &result.size_bytes.to_string(),
        ]);
        out.push(result);
    }
    Ok(out)
}

fn torznab_categories(category: &str) -> String {
    match category {
        "movie" => "2000,2010,2020,2030,2040,2045,2050,2060".into(),
        "tv" => "5000,5010,5020,5030,5040,5045,5050,5060,5070,5080".into(),
        "anime" => "5070,127720,140679".into(),
        _ => String::new(),
    }
}

fn looks_like_torrent_url(value: &str) -> bool {
    let lower = value.trim().to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[derive(Default)]
struct TorznabItem {
    title: String,
    link: String,
    guid: String,
    comments: String,
    pub_date: String,
    size: String,
    enclosure_url: String,
    enclosure_length: String,
    attrs: HashMap<String, String>,
}

fn parse_torznab(body: &str) -> Result<Vec<TorznabItem>, String> {
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(true);
    let mut items: Vec<TorznabItem> = Vec::new();
    let mut current: Option<TorznabItem> = None;
    let mut field: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => {
                let tag = String::from_utf8_lossy(event.local_name().as_ref()).to_string();
                if tag == "item" {
                    current = Some(TorznabItem::default());
                    field = None;
                    continue;
                }
                if let Some(item) = current.as_mut() {
                    if tag == "attr" {
                        read_torznab_attr(&event, &mut item.attrs);
                        field = None;
                        continue;
                    }
                    if tag == "enclosure" {
                        for attr in event.attributes().flatten() {
                            let key =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let value = String::from_utf8_lossy(&attr.value).to_string();
                            match key.as_str() {
                                "url" => item.enclosure_url = value,
                                "length" => item.enclosure_length = value,
                                _ => {}
                            }
                        }
                        field = None;
                        continue;
                    }
                    field = Some(tag);
                }
            }
            Ok(Event::Text(event)) => {
                if let (Some(item), Some(tag)) = (current.as_mut(), field.as_ref()) {
                    let text = html_unescape(&String::from_utf8_lossy(&event));
                    append_field(item, tag, &text);
                }
            }
            Ok(Event::CData(event)) => {
                if let (Some(item), Some(tag)) = (current.as_mut(), field.as_ref()) {
                    let text = String::from_utf8_lossy(&event).to_string();
                    append_field(item, tag, &text);
                }
            }
            Ok(Event::End(event)) => {
                let tag = String::from_utf8_lossy(event.local_name().as_ref()).to_string();
                if tag == "item" {
                    if let Some(item) = current.take() {
                        items.push(item);
                    }
                    field = None;
                    continue;
                }
                if field.as_deref() == Some(tag.as_str()) {
                    field = None;
                }
            }
            Ok(_) => {}
            Err(_) => return Err("The indexer returned an invalid Torznab feed.".into()),
        }
    }

    if items.is_empty() {
        let trimmed = body.trim_start();
        if !trimmed.starts_with("<?xml") && !trimmed.starts_with("<rss") {
            return Err("The indexer returned an unexpected response.".into());
        }
    }
    Ok(items)
}

fn read_torznab_attr(event: &quick_xml::events::BytesStart, attrs: &mut HashMap<String, String>) {
    let mut name = None;
    let mut value = None;
    for attr in event.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_lowercase();
        let attr_value = String::from_utf8_lossy(&attr.value).to_string();
        match key.as_str() {
            "name" => name = Some(attr_value.to_lowercase()),
            "value" => value = Some(html_unescape(&attr_value)),
            _ => {}
        }
    }
    if let (Some(name), Some(value)) = (name, value) {
        attrs.insert(name, value);
    }
}

fn append_field(item: &mut TorznabItem, tag: &str, text: &str) {
    let target = match tag {
        "title" => &mut item.title,
        "link" => &mut item.link,
        "guid" => &mut item.guid,
        "comments" => &mut item.comments,
        "pubdate" => &mut item.pub_date,
        "size" => &mut item.size,
        _ => return,
    };
    target.push_str(text);
}

fn parse_i64(value: &str) -> i64 {
    let value = value.trim();
    if value.is_empty() {
        return 0;
    }
    if value.contains('.') {
        value
            .parse::<f64>()
            .ok()
            .map(|v| if v > 0.0 { v as i64 } else { 0 })
            .unwrap_or(0)
    } else {
        value.parse::<i64>().ok().map(|v| v.max(0)).unwrap_or(0)
    }
}

// ---------------- Scoring and dedupe ----------------

fn value_str(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn value_i64(value: &Value, key: &str) -> i64 {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => parse_i64(s),
        _ => 0,
    }
}

fn value_i32(value: &Value, key: &str) -> i32 {
    value_i64(value, key).clamp(0, i32::MAX as i64) as i32
}

fn parse_opt_i64(value: &Value, key: &str) -> Option<i64> {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_i64().map(|v| v.max(0)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok().map(|v| v.max(0)),
        _ => None,
    }
}

fn score_result(result: &SearchResult, query: &str, category: &str) -> f64 {
    let mut score = 0.0;
    let clean_q = clean_metadata_query(query);
    let query_title = normalize_title(if clean_q.is_empty() { query } else { &clean_q });
    let title = normalize_title(&result.title);

    if !query_title.is_empty() {
        if title == query_title {
            score += 100.0;
        } else if title.starts_with(&query_title) {
            score += 80.0;
        } else if title.contains(&query_title) {
            score += 60.0;
        } else {
            let tokens: Vec<&str> = query_title.split_whitespace().collect();
            if !tokens.is_empty() {
                let matches = tokens
                    .iter()
                    .filter(|token| token.len() >= 2 && title.contains(**token))
                    .count();
                score += matches as f64 * (40.0 / tokens.len() as f64);
            }
        }
    }
    if let Some(seeders) = result.seeders {
        if seeders > 0 {
            score += (1.0 + seeders.min(5000) as f64).ln() * 4.0;
        }
    }
    let query_year = parse_year(query);
    if query_year > 0 && result.year > 0 {
        if query_year == result.year {
            score += 14.0;
        } else {
            score -= 12.0;
        }
    }
    let (query_season, query_episode) = season_episode(query);
    if query_season > 0
        && query_episode > 0
        && result.season == query_season
        && result.episode == query_episode
    {
        score += 18.0;
    } else if query_season == 0 {
        let qs_only = parse_season_only(query);
        if qs_only > 0 && result.season == qs_only {
            score += 12.0;
        }
    }
    let query_quality = parse_quality(query);
    if !query_quality.is_empty() && query_quality.eq_ignore_ascii_case(&result.quality) {
        score += 8.0;
    }
    match result.quality.to_lowercase().as_str() {
        "2160p" | "4320p" => score += 6.0,
        "1440p" => score += 5.0,
        "1080p" => score += 4.0,
        "720p" => score += 2.0,
        _ => {}
    }
    match parse_format(&result.format).as_str() {
        "REMUX" | "BLURAY" | "WEB-DL" => score += 2.0,
        "CAM" | "HDCAM" | "TS" | "TC" | "SCR" => score -= 6.0,
        _ => {}
    }
    if category != "all" && result.category == category {
        score += 25.0;
    }
    if result.size_bytes > 0 {
        score += 1.0;
    }
    if !result.published_at.is_empty() {
        if let Some(date) = parse_date(&result.published_at) {
            let age = chrono::Utc::now().signed_duration_since(date);
            if age.num_days() < 30 {
                score += 5.0;
            } else if age.num_days() < 180 {
                score += 2.0;
            }
        }
    }
    if !result.magnet.is_empty() || !result.torrent_url.is_empty() {
        score += 5.0;
    }
    score
}

fn dedupe_key(result: &SearchResult) -> String {
    if !result.info_hash.is_empty() {
        return format!("h|{}", result.info_hash.to_lowercase());
    }
    let magnet_hash = extract_info_hash(&result.magnet);
    if !magnet_hash.is_empty() {
        return format!("h|{}", magnet_hash);
    }
    if !result.magnet.is_empty() {
        return format!("m|{}", result.magnet.trim());
    }
    if !result.torrent_url.is_empty() {
        return format!("t|{}", result.torrent_url.trim());
    }
    String::new()
}

fn seeders_value(result: &SearchResult) -> i64 {
    result.seeders.unwrap_or(-1)
}

fn merge_result(loser: SearchResult, mut winner: SearchResult) -> SearchResult {
    if winner.magnet.is_empty() {
        winner.magnet = loser.magnet.clone();
    }
    if winner.torrent_url.is_empty() {
        winner.torrent_url = loser.torrent_url.clone();
    }
    if winner.info_url.is_empty() {
        winner.info_url = loser.info_url.clone();
    }
    if winner.info_hash.is_empty() {
        winner.info_hash = loser.info_hash.clone();
    }
    if winner.size_bytes == 0 {
        winner.size_bytes = loser.size_bytes;
    }
    if winner.seeders.is_none() {
        winner.seeders = loser.seeders;
    }
    if winner.leechers.is_none() {
        winner.leechers = loser.leechers;
    }
    if winner.published_at.is_empty() {
        winner.published_at = loser.published_at;
    }
    if winner.category == "all" && loser.category != "all" {
        winner.category = loser.category;
    }
    if winner.year == 0 {
        winner.year = loser.year;
    }
    if winner.season == 0 {
        winner.season = loser.season;
    }
    if winner.episode == 0 {
        winner.episode = loser.episode;
    }
    if winner.quality.is_empty() {
        winner.quality = loser.quality;
    }
    if winner.format.is_empty() {
        winner.format = loser.format;
    }
    if winner.imdb_id.is_empty() {
        winner.imdb_id = loser.imdb_id;
    }
    if winner.tmdb_id.is_empty() {
        winner.tmdb_id = loser.tmdb_id;
    }
    if winner.source_id.is_empty() {
        winner.source_id = loser.source_id;
    }
    winner
}

fn deduplicate(results: Vec<SearchResult>) -> Vec<SearchResult> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<SearchResult> = Vec::with_capacity(results.len());
    for item in results {
        let mut key = dedupe_key(&item);
        if key.is_empty() {
            key = format!(
                "f|{}|{}|{}",
                normalize_title(&item.title),
                item.size_bytes,
                item.source.to_lowercase()
            );
        }
        if let Some(&index) = seen.get(&key) {
            let existing = out[index].clone();
            if item.score > existing.score
                || (item.score == existing.score && seeders_value(&item) > seeders_value(&existing))
            {
                out[index] = merge_result(existing, item);
            } else {
                out[index] = merge_result(item, existing);
            }
            continue;
        }
        seen.insert(key, out.len());
        out.push(item);
    }
    out
}

fn sort_results(results: &mut [SearchResult]) {
    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| seeders_value(b).cmp(&seeders_value(a)))
            .then_with(|| b.published_at.cmp(&a.published_at))
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
            .then_with(|| a.title.cmp(&b.title))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve_routes<F>(expected_requests: usize, handler: F) -> (String, std::thread::JoinHandle<()>)
    where
        F: Fn(&str, &str) -> (u16, &'static str, String) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let addr = listener.local_addr().unwrap();
        let _ = listener.set_nonblocking(true);
        let handle = std::thread::spawn(move || {
            // Bounded wait: a client that retries or cancels may send fewer
            // requests than expected, and the mock must never block forever.
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut served = 0usize;
            while served < expected_requests && Instant::now() < deadline {
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(_) => break,
                };
                let _ = stream.set_nonblocking(false);
                served += 1;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req_str.lines().next().unwrap_or("");
                let parts: Vec<&str> = first_line.split_whitespace().collect();
                let path = parts.get(1).copied().unwrap_or("/");
                let body_part = req_str.split("\r\n\r\n").nth(1).unwrap_or("");
                let (status, content_type, body) = handler(path, body_part);
                let reason = match status {
                    200 => "OK",
                    429 => "Too Many Requests",
                    503 => "Service Unavailable",
                    _ => "Error",
                };
                let response = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    reason,
                    content_type,
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (format!("http://{}", addr), handle)
    }

    fn serve_once(content_type: &'static str, body: &'static str) -> (String, std::thread::JoinHandle<()>) {
        let body = body.to_string();
        serve_routes(1, move |_, _| (200, content_type, body.clone()))
    }

    #[test]
    fn parses_torznab_fixture() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel><item>
        <title>Dune 2021 1080p WEB-DL</title>
        <enclosure url="https://example.invalid/dune.torrent" length="123456" type="application/x-bittorrent"/>
        <torznab:attr name="seeders" value="42"/>
        <torznab:attr name="infohash" value="0123456789abcdef0123456789abcdef01234567"/>
        </item></channel></rss>"#;
        let items = parse_torznab(xml).expect("valid xml");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].attrs.get("seeders").map(String::as_str), Some("42"));
    }

    #[test]
    fn torrentio_cleans_query_and_handles_series_episodes() {
        let (mock_url, handle) = serve_routes(2, |path, _| {
            if path.starts_with("/catalog/series/top/search=Breaking%20Bad.json") {
                (
                    200,
                    "application/json",
                    r#"{"metas":[{"id":"tt0903747","imdb_id":"tt0903747","type":"series","name":"Breaking Bad","releaseInfo":"2008"}]}"#.into(),
                )
            } else if path == "/stream/series/tt0903747:2:3.json" {
                (
                    200,
                    "application/json",
                    r#"{"streams":[{"name":"Torrentio\n4k","title":"Breaking.Bad.S02.2009.2160p.WEB-DL\nBreaking Bad S02E03.mkv\n👤 99 💾 4.5 GB ⚙️ ThePirateBay","infoHash":"a584351126afcf50d32be068f3c9a62550d41ecc","behaviorHints":{"filename":"Breaking Bad S02E03.mkv"}}]}"#.into(),
                )
            } else {
                (404, "application/json", r#"{"error":"not found"}"#.into())
            }
        });
        let request = json!({
            "query": "Breaking Bad S02E03 2160p",
            "category": "tv",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torrentioUrl": format!("{}/manifest.json", mock_url),
            "cinemetaUrl": mock_url,
        });
        let response = handle_search(&request).expect("torrentio search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        let r = &response.results[0];
        assert_eq!(r.source, "torrentio");
        assert_eq!(r.season, 2);
        assert_eq!(r.episode, 3);
        assert_eq!(r.quality, "2160p");
        assert_eq!(r.format, "WEB-DL");
        assert_eq!(r.year, 2008);
        assert_eq!(r.seeders, Some(99));
        assert_eq!(r.imdb_id, "tt0903747");
    }

    #[test]
    fn torrentio_reports_upstream_failure_instead_of_empty_ok() {
        // One metadata lookup plus the failing stream call and its one retry.
        let (mock_url, handle) = serve_routes(3, |path, _| {
            if path.contains("catalog/movie/top/search=Dune.json") {
                (
                    200,
                    "application/json",
                    r#"{"metas":[{"id":"tt1160419","imdb_id":"tt1160419","type":"movie","name":"Dune","releaseInfo":"2021"}]}"#.into(),
                )
            } else {
                (503, "text/plain", "Service unavailable".into())
            }
        });
        let request = json!({
            "query": "Dune",
            "category": "movie",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torrentioUrl": mock_url,
            "cinemetaUrl": mock_url,
        });
        let response = handle_search(&request).expect("search completes");
        handle.join().unwrap();
        assert!(response.results.is_empty());
        let status = response.sources.iter().find(|s| s.name == "torrentio").unwrap();
        assert!(!status.ok);
        assert!(status.error.contains("503"));
    }

    #[test]
    fn searches_eztv_and_filters_exact_episode() {
        let (mock_url, handle) = serve_routes(2, |path, _| {
            if path.contains("/catalog/series/top/search=Breaking%20Bad.json") {
                (
                    200,
                    "application/json",
                    r#"{"metas":[{"id":"tt0903747","imdb_id":"tt0903747","type":"series","name":"Breaking Bad","releaseInfo":"2008"}]}"#.into(),
                )
            } else if path.contains("/api/get-torrents") {
                (
                    200,
                    "application/json",
                    r#"{"torrents":[
                        {"id":1,"hash":"0123456789abcdef0123456789abcdef01234567","title":"Breaking.Bad.S01E01.1080p.WEB-DL","season":"1","episode":"1","seeds":45,"peers":12,"size_bytes":"1073741824","date_released_unix":1700000000},
                        {"id":2,"hash":"0123456789abcdef0123456789abcdef01234568","title":"Breaking.Bad.S01E02.1080p.WEB-DL","season":"1","episode":"2","seeds":30,"peers":5,"size_bytes":"1073741824","date_released_unix":1700000000}
                    ]}"#.into(),
                )
            } else {
                (404, "text/plain", "not found".into())
            }
        });
        let request = json!({
            "query": "Breaking Bad S01E01",
            "category": "tv",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "eztvUrl": mock_url,
            "cinemetaUrl": mock_url,
        });
        let response = handle_search(&request).expect("eztv search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].source, "eztv");
        assert_eq!(response.results[0].season, 1);
        assert_eq!(response.results[0].episode, 1);
    }

    #[test]
    fn searches_internet_archive_and_skips_trailers() {
        let body = r#"{"response":{"docs":[
            {"identifier":"NightLivingDead1968","title":"Night of the Living Dead (1968)","year":1968,"item_size":1500000000,"publicdate":"2020-01-01T00:00:00Z"},
            {"identifier":"NightTrailer","title":"Night of the Living Dead Trailer","year":1968,"item_size":50000000}
        ]}}"#;
        let (mock_url, handle) = serve_once("application/json", body);
        let request = json!({
            "query": "Night of the Living Dead",
            "category": "movie",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "internetArchiveUrl": mock_url,
        });
        let response = handle_search(&request).expect("archive search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].source, "internetarchive");
        assert!(response.results[0].torrent_url.ends_with("NightLivingDead1968_archive.torrent"));
        assert_eq!(response.results[0].seeders, None);
    }

    #[test]
    fn searches_knaben_and_apibay_and_dedupes_partial_failure() {
        let (knaben_url, h1) = serve_routes(1, |_, req_body| {
            assert!(req_body.contains("Dune"));
            (
                200,
                "application/json",
                r#"{"hits":[{"title":"Dune (2021) [1080p] [WEBRip]","hash":"ED0DA850C273E3E15A819BDCBBF418BC85107EC8","bytes":2947989023,"seeders":1200,"peers":400,"date":"2021-10-17T15:00:20+00:00","details":"https://knaben.xyz/1","tracker":"The Pirate Bay","category":"Movies / HD"}]}"#.into(),
            )
        });
        let (apibay_url, h2) = serve_routes(1, |_, _| {
            (
                200,
                "application/json",
                r#"[{"id":"53190554","name":"Dune (2021) [1080p] [WEBRip]","info_hash":"ED0DA850C273E3E15A819BDCBBF418BC85107EC8","seeders":"1600","leechers":"500","size":"2947989023","added":"1634482853","category":"207","imdb":"tt1160419"}]"#.into(),
            )
        });
        let (failing_csv_url, h3) = serve_routes(2, |_, _| {
            (503, "text/plain", "Overloaded".into())
        });

        let request = json!({
            "query": "Dune 2021",
            "category": "movie",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "knabenUrl": knaben_url,
            "apibayUrl": apibay_url,
            "torrentsCsvUrl": failing_csv_url,
        });
        let response = handle_search(&request).expect("multi-source search");
        h1.join().unwrap();
        h2.join().unwrap();
        h3.join().unwrap();

        // Deduplicated to 1 result across Knaben + APIBay while torrents-csv failed -> partial: true!
        assert_eq!(response.results.len(), 1);
        assert!(response.partial);
        let csv_status = response.sources.iter().find(|s| s.name == "torrents-csv").unwrap();
        assert!(!csv_status.ok);
    }

    #[test]
    fn searches_prowlarr_endpoint() {
        let body = r#"[{"title":"Example Movie 2024 1080p BluRay","size":4294967296,"seeders":25,"leechers":4,"indexer":"MockIdx","infoHash":"0123456789abcdef0123456789abcdef01234567","magnetUrl":"magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Example"}]"#;
        let (url, handle) = serve_once("application/json", body);
        let request = json!({
            "query": "Example Movie",
            "category": "movie",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "prowlarr": {"url": url, "apiKey": "test-key"}
        });
        let response = handle_search(&request).expect("prowlarr search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].source, "prowlarr");
        assert_eq!(response.results[0].seeders, Some(25));
        let status = response.sources.iter().find(|s| s.name == "prowlarr").unwrap();
        assert!(status.ok);
    }

    #[test]
    fn searches_direct_torznab_endpoint() {
        let body = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel>
        <item>
          <title>Example.Show.S02E03.1080p.WEB-DL</title>
          <guid>https://indexer.example/details/2</guid>
          <link>https://indexer.example/download/2.torrent</link>
          <pubDate>Tue, 03 Jan 2023 15:04:05 +0000</pubDate>
          <enclosure url="https://indexer.example/download/2.torrent" length="987654321" type="application/x-bittorrent"/>
          <torznab:attr name="seeders" value="11"/>
          <torznab:attr name="leechers" value="2"/>
          <torznab:attr name="infohash" value="abcdef0123456789abcdef0123456789abcdef01"/>
          <torznab:attr name="category" value="TV"/>
        </item></channel></rss>"#;
        let (url, handle) = serve_once("application/rss+xml", body);
        let request = json!({
            "query": "Example Show",
            "category": "all",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torznab": [{"name": "mockznab", "url": url, "apiKey": "test-key"}]
        });
        let response = handle_search(&request).expect("torznab search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].category, "tv");
        assert_eq!(response.results[0].size_bytes, 987654321);
        let status = response
            .sources
            .iter()
            .find(|s| s.name == "mockznab")
            .unwrap();
        assert!(status.ok);
    }

    #[test]
    fn filters_exact_episode_and_enriches_metadata() {
        let body = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel>
        <item>
          <title>Example.Show.S02E03.1080p.WEB-DL</title>
          <guid>https://indexer.example/details/3</guid>
          <link>https://indexer.example/download/3.torrent</link>
          <enclosure url="https://indexer.example/download/3.torrent" length="1000" type="application/x-bittorrent"/>
          <torznab:attr name="seeders" value="11"/>
          <torznab:attr name="infohash" value="abcdef0123456789abcdef0123456789abcdef01"/>
          <torznab:attr name="category" value="TV"/>
        </item>
        <item>
          <title>Example.Show.S02E04.1080p.WEB-DL</title>
          <guid>https://indexer.example/details/4</guid>
          <link>https://indexer.example/download/4.torrent</link>
          <enclosure url="https://indexer.example/download/4.torrent" length="1000" type="application/x-bittorrent"/>
          <torznab:attr name="seeders" value="9"/>
          <torznab:attr name="infohash" value="abcdef0123456789abcdef0123456789abcdef02"/>
          <torznab:attr name="category" value="TV"/>
        </item></channel></rss>"#;
        let (url, handle) = serve_once("application/rss+xml", body);
        let request = json!({
            "query": "Example Show S02E03",
            "category": "tv",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torznab": [{"name": "mockznab", "url": url, "apiKey": "test-key"}]
        });
        let response = handle_search(&request).expect("torznab search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        let result = &response.results[0];
        assert_eq!(result.season, 2);
        assert_eq!(result.episode, 3);
        assert_eq!(result.quality, "1080p");
        assert_eq!(result.format, "WEB-DL");
    }

    #[test]
    fn progressive_search_starts_and_cancels_cleanly() {
        let (url, _handle) = serve_routes(1, |_, _| {
            std::thread::sleep(Duration::from_millis(400));
            (200, "application/json", r#"{"torrents":[]}"#.into())
        });
        let start_req = json!({
            "query": "Slow Query",
            "category": "all",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torrentsCsvUrl": url,
        });
        let initial = handle_start_search(&start_req).expect("start search");
        assert!(initial.in_progress);
        let cancelled = handle_cancel_search(&json!({ "searchId": initial.search_id })).unwrap();
        assert!(cancelled);
        std::thread::sleep(Duration::from_millis(80));
        let polled = handle_poll_search(&json!({ "searchId": initial.search_id })).unwrap();
        assert!(polled.cancelled);
        assert!(!polled.in_progress);
    }

    #[test]
    fn torrentio_resolves_type_and_year_for_bare_imdb_ids() {
        // The series metadata is resolved first and the cached result is reused
        // by the Torrentio job, so only the meta and the stream call are made.
        let (mock_url, handle) = serve_routes(2, |path, _| {
            if path == "/meta/movie/tt0903747.json" {
                (200, "application/json", "{}".to_string())
            } else if path == "/meta/series/tt0903747.json" {
                (
                    200,
                    "application/json",
                    r#"{"meta":{"id":"tt0903747","imdb_id":"tt0903747","type":"series","name":"Breaking Bad","releaseInfo":"2008-2013"}}"#.into(),
                )
            } else if path == "/stream/series/tt0903747.json" {
                (
                    200,
                    "application/json",
                    r#"{"streams":[{"name":"Torrentio\n1080p","title":"Breaking.Bad.S01E01.1080p.BluRay\nBreaking.Bad.S01E01.1080p.BluRay.mkv\n👤 120 💾 1.5 GB ⚙️ EZTV","infoHash":"1111111111111111111111111111111111111111","behaviorHints":{"filename":"Breaking.Bad.S01E01.1080p.BluRay.mkv"}}]}"#.into(),
                )
            } else {
                (404, "application/json", "{}".into())
            }
        });
        let request = json!({
            "query": "tt0903747",
            "category": "all",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torrentioUrl": mock_url,
            "cinemetaUrl": mock_url,
        });
        let response = handle_search(&request).expect("torrentio imdb search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 1);
        let r = &response.results[0];
        assert_eq!(r.source, "torrentio");
        assert_eq!(r.category, "tv");
        assert_eq!(r.year, 2008);
        assert_eq!(r.imdb_id, "tt0903747");
        let status = response.sources.iter().find(|s| s.name == "torrentio").unwrap();
        assert!(status.ok);
        assert_eq!(status.count, 1);
    }

    #[test]
    fn torrentio_unknown_imdb_id_returns_an_honest_zero() {
        let (mock_url, handle) = serve_routes(2, |_, _| (200, "application/json", "{}".into()));
        let request = json!({
            "query": "tt99999999",
            "category": "all",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torrentioUrl": mock_url,
            "cinemetaUrl": mock_url,
        });
        let response = handle_search(&request).expect("torrentio unknown id");
        handle.join().unwrap();
        assert!(response.results.is_empty());
        let status = response.sources.iter().find(|s| s.name == "torrentio").unwrap();
        assert!(status.ok);
        assert_eq!(status.count, 0);
    }

    #[test]
    fn torrentio_keeps_season_packs_at_episode_zero() {
        let (mock_url, handle) = serve_routes(2, |path, _| {
            if path == "/meta/series/tt0903747.json" {
                (
                    200,
                    "application/json",
                    r#"{"meta":{"id":"tt0903747","imdb_id":"tt0903747","type":"series","name":"Breaking Bad","releaseInfo":"2008-2013"}}"#.into(),
                )
            } else if path == "/stream/series/tt0903747:2:3.json" {
                (
                    200,
                    "application/json",
                    r#"{"streams":[
                        {"name":"Torrentio\n1080p","title":"Breaking.Bad.S02.1080p.BluRay\nBreaking.Bad.S02.1080p.BluRay.mkv\n👤 90 💾 12 GB ⚙️ RARBG","infoHash":"2222222222222222222222222222222222222222","behaviorHints":{"filename":"Breaking.Bad.S02.1080p.BluRay.mkv"}},
                        {"name":"Torrentio\n1080p","title":"Breaking.Bad.S02E03.1080p.BluRay\nBreaking.Bad.S02E03.1080p.BluRay.mkv\n👤 80 💾 2 GB ⚙️ RARBG","infoHash":"3333333333333333333333333333333333333333","behaviorHints":{"filename":"Breaking.Bad.S02E03.1080p.BluRay.mkv"}}
                    ]}"#.into(),
                )
            } else {
                (404, "application/json", "{}".into())
            }
        });
        let request = json!({
            "query": "tt0903747 S02E03",
            "category": "tv",
            "limit": 20,
            "timeoutMs": 5000,
            "bypassCache": true,
            "torrentioUrl": mock_url,
            "cinemetaUrl": mock_url,
        });
        let response = handle_search(&request).expect("torrentio season pack search");
        handle.join().unwrap();
        assert_eq!(response.results.len(), 2);
        let pack = response
            .results
            .iter()
            .find(|r| r.title.contains("S02.1080p"))
            .expect("season pack result");
        assert_eq!(pack.season, 2);
        assert_eq!(pack.episode, 0);
        let episode = response
            .results
            .iter()
            .find(|r| r.title.contains("S02E03"))
            .expect("episode result");
        assert_eq!(episode.season, 2);
        assert_eq!(episode.episode, 3);
    }

    #[test]
    #[ignore]
    fn probe_live_results() {
        for (query, category) in [
            ("Dune 2021", "movie"),
            ("Breaking Bad S02E03", "tv"),
            ("Breaking Bad S02", "tv"),
            ("tt0903747", "all"),
        ] {
            let request = json!({
                "query": query,
                "category": category,
                "limit": 40,
                "timeoutMs": 20000,
                "bypassCache": true,
                "torrentioUrl": "https://torrentio.strem.fun",
                "eztvUrl": "https://eztvx.to",
                "knabenUrl": "https://api.knaben.org/v1",
                "apibayUrl": "https://apibay.org",
                "torrentsCsvUrl": "https://torrents-csv.com",
                "torznab": []
            });
            let response = handle_search(&request).expect("probe search");
            println!("=== {} [{}] results={}", query, category, response.results.len());
            for s in &response.sources {
                println!("  src {} ok={} n={} took={}ms err={}", s.name, s.ok, s.count, s.elapsed_ms, s.error);
            }
            for r in response.results.iter().take(8) {
                println!(
                    "  [{}] y{} s{}e{} q={} f={} size={} seeds={:?} :: {}",
                    r.source, r.year, r.season, r.episode, r.quality, r.format, r.size_bytes, r.seeders, r.title
                );
            }
        }
    }

    #[test]
    #[ignore]
    fn torrentio_live_smoke() {
        let request = json!({
            "query": "Dune 2021 2160p",
            "category": "movie",
            "limit": 20,
            "timeoutMs": 20000,
            "bypassCache": true,
            "torrentioUrl": "https://torrentio.strem.fun",
            "eztvUrl": "https://eztvx.to",
            "internetArchiveUrl": "https://archive.org",
            "torrentsCsvUrl": "https://torrents-csv.com",
            "knabenUrl": "https://api.knaben.org/v1",
            "apibayUrl": "https://apibay.org",
            "torznab": []
        });
        let response = handle_search(&request).expect("search should complete");
        assert!(!response.sources.is_empty());
        println!(
            "sources={:?} results={}",
            response
                .sources
                .iter()
                .map(|s| (s.name.clone(), s.ok, s.count, s.error.clone()))
                .collect::<Vec<_>>(),
            response.results.len()
        );
        let torrentio = response.sources.iter().find(|s| s.name == "torrentio").unwrap();
        assert!(torrentio.ok);
        assert!(torrentio.count > 0);
    }

    #[test]
    fn deduplicates_same_hash() {
        let a = SearchResult {
            title: "One".into(),
            info_hash: "aa".into(),
            score: 1.0,
            seeders: Some(5),
            ..SearchResult::default()
        };
        let b = SearchResult {
            title: "Two".into(),
            info_hash: "aa".into(),
            score: 2.0,
            seeders: Some(6),
            ..SearchResult::default()
        };
        let out = deduplicate(vec![a, b]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Two");
    }
}
