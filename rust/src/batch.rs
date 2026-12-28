use chrono::{Datelike, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::IpAddr;
use std::time::{Duration, Instant};
use url::{Host, Url};

const MAX_TOTAL_FETCH_BYTES: usize = 32 << 20; // 32 MiB across all fetched torrents in one ZIP
const MAX_DIRECT_ZIP_BYTES: u64 = 1 << 30; // 1 GiB across direct download files in one ZIP
const MAX_TORRENT_FILE_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_MAX_ITEMS: i64 = 20;
const HARD_MAX_ITEMS: i64 = 100;
const BATCH_BUDGET: Duration = Duration::from_secs(55);
const TORRENT_TIMEOUT: Duration = Duration::from_secs(20);
const USER_AGENT: &str = "CineBridge-Android/1.0";

// ---------------------------------------------------------------------------
// Request / response models
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchZipRequest {
    #[serde(default)]
    out_path: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    max_items: Option<i64>,
    #[serde(default)]
    items: Vec<BatchZipItem>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchZipItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    torrent_url: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    magnet: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchZipOutcome {
    pub path: String,
    pub filename: String,
    pub size_bytes: u64,
    pub entry_count: usize,
    pub entries: Vec<String>,
    pub failures: Vec<String>,
    pub warnings: Vec<String>,
    pub item_count: usize,
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn handle_batch_zip(req: &Value) -> Result<BatchZipOutcome, String> {
    let request: BatchZipRequest =
        serde_json::from_value(req.clone()).map_err(|_| "invalid batch request".to_string())?;
    handle_batch_request(request, false)
}

fn normalize_max_items(raw: Option<i64>) -> i64 {
    match raw {
        Some(value) if value > 0 => value.min(HARD_MAX_ITEMS),
        _ => DEFAULT_MAX_ITEMS,
    }
}

fn handle_batch_request(req: BatchZipRequest, allow_local: bool) -> Result<BatchZipOutcome, String> {
    let max_items = normalize_max_items(req.max_items);
    if req.items.is_empty() {
        return Err("items is required".into());
    }
    if req.items.len() as i64 > max_items {
        return Err(format!("too many items: maximum is {max_items}"));
    }
    let out_path = req.out_path.trim().to_string();
    if out_path.is_empty() {
        return Err("outPath is required".into());
    }

    let archive_name = if !req.filename.trim().is_empty() {
        let raw = req.filename.trim();
        validate_batch_name(raw).map_err(|e| format!("filename: {e}"))?;
        safe_batch_archive_name(raw)
    } else {
        batch_zip_filename()
    };

    // Validate explicit names and reject path traversal before touching the filesystem.
    let mut names = Vec::with_capacity(req.items.len());
    for (index, item) in req.items.iter().enumerate() {
        let mut raw = item.filename.trim().to_string();
        if raw.is_empty() {
            raw = item.path.trim().to_string();
        }
        let mut name = String::new();
        if !raw.is_empty() {
            validate_batch_name(&raw).map_err(|e| format!("item {}: {e}", index + 1))?;
            name = strip_batch_extension(&raw);
        }
        if name.is_empty() {
            name = sanitize_batch_name(&item.title, &item.id, index + 1);
        }
        names.push(name);
    }

    write_batch_zip(&req, names, archive_name, out_path, allow_local)
}

fn write_batch_zip(
    req: &BatchZipRequest,
    names: Vec<String>,
    archive_name: String,
    out_path: String,
    allow_local: bool,
) -> Result<BatchZipOutcome, String> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&out_path)
        .map_err(|_| "could not prepare download".to_string())?;
    let result = write_batch_zip_inner(req, names, archive_name, out_path.clone(), file, allow_local);
    if result.is_err() {
        let _ = std::fs::remove_file(&out_path);
    }
    result
}

fn write_batch_zip_inner(
    req: &BatchZipRequest,
    names: Vec<String>,
    archive_name: String,
    out_path: String,
    file: File,
    allow_local: bool,
) -> Result<BatchZipOutcome, String> {
    let mut zip = ZipArchive::new(file);
    let mut failures: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut fetched_total: usize = 0;
    let mut direct_total: u64 = 0;
    let deadline = Instant::now() + BATCH_BUDGET;

    for (index, item) in req.items.iter().enumerate() {
        let label = batch_item_label(item, &names[index]);
        if item.kind.trim().eq_ignore_ascii_case("file") {
            let timeout = remaining_timeout(deadline).unwrap_or(Duration::from_millis(1));
            let fetched = match open_batch_file(item, allow_local, timeout) {
                Ok(response) => response,
                Err(error) => {
                    failures.push(format!("{label}: {error}"));
                    continue;
                }
            };
            let remaining = MAX_DIRECT_ZIP_BYTES.saturating_sub(direct_total);
            if let Some(length) = fetched.content_length {
                if length > remaining {
                    failures_or_skipped_warning(&mut warnings, &label);
                    continue;
                }
            }
            let extension = batch_file_extension(item, &fetched);
            let entry_name = zip.unique_name(&names[index], &extension);
            let pending = match zip.begin_entry(&entry_name) {
                Ok(entry) => entry,
                Err(error) => return Err(format!("batch zip write failed: {error}")),
            };
            let mut reader = fetched.response.into_reader();
            let mut pending = pending;
            let mut size_written: u64 = 0;
            let mut buffer = [0u8; 64 * 1024];
            let mut warning: Option<String> = None;
            let mut failure: Option<String> = None;
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        if size_written + count as u64 > remaining {
                            warning = Some(format!(
                                "{label}: skipped because it is larger than the remaining ZIP space"
                            ));
                            break;
                        }
                        if let Err(error) = pending.write_chunk(&buffer[..count]) {
                            failure = Some(format!("{label}: download failed: {error}"));
                            break;
                        }
                        size_written += count as u64;
                    }
                    Err(error) => {
                        failure = Some(format!("{label}: download failed: {error}"));
                        break;
                    }
                }
            }
            if let Some(message) = warning {
                pending.abort();
                warnings.push(message);
                continue;
            }
            if let Some(message) = failure {
                pending.abort();
                failures.push(message);
                continue;
            }
            if let Err(error) = pending.finish() {
                return Err(format!("batch zip write failed: {error}"));
            }
            direct_total += size_written;
            zip.payload_entries += 1;
            continue;
        }

        let timeout = remaining_timeout(deadline).unwrap_or(Duration::from_millis(1));
        let (extension, data) = match resolve_batch_item(item, allow_local, timeout) {
            Ok(result) => result,
            Err(error) => {
                failures.push(format!("{label}: {error}"));
                continue;
            }
        };
        fetched_total += data.len();
        if fetched_total > MAX_TOTAL_FETCH_BYTES {
            warnings.push(format!(
                "{label}: skipped because the batch size limit was reached"
            ));
            continue;
        }
        let entry_name = zip.unique_name(&names[index], &extension);
        if let Err(error) = zip.write_bytes_entry(&entry_name, &data) {
            return Err(format!("batch zip write failed: {error}"));
        }
        zip.payload_entries += 1;
    }

    if zip.payload_entries == 0 {
        let mut reasons = failures.clone();
        reasons.extend(warnings.iter().cloned());
        return Err(match reasons.first() {
            Some(first) if !first.is_empty() => {
                format!("no items could be downloaded: {first}")
            }
            _ => "no items could be downloaded".to_string(),
        });
    }

    if !failures.is_empty() {
        let note = format!(
            "Some selected items could not be added to this archive:\n\n{}\n",
            failures.join("\n")
        );
        let name = zip.unique_name("_errors", ".txt");
        if let Err(error) = zip.write_bytes_entry(&name, note.as_bytes()) {
            return Err(format!("batch zip write failed: {error}"));
        }
    }
    if !warnings.is_empty() {
        let note = format!(
            "Some selected items were skipped to keep the archive within limits:\n\n{}\n",
            warnings.join("\n")
        );
        let name = zip.unique_name("_warnings", ".txt");
        if let Err(error) = zip.write_bytes_entry(&name, note.as_bytes()) {
            return Err(format!("batch zip write failed: {error}"));
        }
    }

    let entry_count = zip.payload_entries;
    let entries = zip.entry_names.clone();
    let size_bytes = zip.finish().map_err(|e| format!("batch zip close failed: {e}"))?;
    Ok(BatchZipOutcome {
        path: out_path,
        filename: archive_name,
        size_bytes,
        entry_count,
        entries,
        failures,
        warnings,
        item_count: req.items.len(),
    })
}

fn failures_or_skipped_warning(warnings: &mut Vec<String>, label: &str) {
    warnings.push(format!(
        "{label}: skipped because it is larger than the remaining ZIP space"
    ));
}

fn remaining_timeout(deadline: Instant) -> Option<Duration> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        None
    } else {
        Some(remaining)
    }
}

// ---------------------------------------------------------------------------
// Item resolution (search results)
// ---------------------------------------------------------------------------

fn resolve_batch_item(
    item: &BatchZipItem,
    allow_local: bool,
    timeout: Duration,
) -> Result<(String, Vec<u8>), String> {
    let torrent_url = if !item.torrent_url.trim().is_empty() {
        item.torrent_url.trim()
    } else {
        item.url.trim()
    };
    let magnet = item.magnet.trim();
    let mut torrent_error: Option<String> = None;
    if !torrent_url.is_empty() {
        let torrent_timeout = timeout.min(TORRENT_TIMEOUT);
        match fetch_torrent_file(torrent_url, allow_local, torrent_timeout) {
            Ok(data) => return Ok((".torrent".to_string(), data)),
            Err(error) => torrent_error = Some(error),
        }
    }
    if !magnet.is_empty() {
        if !magnet.to_ascii_lowercase().starts_with("magnet:?") {
            return Err(match torrent_error {
                Some(error) => format!("{error}; invalid magnet link"),
                None => "invalid magnet link".to_string(),
            });
        }
        let mut bytes = magnet.as_bytes().to_vec();
        bytes.push(b'\n');
        return Ok((".magnet".to_string(), bytes));
    }
    match torrent_error {
        Some(error) => Err(error),
        None => Err("no torrent URL or magnet link".to_string()),
    }
}

fn fetch_torrent_file(
    raw_url: &str,
    allow_local: bool,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let raw_url = raw_url.trim();
    if raw_url.is_empty() {
        return Err("torrentUrl is required".into());
    }
    let fetched = fetch_following(raw_url, allow_local, UrlKind::Torrent, timeout)?;
    if !(200..300).contains(&fetched.status) {
        return Err(format!(
            "failed to fetch torrent file (status {})",
            fetched.status
        ));
    }
    let mut data = Vec::new();
    fetched
        .response
        .into_reader()
        .take(MAX_TORRENT_FILE_BYTES)
        .read_to_end(&mut data)
        .map_err(|_| "failed to read torrent file".to_string())?;
    if data.is_empty() {
        return Err("torrent file was empty".into());
    }
    if data[0] != b'd' {
        return Err("URL did not return a .torrent file".into());
    }
    Ok(data)
}

// ---------------------------------------------------------------------------
// Direct file streaming (Downloads tab)
// ---------------------------------------------------------------------------

fn open_batch_file(
    item: &BatchZipItem,
    allow_local: bool,
    timeout: Duration,
) -> Result<FetchedResponse, String> {
    let raw_url = if !item.url.trim().is_empty() {
        item.url.trim()
    } else {
        item.torrent_url.trim()
    };
    if raw_url.is_empty() {
        return Err("download URL is required".into());
    }
    let fetched = fetch_following(raw_url, allow_local, UrlKind::Download, timeout)?;
    if !(200..300).contains(&fetched.status) {
        return Err(format!("download failed with status {}", fetched.status));
    }
    Ok(fetched)
}

fn batch_file_extension(item: &BatchZipItem, response: &FetchedResponse) -> String {
    if let Some(extension) = safe_batch_extension(&item.filename) {
        return extension;
    }
    if let Some(extension) = safe_batch_extension(&item.path) {
        return extension;
    }
    if let Some(name) = content_disposition_filename(&response.content_disposition) {
        if let Some(extension) = safe_batch_extension(&name) {
            return extension;
        }
    }
    if let Ok(parsed) = Url::parse(&response.final_url) {
        if let Some(extension) = safe_batch_extension(parsed.path()) {
            return extension;
        }
    }
    ".bin".to_string()
}

fn content_disposition_filename(header: &str) -> Option<String> {
    for part in header.split(';').skip(1) {
        let Some((key, raw_value)) = part.trim().split_once('=') else {
            continue;
        };
        let key = key.trim();
        if !key.eq_ignore_ascii_case("filename") && !key.eq_ignore_ascii_case("filename*") {
            continue;
        }
        let mut value = raw_value.trim().trim_matches('"').trim().to_string();
        if key.eq_ignore_ascii_case("filename*") {
            if let Some(index) = value.rfind("''") {
                value = value[index + 2..].trim().to_string();
            }
        }
        if !value.is_empty() {
            return Some(value);
        }
    }
    None
}

fn safe_batch_extension(name: &str) -> Option<String> {
    let trimmed = name.trim();
    let base = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let dot = base.rfind('.')?;
    let extension = base[dot..].to_ascii_lowercase();
    if extension.len() < 2 || extension.len() > 12 {
        return None;
    }
    if extension[1..]
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    {
        Some(extension)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// HTTP fetching with SSRF + redirect protection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum UrlKind {
    Torrent,
    Download,
}

struct FetchedResponse {
    status: u16,
    content_length: Option<u64>,
    content_disposition: String,
    final_url: String,
    response: ureq::Response,
}

fn parse_public_url(raw: &str, allow_local: bool, kind: UrlKind) -> Result<Url, String> {
    let invalid = match kind {
        UrlKind::Torrent => "invalid torrent URL",
        UrlKind::Download => "invalid download URL",
    };
    let parsed = Url::parse(raw).map_err(|_| invalid.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(match kind {
            UrlKind::Torrent => "torrent URL must use http or https".to_string(),
            UrlKind::Download => "download URL must use http or https".to_string(),
        });
    }
    let host_allowed = parsed.host().map(|host| !host_blocked(host, allow_local)).unwrap_or(false);
    if !host_allowed {
        return Err(match kind {
            UrlKind::Torrent => "torrent URL host is not allowed".to_string(),
            UrlKind::Download => "download URL host is not allowed".to_string(),
        });
    }
    Ok(parsed)
}

fn host_blocked(host: Host<&str>, allow_local: bool) -> bool {
    if allow_local {
        return false;
    }
    match host {
        Host::Domain(domain) => {
            let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
            domain.is_empty()
                || domain == "localhost"
                || domain.ends_with(".localhost")
                || domain.ends_with(".local")
                || domain.ends_with(".internal")
        }
        Host::Ipv4(address) => ip_blocked(IpAddr::V4(address)),
        Host::Ipv6(address) => ip_blocked(IpAddr::V6(address)),
    }
}

fn ip_blocked(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(address) => {
            address.is_loopback()
                || address.is_private()
                || address.is_link_local()
                || address.is_multicast()
                || address.is_unspecified()
        }
        IpAddr::V6(address) => {
            if let Some(mapped) = address.to_ipv4_mapped() {
                return ip_blocked(IpAddr::V4(mapped));
            }
            let first = address.segments()[0];
            address.is_loopback()
                || address.is_unspecified()
                || address.is_multicast()
                || (first & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (first & 0xffc0) == 0xfe80 // link-local unicast fe80::/10
                || (first & 0xffc0) == 0xfec0 // deprecated site-local fec0::/10
        }
    }
}

fn fetch_following(
    raw_url: &str,
    allow_local: bool,
    kind: UrlKind,
    timeout: Duration,
) -> Result<FetchedResponse, String> {
    let error_prefix = match kind {
        UrlKind::Torrent => "failed to fetch torrent file",
        UrlKind::Download => "download failed",
    };
    let mut current = parse_public_url(raw_url, allow_local, kind)?;
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(6).min(timeout))
        .build();
    let mut redirects = 0usize;
    loop {
        let result = agent
            .get(current.as_str())
            .timeout(timeout)
            .set("User-Agent", USER_AGENT)
            .set("Accept-Encoding", "identity")
            .call();
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(transport)) => {
                return Err(format!("{error_prefix}: {transport}"));
            }
        };
        let status = response.status();
        if (300..400).contains(&status) {
            let location = response.header("location").unwrap_or("").trim().to_string();
            if location.is_empty() {
                return finish_fetch(current, response);
            }
            if redirects >= 4 {
                return Err(format!("{error_prefix}: too many redirects"));
            }
            let next = current
                .join(&location)
                .map_err(|_| format!("{error_prefix}: blocked redirect"))?;
            if !matches!(next.scheme(), "http" | "https") {
                return Err(format!("{error_prefix}: blocked redirect scheme"));
            }
            if next
                .host()
                .map(|host| host_blocked(host, allow_local))
                .unwrap_or(true)
            {
                return Err(format!("{error_prefix}: blocked redirect host"));
            }
            current = next;
            redirects += 1;
            continue;
        }
        return finish_fetch(current, response);
    }
}

fn finish_fetch(current: Url, response: ureq::Response) -> Result<FetchedResponse, String> {
    let status = response.status();
    let content_length = response
        .header("content-length")
        .and_then(|value| value.trim().parse::<u64>().ok());
    let content_disposition = response.header("content-disposition").unwrap_or("").to_string();
    Ok(FetchedResponse {
        status,
        content_length,
        content_disposition,
        final_url: current.to_string(),
        response,
    })
}

// ---------------------------------------------------------------------------
// Naming helpers (ported from the web backend)
// ---------------------------------------------------------------------------

fn batch_zip_filename() -> String {
    format!(
        "cinebridge-batch-{}.zip",
        Utc::now().format("%Y%m%d-%H%M%S")
    )
}

/// Rejects absolute paths, separators, traversal segments, NUL bytes and control characters.
fn validate_batch_name(raw: &str) -> Result<(), String> {
    if raw.len() > 200 {
        return Err("filename is too long".into());
    }
    if raw.contains('\0') {
        return Err("filename contains a NUL byte".into());
    }
    if raw.contains('/') || raw.contains('\\') {
        return Err("filename must not contain path separators".into());
    }
    if raw == "." || raw == ".." || raw.contains("..") {
        return Err("filename must not contain path traversal".into());
    }
    if raw.contains(':') {
        return Err("filename must not contain a drive or scheme separator".into());
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err("filename contains control characters".into());
    }
    Ok(())
}

fn strip_batch_extension(name: &str) -> String {
    let lower = name.to_lowercase();
    for extension in [".torrent", ".magnet"] {
        if lower.ends_with(extension) {
            return name[..name.len() - extension.len()].trim().to_string();
        }
    }
    name.trim().to_string()
}

fn sanitize_batch_name(title: &str, id: &str, index: usize) -> String {
    let mut raw = title.trim();
    if raw.is_empty() {
        raw = id.trim();
    }
    let fallback = format!("item-{index}");
    if raw.is_empty() {
        return fallback;
    }
    let stripped = strip_batch_extension(raw);
    let mut out = String::new();
    for c in stripped.chars() {
        if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')') {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    let mut out = out.trim_matches(|c| c == '.' || c == ' ').to_string();
    if out.is_empty() || out == "." || out == ".." {
        out = fallback.clone();
    }
    let chars: Vec<char> = out.chars().collect();
    if chars.len() > 80 {
        out = chars[..80]
            .iter()
            .collect::<String>()
            .trim_matches(|c| c == '.' || c == ' ')
            .to_string();
    }
    if out.is_empty() {
        out = fallback;
    }
    out
}

fn unique_batch_name(used: &mut HashSet<String>, base: &str, extension: &str) -> String {
    let base = base.strip_suffix(extension).unwrap_or(base);
    let name = format!("{base}{extension}");
    if used.insert(name.to_lowercase()) {
        return name;
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base} ({suffix}){extension}");
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn safe_batch_archive_name(raw: &str) -> String {
    let mut raw = raw.trim();
    if raw.to_ascii_lowercase().ends_with(".zip") {
        raw = raw[..raw.len() - 4].trim();
    }
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | ',') {
            out.push(c);
        } else {
            out.push('.');
        }
    }
    let mut out = out.trim_matches(|c| c == '.' || c == ' ').to_string();
    let chars: Vec<char> = out.chars().collect();
    if chars.len() > 150 {
        out = chars[..150]
            .iter()
            .collect::<String>()
            .trim_matches(|c| c == '.' || c == ' ')
            .to_string();
    }
    if out.is_empty() {
        out = format!("cinebridge-batch-{}", Utc::now().format("%Y%m%d-%H%M%S"));
    }
    format!("{out}.zip")
}

fn batch_item_label(item: &BatchZipItem, fallback: &str) -> String {
    let title = item.title.trim();
    if !title.is_empty() {
        return title.to_string();
    }
    let id = item.id.trim();
    if !id.is_empty() {
        return id.to_string();
    }
    fallback.to_string()
}

// ---------------------------------------------------------------------------
// Minimal stored ZIP writer (no external dependencies)
// ---------------------------------------------------------------------------

const fn make_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = make_crc_table();

fn crc32_init() -> u32 {
    0xFFFF_FFFF
}

fn crc32_update(mut state: u32, data: &[u8]) -> u32 {
    for &byte in data {
        let index = ((state ^ byte as u32) & 0xff) as usize;
        state = CRC_TABLE[index] ^ (state >> 8);
    }
    state
}

fn crc32_final(state: u32) -> u32 {
    state ^ 0xFFFF_FFFF
}

fn dos_datetime_now() -> (u16, u16) {
    let now = Utc::now();
    let year = now.year().clamp(1980, 2107) as u32;
    let date = (((year - 1980) << 9) | ((now.month() as u32) << 5) | now.day() as u32) as u16;
    let time = (((now.hour() as u32) << 11)
        | ((now.minute() as u32) << 5)
        | ((now.second() as u32) / 2)) as u16;
    (time, date)
}

fn local_header(name: &str, crc: u32, size: u32, time: u16, date: u16) -> Vec<u8> {
    let mut header = Vec::with_capacity(30 + name.len());
    header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    header.extend_from_slice(&20u16.to_le_bytes());
    header.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
    header.extend_from_slice(&0u16.to_le_bytes()); // stored
    header.extend_from_slice(&time.to_le_bytes());
    header.extend_from_slice(&date.to_le_bytes());
    header.extend_from_slice(&crc.to_le_bytes());
    header.extend_from_slice(&size.to_le_bytes());
    header.extend_from_slice(&size.to_le_bytes());
    header.extend_from_slice(&(name.len() as u16).to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(name.as_bytes());
    header
}

struct ZipCentralEntry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
    dos_time: u16,
    dos_date: u16,
}

struct PendingEntry<'a> {
    archive: &'a mut ZipArchive,
    name: String,
    offset: u64,
    crc_state: u32,
    size: u64,
    dos_time: u16,
    dos_date: u16,
}

impl<'a> PendingEntry<'a> {
    fn write_chunk(&mut self, data: &[u8]) -> Result<(), String> {
        if data.is_empty() {
            return Ok(());
        }
        if self.size + data.len() as u64 > u32::MAX as u64 {
            return Err("file is too large for one ZIP".into());
        }
        self.crc_state = crc32_update(self.crc_state, data);
        self.archive
            .file
            .write_all(data)
            .map_err(|e| format!("could not write entry: {e}"))?;
        self.size += data.len() as u64;
        Ok(())
    }

    fn finish(self) -> Result<(), String> {
        let PendingEntry {
            archive,
            name,
            offset,
            crc_state,
            size,
            dos_time,
            dos_date,
        } = self;
        let crc = crc32_final(crc_state);
        let size_u32 = size as u32;
        archive
            .file
            .seek(SeekFrom::Start(offset + 14))
            .map_err(|e| format!("could not finalize entry: {e}"))?;
        let mut patch = Vec::with_capacity(12);
        patch.extend_from_slice(&crc.to_le_bytes());
        patch.extend_from_slice(&size_u32.to_le_bytes());
        patch.extend_from_slice(&size_u32.to_le_bytes());
        archive
            .file
            .write_all(&patch)
            .map_err(|e| format!("could not finalize entry: {e}"))?;
        let end = offset + 30 + name.len() as u64 + size;
        archive
            .file
            .seek(SeekFrom::Start(end))
            .map_err(|e| format!("could not finalize entry: {e}"))?;
        archive.entries.push(ZipCentralEntry {
            name: name.clone(),
            crc,
            size: size_u32,
            offset: offset as u32,
            dos_time,
            dos_date,
        });
        archive.entry_names.push(name);
        Ok(())
    }

    fn abort(self) {
        let PendingEntry {
            archive,
            name,
            offset,
            ..
        } = self;
        let _ = archive.file.set_len(offset);
        let _ = archive.file.seek(SeekFrom::Start(offset));
        archive.used_names.remove(&name.to_lowercase());
    }
}

struct ZipArchive {
    file: File,
    entries: Vec<ZipCentralEntry>,
    entry_names: Vec<String>,
    used_names: HashSet<String>,
    payload_entries: usize,
}

impl ZipArchive {
    fn new(file: File) -> Self {
        ZipArchive {
            file,
            entries: Vec::new(),
            entry_names: Vec::new(),
            used_names: HashSet::new(),
            payload_entries: 0,
        }
    }

    fn unique_name(&mut self, base: &str, extension: &str) -> String {
        unique_batch_name(&mut self.used_names, base, extension)
    }

    fn begin_entry(&mut self, name: &str) -> Result<PendingEntry<'_>, String> {
        let offset = self
            .file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("could not start entry: {e}"))?;
        let (dos_time, dos_date) = dos_datetime_now();
        let header = local_header(name, 0, 0, dos_time, dos_date);
        self.file
            .write_all(&header)
            .map_err(|e| format!("could not start entry: {e}"))?;
        Ok(PendingEntry {
            archive: self,
            name: name.to_string(),
            offset,
            crc_state: crc32_init(),
            size: 0,
            dos_time,
            dos_date,
        })
    }

    fn write_bytes_entry(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        if data.len() > u32::MAX as usize {
            return Err("entry is too large for one ZIP".into());
        }
        let offset = self
            .file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("could not start entry: {e}"))?;
        let crc = crc32_final(crc32_update(crc32_init(), data));
        let size = data.len() as u32;
        let (dos_time, dos_date) = dos_datetime_now();
        let header = local_header(name, crc, size, dos_time, dos_date);
        self.file
            .write_all(&header)
            .and_then(|_| self.file.write_all(data))
            .map_err(|e| format!("could not write entry: {e}"))?;
        self.entries.push(ZipCentralEntry {
            name: name.to_string(),
            crc,
            size,
            offset: offset as u32,
            dos_time,
            dos_date,
        });
        self.entry_names.push(name.to_string());
        Ok(())
    }

    fn finish(mut self) -> Result<u64, String> {
        let cd_offset = self
            .file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("could not seek archive: {e}"))?;
        let mut central = Vec::new();
        for entry in &self.entries {
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&entry.dos_time.to_le_bytes());
            central.extend_from_slice(&entry.dos_date.to_le_bytes());
            central.extend_from_slice(&entry.crc.to_le_bytes());
            central.extend_from_slice(&entry.size.to_le_bytes());
            central.extend_from_slice(&entry.size.to_le_bytes());
            central.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&entry.offset.to_le_bytes());
            central.extend_from_slice(entry.name.as_bytes());
        }
        let cd_size = central.len() as u32;
        self.file
            .write_all(&central)
            .map_err(|e| format!("could not write central directory: {e}"))?;
        let count = self.entries.len() as u16;
        let mut eocd = Vec::with_capacity(22);
        eocd.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        eocd.extend_from_slice(&count.to_le_bytes());
        eocd.extend_from_slice(&count.to_le_bytes());
        eocd.extend_from_slice(&cd_size.to_le_bytes());
        eocd.extend_from_slice(&(cd_offset as u32).to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        self.file
            .write_all(&eocd)
            .and_then(|_| self.file.flush())
            .map_err(|e| format!("could not finish archive: {e}"))?;
        Ok(self.file.metadata().map(|m| m.len()).unwrap_or(0))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::io::Write as _;
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::JoinHandle;

    static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_zip_path(label: &str) -> PathBuf {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "cinebridge-batch-test-{}-{}-{}.zip",
            std::process::id(),
            label,
            n
        ))
    }

    struct MockResponse {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        chunked: bool,
    }

    impl MockResponse {
        fn ok(body: &str) -> Self {
            MockResponse {
                status: 200,
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
                chunked: false,
            }
        }

        fn with_header(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.to_string(), value.to_string()));
            self
        }

        fn chunked(mut self) -> Self {
            self.chunked = true;
            self
        }
    }

    fn serve_routes<F>(expected_requests: usize, handler: F) -> (String, JoinHandle<()>)
    where
        F: Fn(&str) -> MockResponse + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let addr = listener.local_addr().unwrap();
        let _ = listener.set_nonblocking(true);
        let handle = std::thread::spawn(move || {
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
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = request.lines().next().unwrap_or("");
                let path = first_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                let response = handler(&path);
                let reason = match response.status {
                    200 => "OK",
                    404 => "Not Found",
                    _ => "Error",
                };
                let mut head = format!("HTTP/1.1 {} {}\r\n", response.status, reason);
                let mut has_length = false;
                for (name, value) in &response.headers {
                    if name.eq_ignore_ascii_case("content-length") {
                        has_length = true;
                    }
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                if response.chunked {
                    head.push_str("Transfer-Encoding: chunked\r\n");
                } else if !has_length {
                    head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
                }
                head.push_str("Connection: close\r\n\r\n");
                let _ = stream.write_all(head.as_bytes());
                if response.chunked {
                    let chunk_size = 7usize.max(response.body.len() / 2).min(response.body.len());
                    for chunk in response.body.chunks(chunk_size.max(1)) {
                        let _ = stream.write_all(format!("{:X}\r\n", chunk.len()).as_bytes());
                        let _ = stream.write_all(chunk);
                        let _ = stream.write_all(b"\r\n");
                    }
                    let _ = stream.write_all(b"0\r\n\r\n");
                } else {
                    let _ = stream.write_all(&response.body);
                }
                let _ = stream.flush();
            }
        });
        (format!("http://{}", addr), handle)
    }

    fn read_zip(path: &PathBuf) -> BTreeMap<String, Vec<u8>> {
        let data = std::fs::read(path).expect("read zip");
        assert!(data.len() >= 22, "zip too small");
        assert_eq!(&data[data.len() - 22..data.len() - 18], &0x0605_4b50u32.to_le_bytes());
        let eocd = &data[data.len() - 22..];
        let count = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
        let mut out = BTreeMap::new();
        let mut pos = 0usize;
        while pos + 30 <= data.len() && u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) == 0x0403_4b50 {
            let flags = u16::from_le_bytes([data[pos + 6], data[pos + 7]]);
            let method = u16::from_le_bytes([data[pos + 8], data[pos + 9]]);
            let crc = u32::from_le_bytes(data[pos + 14..pos + 18].try_into().unwrap());
            let size = u32::from_le_bytes(data[pos + 18..pos + 22].try_into().unwrap()) as usize;
            let name_len = u16::from_le_bytes([data[pos + 26], data[pos + 27]]) as usize;
            let extra_len = u16::from_le_bytes([data[pos + 28], data[pos + 29]]) as usize;
            assert_eq!(method, 0, "expected stored entries");
            assert_eq!(flags & 0x0800, 0x0800, "expected UTF-8 flag");
            let name_start = pos + 30;
            let name = String::from_utf8(data[name_start..name_start + name_len].to_vec()).unwrap();
            let data_start = name_start + name_len + extra_len;
            let body = data[data_start..data_start + size].to_vec();
            let computed = crc32_final(crc32_update(crc32_init(), &body));
            assert_eq!(computed, crc, "crc mismatch for {name}");
            out.insert(name, body);
            pos = data_start + size;
        }
        assert_eq!(out.len(), count, "central directory count mismatch");
        out
    }

    fn run_request(request: Value, allow_local: bool) -> Result<BatchZipOutcome, String> {
        let parsed: BatchZipRequest = serde_json::from_value(request).expect("valid test request");
        handle_batch_request(parsed, allow_local)
    }

    #[test]
    fn magnet_and_failures_are_graceful() {
        let path = temp_zip_path("magnets");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "items": [
                {"id": "a", "title": "Movie One 2024 1080p", "magnet": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"},
                {"id": "b", "title": "Broken Magnet", "magnet": "not-a-magnet"},
                {"id": "c", "title": "No Links"}
            ]
        });
        let outcome = run_request(request, false).expect("zip outcome");
        assert_eq!(outcome.entry_count, 1);
        assert_eq!(outcome.failures.len(), 2);
        assert!(outcome.filename.starts_with("cinebridge-batch-"));
        assert!(outcome.filename.ends_with(".zip"));
        let entries = read_zip(&path);
        assert_eq!(
            entries["Movie One 2024 1080p.magnet"],
            b"magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567\n"
        );
        let errors = String::from_utf8(entries["_errors.txt"].clone()).unwrap();
        assert!(errors.contains("Broken Magnet"));
        assert!(errors.contains("No Links"));
        assert!(!entries.contains_key("_warnings.txt"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn direct_files_content_disposition_and_failure() {
        let (base, handle) = serve_routes(4, |path| match path {
            "/show/s01e01.mkv" => MockResponse::ok("episode one bytes"),
            "/show/s01e02.mkv" => MockResponse::ok("episode two bytes"),
            "/download/episode-three" => MockResponse::ok("episode three bytes")
                .with_header("Content-Disposition", "attachment; filename=\"Show.S01E03.mp4\""),
            _ => MockResponse {
                status: 404,
                headers: Vec::new(),
                body: b"not found".to_vec(),
                chunked: false,
            },
        });
        let path = temp_zip_path("direct");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "items": [
                {"id": "e1", "kind": "file", "title": "Show.S01E01.mkv", "filename": "Show.S01E01.mkv", "url": format!("{base}/show/s01e01.mkv")},
                {"id": "e2", "kind": "file", "title": "Show.S01E02.mkv", "filename": "Show.S01E02.mkv", "url": format!("{base}/show/s01e02.mkv")},
                {"id": "e3", "kind": "file", "title": "Show.S01E03", "url": format!("{base}/download/episode-three")},
                {"id": "e4", "kind": "file", "title": "Missing Episode", "url": format!("{base}/show/missing.mkv")}
            ]
        });
        let outcome = run_request(request, true).expect("direct zip");
        handle.join().unwrap();
        assert_eq!(outcome.entry_count, 3);
        let entries = read_zip(&path);
        assert_eq!(entries["Show.S01E01.mkv"], b"episode one bytes");
        assert_eq!(entries["Show.S01E02.mkv"], b"episode two bytes");
        assert_eq!(entries["Show.S01E03.mp4"], b"episode three bytes");
        let notes = String::from_utf8(entries["_errors.txt"].clone()).unwrap();
        assert!(notes.contains("Missing Episode"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn requested_filename_and_skipped_large_file() {
        let (base, handle) = serve_routes(3, |path| match path {
            "/show/s01e01.mkv" => MockResponse::ok("episode one bytes"),
            "/show/s01e02.mkv" => MockResponse {
                status: 200,
                headers: vec![("Content-Length".into(), "2000000000".into())],
                body: b"partial".to_vec(),
                chunked: false,
            },
            "/show/s01e03.mkv" => MockResponse::ok("episode three bytes").chunked(),
            _ => MockResponse {
                status: 404,
                headers: Vec::new(),
                body: b"missing".to_vec(),
                chunked: false,
            },
        });
        let path = temp_zip_path("oversized");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "filename": "Show.Name.S01.E01-E03.zip",
            "items": [
                {"id": "e1", "kind": "file", "title": "Show.Name.S01E01.mkv", "url": format!("{base}/show/s01e01.mkv")},
                {"id": "e2", "kind": "file", "title": "Show.Name.S01E02.mkv", "url": format!("{base}/show/s01e02.mkv")},
                {"id": "e3", "kind": "file", "title": "Show.Name.S01E03.mkv", "url": format!("{base}/show/s01e03.mkv")}
            ]
        });
        let outcome = run_request(request, true).expect("oversized zip");
        handle.join().unwrap();
        assert_eq!(outcome.filename, "Show.Name.S01.E01-E03.zip");
        assert_eq!(outcome.warnings.len(), 1);
        assert!(outcome.failures.is_empty());
        let entries = read_zip(&path);
        assert_eq!(entries["Show.Name.S01E01.mkv"], b"episode one bytes");
        assert_eq!(entries["Show.Name.S01E03.mkv"], b"episode three bytes");
        assert!(!entries.contains_key("Show.Name.S01E02.mkv"));
        let warnings = String::from_utf8(entries["_warnings.txt"].clone()).unwrap();
        assert!(warnings.contains("Show.Name.S01E02"));
        assert!(!entries.contains_key("_errors.txt"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fetches_torrent_and_falls_back_to_magnet() {
        let (base, handle) = serve_routes(2, |path| match path {
            "/good.torrent" => MockResponse::ok("d4:infod4:name4:Testee"),
            "/not.torrent" => MockResponse::ok("hello"),
            _ => MockResponse {
                status: 404,
                headers: Vec::new(),
                body: Vec::new(),
                chunked: false,
            },
        });
        let path = temp_zip_path("torrent");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "items": [
                {"id": "t1", "title": "Good Torrent", "torrentUrl": format!("{base}/good.torrent")},
                {"id": "t2", "title": "Fallback", "torrentUrl": format!("{base}/not.torrent"), "magnet": "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
                {"id": "t3", "title": "Broken Torrent", "torrentUrl": format!("{base}/not.torrent")}
            ]
        });
        let outcome = run_request(request, true).expect("torrent zip");
        handle.join().unwrap();
        assert_eq!(outcome.entry_count, 2);
        let entries = read_zip(&path);
        assert_eq!(entries["Good Torrent.torrent"], b"d4:infod4:name4:Testee");
        assert_eq!(
            entries["Fallback.magnet"],
            b"magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"
        );
        let errors = String::from_utf8(entries["_errors.txt"].clone()).unwrap();
        assert!(errors.contains("Broken Torrent"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_unsafe_requested_filename() {
        let path = temp_zip_path("unsafe-filename");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "filename": "../../etc/passwd.zip",
            "items": [{"id": "a", "magnet": "magnet:?xt=urn:btih:aaa"}]
        });
        let error = run_request(request, false).unwrap_err();
        assert!(error.contains("filename"), "unexpected error: {error}");
        assert!(!path.exists());
    }

    #[test]
    fn blocks_local_direct_host() {
        let path = temp_zip_path("local-host");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "items": [{"id": "a", "kind": "file", "title": "Local", "url": "http://127.0.0.1:9/show.mkv"}]
        });
        let error = run_request(request, false).unwrap_err();
        assert!(error.contains("not allowed"), "unexpected error: {error}");
        assert!(!path.exists());
    }

    #[test]
    fn rejects_path_traversal() {
        for (counter, item) in [
            json!({"filename": "../../etc/passwd", "magnet": "magnet:?xt=urn:btih:aaa"}),
            json!({"path": "/etc/passwd", "magnet": "magnet:?xt=urn:btih:aaa"}),
            json!({"filename": "sub/dir/file", "magnet": "magnet:?xt=urn:btih:aaa"}),
            json!({"filename": "C:\\temp\\file", "magnet": "magnet:?xt=urn:btih:aaa"}),
        ]
        .into_iter()
        .enumerate()
        {
            let path = temp_zip_path(&format!("traversal-{counter}"));
            let request = json!({
                "outPath": path.to_string_lossy(),
                "items": [item]
            });
            let error = run_request(request, false).unwrap_err();
            assert!(error.contains("item 1"), "unexpected error: {error}");
            assert!(!path.exists());
        }
    }

    #[test]
    fn sanitizes_derived_names_and_dedupes() {
        let path = temp_zip_path("sanitize");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "items": [
                {"id": "x", "title": "../../evil/name*?", "magnet": "magnet:?xt=urn:btih:aaa"},
                {"id": "y", "title": "../../evil/name*?", "magnet": "magnet:?xt=urn:btih:bbb"},
                {"id": "z", "title": "Same Name", "magnet": "magnet:?xt=urn:btih:ccc"},
                {"id": "w", "title": "Same Name", "magnet": "magnet:?xt=urn:btih:ddd"}
            ]
        });
        let outcome = run_request(request, false).expect("sanitized zip");
        assert_eq!(outcome.entry_count, 4);
        let entries = read_zip(&path);
        for name in entries.keys() {
            assert!(!name.contains('/') && !name.contains('\\'), "unsafe name: {name}");
            assert!(!name.starts_with(".."), "traversal name: {name}");
        }
        assert!(entries.keys().any(|name| name.ends_with("evil_name__.magnet")));
        assert!(entries.keys().any(|name| name.ends_with("evil_name__ (2).magnet")));
        assert!(entries.contains_key("Same Name.magnet"));
        assert!(entries.contains_key("Same Name (2).magnet"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn enforces_batch_limit() {
        let path = temp_zip_path("limit");
        let request = json!({
            "outPath": path.to_string_lossy(),
            "maxItems": 2,
            "items": [
                {"id": "a", "magnet": "magnet:?xt=urn:btih:aaa"},
                {"id": "b", "magnet": "magnet:?xt=urn:btih:bbb"},
                {"id": "c", "magnet": "magnet:?xt=urn:btih:ccc"}
            ]
        });
        let error = run_request(request, false).unwrap_err();
        assert!(error.contains("too many items: maximum is 2"), "unexpected error: {error}");
        let empty = run_request(json!({"outPath": path.to_string_lossy(), "items": []}), false).unwrap_err();
        assert_eq!(empty, "items is required");
    }

    #[test]
    fn naming_helpers_match_web_rules() {
        assert_eq!(safe_batch_extension("Show.S01E03.MKV"), Some(".mkv".into()));
        assert_eq!(safe_batch_extension("/a/b/file.mp4"), Some(".mp4".into()));
        assert_eq!(safe_batch_extension("noext"), None);
        assert_eq!(safe_batch_extension("file.bad-ext"), None);
        assert_eq!(strip_batch_extension("Name.TORRENT"), "Name");
        assert_eq!(strip_batch_extension("Name.magnet"), "Name");
        assert_eq!(safe_batch_archive_name("Show.Name.S01.E01-E03.zip"), "Show.Name.S01.E01-E03.zip");
        assert_eq!(safe_batch_archive_name("../../etc/passwd.zip"), "etc.passwd.zip");
        assert_eq!(
            sanitize_batch_name("", "abc-1", 3),
            "abc-1"
        );
        assert_eq!(sanitize_batch_name("", "", 3), "item-3");
        let mut used = HashSet::new();
        assert_eq!(unique_batch_name(&mut used, "Clip.mkv", ".mkv"), "Clip.mkv");
        assert_eq!(unique_batch_name(&mut used, "Clip.mkv", ".mkv"), "Clip (2).mkv");
        assert!(validate_batch_name("ok name.zip").is_ok());
        assert!(validate_batch_name("bad:name").is_err());
        assert!(validate_batch_name("bad\u{0007}name").is_err());
        assert!(validate_batch_name(&"a".repeat(201)).is_err());
    }

    #[test]
    fn outcome_serializes_camel_case_keys() {
        let outcome = BatchZipOutcome {
            path: "/tmp/a.zip".into(),
            filename: "a.zip".into(),
            size_bytes: 10,
            entry_count: 1,
            entries: vec!["a.magnet".into()],
            failures: vec![],
            warnings: vec![],
            item_count: 1,
        };
        let value = serde_json::to_value(&outcome).unwrap();
        assert_eq!(value["path"], "/tmp/a.zip");
        assert_eq!(value["filename"], "a.zip");
        assert_eq!(value["sizeBytes"], 10);
        assert_eq!(value["entryCount"], 1);
        assert_eq!(value["itemCount"], 1);
        assert_eq!(value["entries"][0], "a.magnet");
        assert!(value["failures"].is_array());
        assert!(value["warnings"].is_array());
    }
}
