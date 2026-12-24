use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use regex::Regex;
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::sync::OnceLock;

use crate::model::SearchResult;

fn regex(pattern: &'static str) -> &'static Regex {
    match pattern {
        "hash" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"(?i)btih:([a-f0-9]{40}|[a-z2-7]{32})").unwrap())
        }
        "nonword" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"[^a-z0-9]+").unwrap())
        }
        "space" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"\s+").unwrap())
        }
        "tv" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| {
                Regex::new(
                    r"(?i)\b(s\d{1,2}[\s._-]*e\d{1,3}|s\d{1,2}\b|season\s?\d{1,2}|e\d{2}\b|complete series|episode\s?\d)\b",
                )
                .unwrap()
            })
        }
        "movie" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| {
                Regex::new(r"(?i)\b(19\d{2}|20\d{2}|2160p|1080p|720p)\b.*\b(bluray|brrip|webrip|web-dl|hdrip|remux)\b")
                    .unwrap()
            })
        }
        "year" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"\b(19\d{2}|20\d{2})\b").unwrap())
        }
        "year_scan" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"\b(?:18|19|20)\d{2}\b").unwrap())
        }
        "imdb" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"(?i)\btt\d{5,10}\b").unwrap())
        }
        "seasonep" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"(?i)\bS(\d{1,2})[\s._-]*E(\d{1,3})\b").unwrap())
        }
        "alt_seasonep" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"(?i)\b(\d{1,2})x(\d{2,3})\b").unwrap())
        }
        "word_seasonep" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| {
                Regex::new(r"(?i)\bseason\s+(\d{1,2})\s*(?:episode|ep)\s*(\d{1,3})\b").unwrap()
            })
        }
        "season_only" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"(?i)\b(?:S(\d{1,2})|season\s+(\d{1,2}))\b").unwrap())
        }
        "seeders" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"👤\s*([0-9][0-9,]*)").unwrap())
        }
        "size" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| {
                Regex::new(r"(?i)💾\s*([0-9]+(?:\.[0-9]+)?)\s*(TiB|GiB|MiB|KiB|TB|GB|MB|KB)").unwrap()
            })
        }
        "quality" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| {
                Regex::new(r"(?i)\b(4320p|2160p|1440p|1080p|720p|576p|480p|360p|8k|4k)\b").unwrap()
            })
        }
        "format" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| {
                Regex::new(r"(?i)\b(REMUX|BluRay|Blu-Ray|BDRip|BRRip|WEB-?DL|WEB-?Rip|WEB|HDTV|HDRip|DVDRip|DVD|CAM|HDCAM|TS|TC|SCR|XviD|DivX)\b")
                    .unwrap()
            })
        }
        "tmdb" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"(?i)\btmdb(?:\s*[:/=-]\s*|\s+)(\d{2,10})\b").unwrap())
        }
        "control" => {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new(r"[\x00-\x1f\x7f]+").unwrap())
        }
        _ => panic!("unknown regex"),
    }
}

pub fn extract_info_hash(magnet: &str) -> String {
    let magnet = magnet.trim();
    if magnet.is_empty() {
        return String::new();
    }
    if let Some(caps) = regex("hash").captures(magnet) {
        return normalize_hash(&caps[1]);
    }
    if let Ok(parsed) = url::Url::parse(magnet) {
        for (key, value) in parsed.query_pairs() {
            if key.eq_ignore_ascii_case("xt") {
                let lowered = value.to_lowercase();
                if let Some(rest) = lowered.strip_prefix("urn:btih:") {
                    return normalize_hash(rest);
                }
            }
        }
    }
    String::new()
}

pub fn normalize_hash(raw: &str) -> String {
    let raw = raw.trim().to_lowercase();
    if raw.len() == 40 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return raw;
    }
    if raw.len() == 32 {
        if let Some(bytes) = base32_decode(&raw) {
            if bytes.len() == 20 {
                return hex_bytes(&bytes);
            }
        }
    }
    String::new()
}

fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => (byte - b'A') as u32,
            b'a'..=b'z' => (byte - b'a') as u32,
            b'2'..=b'7' => (byte - b'2') as u32 + 26,
            b'=' => continue,
            _ => return None,
        };
        buffer = (buffer << 5) | value;
        bits += 5;
        while bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn clean_magnet(raw: &str) -> String {
    let raw = raw.trim();
    if !raw.to_lowercase().starts_with("magnet:?") {
        return String::new();
    }
    if let Ok(parsed) = url::Url::parse(raw) {
        if parsed.query_pairs().any(|(k, _)| k == "xt") {
            return raw.to_string();
        }
    }
    String::new()
}

const DEFAULT_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
];

pub fn build_magnet(info_hash: &str, name: &str, extra_trackers: &[String]) -> String {
    let hash = normalize_hash(info_hash);
    if hash.is_empty() {
        return String::new();
    }
    let mut out = format!("magnet:?xt=urn:btih:{}", hash);
    let clean_name = name.trim();
    if !clean_name.is_empty() {
        out.push_str("&dn=");
        out.push_str(&url_encode(clean_name));
    }
    let mut seen = HashSet::new();
    for tr in extra_trackers
        .iter()
        .map(|s| s.trim())
        .chain(DEFAULT_TRACKERS.iter().copied())
    {
        if tr.is_empty() || !seen.insert(tr.to_string()) {
            continue;
        }
        out.push_str("&tr=");
        out.push_str(&url_encode(tr));
    }
    out
}

pub fn build_id(parts: &[&str]) -> String {
    let mut hasher = Sha1::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            hasher.update(b"|");
        }
        hasher.update(part.trim().as_bytes());
    }
    let digest = hasher.finalize();
    hex_bytes(&digest)[..16].to_string()
}

pub fn clean_title(value: &str) -> String {
    let replaced = regex("control").replace_all(value.trim(), " ");
    let collapsed = regex("space").replace_all(&replaced, " ");
    let mut trimmed = collapsed.trim().to_string();
    if trimmed.len() > 512 {
        let mut end = 512;
        while !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        trimmed.truncate(end);
    }
    trimmed.trim().to_string()
}

pub fn normalize_title(value: &str) -> String {
    let lower = value.to_lowercase();
    let replaced = regex("nonword").replace_all(&lower, " ");
    regex("space")
        .replace_all(&replaced, " ")
        .trim()
        .to_string()
}

pub fn normalize_category(value: &str) -> &'static str {
    match value.trim().to_lowercase().as_str() {
        "movie" | "movies" | "film" | "films" => "movie",
        "tv" | "series" | "show" | "shows" | "television" => "tv",
        "anime" => "anime",
        _ => "all",
    }
}

pub fn detect_category(title: &str, hint: &str) -> &'static str {
    let hint = hint.to_lowercase();
    if hint.contains("movie") || hint.contains("film") {
        return "movie";
    }
    if hint.contains("anime") {
        return "anime";
    }
    if hint.contains("tv")
        || hint.contains("television")
        || hint.contains("series")
        || hint.contains("episode")
    {
        return "tv";
    }
    let title_lower = title.to_lowercase();
    if title_lower.contains("subsplease")
        || title_lower.contains("erai-raws")
        || title_lower.contains("horriblesubs")
        || title_lower.contains("crunchyroll")
        || title_lower.contains(" nyaa ")
        || title_lower.contains("[nyaa]")
    {
        return "anime";
    }
    if regex("tv").is_match(title) {
        return "tv";
    }
    if regex("movie").is_match(title) {
        return "movie";
    }
    if regex("year").is_match(title) {
        return "movie";
    }
    "all"
}

pub fn extract_seeders(text: &str) -> Option<i64> {
    regex("seeders")
        .captures(text)
        .and_then(|caps| caps[1].replace(',', "").parse::<i64>().ok())
}

pub fn extract_size_bytes(text: &str) -> i64 {
    let Some(caps) = regex("size").captures(text) else {
        return 0;
    };
    let value = caps[1].parse::<f64>().unwrap_or(0.0);
    let multiplier = match caps[2].to_uppercase().as_str() {
        "KB" | "KIB" => 1024_f64,
        "MB" | "MIB" => 1024_f64 * 1024.0,
        "GB" | "GIB" => 1024_f64 * 1024.0 * 1024.0,
        "TB" | "TIB" => 1024_f64 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (value * multiplier) as i64
}

pub fn imdb_id(text: &str) -> Option<String> {
    regex("imdb").find(text).map(|m| m.as_str().to_lowercase())
}

/// Replaces the first IMDb ID in `text` with a resolved title. Title-based
/// providers search names, not IDs, so an ID query would otherwise return
/// nothing (or unrelated rows).
pub fn replace_imdb_id(text: &str, name: &str) -> String {
    let Some(found) = regex("imdb").find(text) else {
        return text.to_string();
    };
    let mut out = String::with_capacity(text.len() + name.len());
    out.push_str(&text[..found.start()]);
    out.push_str(name.trim());
    out.push_str(&text[found.end()..]);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn season_episode(text: &str) -> (i32, i32) {
    if let Some(caps) = regex("seasonep").captures(text) {
        let season = caps[1].parse::<i32>().unwrap_or(0);
        let episode = caps[2].parse::<i32>().unwrap_or(0);
        if season > 0 && episode > 0 {
            return (season, episode);
        }
    }
    if let Some(caps) = regex("alt_seasonep").captures(text) {
        let season = caps[1].parse::<i32>().unwrap_or(0);
        let episode = caps[2].parse::<i32>().unwrap_or(0);
        if season > 0 && episode > 0 {
            return (season, episode);
        }
    }
    if let Some(caps) = regex("word_seasonep").captures(text) {
        let season = caps[1].parse::<i32>().unwrap_or(0);
        let episode = caps[2].parse::<i32>().unwrap_or(0);
        if season > 0 && episode > 0 {
            return (season, episode);
        }
    }
    (0, 0)
}

pub fn parse_season_only(text: &str) -> i32 {
    let (s, e) = season_episode(text);
    if s > 0 && e > 0 {
        return s;
    }
    if let Some(caps) = regex("season_only").captures(text) {
        let raw = caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str());
        if let Some(raw) = raw {
            return raw.parse::<i32>().unwrap_or(0);
        }
    }
    0
}

pub fn parse_year(text: &str) -> i32 {
    regex("year")
        .captures(text)
        .and_then(|caps| caps[1].parse::<i32>().ok())
        .unwrap_or(0)
}

pub fn parse_release_year(text: &str) -> i32 {
    let mut last = 0;
    for m in regex("year_scan").find_iter(text) {
        if let Ok(year) = m.as_str().parse::<i32>() {
            if (1888..=2100).contains(&year) {
                last = year;
            }
        }
    }
    last
}

pub fn parse_quality(text: &str) -> String {
    let Some(caps) = regex("quality").captures(text) else {
        return String::new();
    };
    match caps[1].to_lowercase().as_str() {
        "4k" => "2160p".into(),
        "8k" => "4320p".into(),
        other => other.to_string(),
    }
}

pub fn parse_format(text: &str) -> String {
    let Some(caps) = regex("format").captures(text) else {
        return String::new();
    };
    match caps[1].to_lowercase().as_str() {
        "webdl" | "web-dl" => "WEB-DL".into(),
        "webrip" | "web-rip" => "WEBRip".into(),
        "bluray" | "blu-ray" => "BluRay".into(),
        other => other.to_uppercase(),
    }
}

pub fn extract_tmdb_id(text: &str) -> String {
    regex("tmdb")
        .captures(text)
        .map(|caps| caps[1].to_string())
        .unwrap_or_default()
}

pub fn clean_metadata_query(raw: &str) -> String {
    let original = raw.trim();
    if original.is_empty() {
        return String::new();
    }
    let mut q = original.to_string();
    q = regex("seasonep").replace_all(&q, " ").into_owned();
    q = regex("alt_seasonep").replace_all(&q, " ").into_owned();
    q = regex("word_seasonep").replace_all(&q, " ").into_owned();
    q = regex("season_only").replace_all(&q, " ").into_owned();
    q = regex("imdb").replace_all(&q, " ").into_owned();
    q = regex("tmdb").replace_all(&q, " ").into_owned();
    q = regex("quality").replace_all(&q, " ").into_owned();
    q = regex("format").replace_all(&q, " ").into_owned();
    q = q.replace(['_', '.'], " ");
    let q = regex("space").replace_all(&q, " ").trim().to_string();
    if q.is_empty() {
        original.to_string()
    } else {
        q
    }
}

pub fn strip_year_from_query(raw: &str) -> String {
    let q = regex("year").replace_all(raw, " ");
    regex("space").replace_all(&q, " ").trim().to_string()
}

pub fn is_stop_word(token: &str) -> bool {
    matches!(
        token,
        "the" | "a" | "an" | "of" | "and" | "or" | "to" | "in" | "on" | "for" | "with" | "at" | "by"
    )
}

pub fn title_matches_query(title: &str, query: &str) -> bool {
    let qt = normalize_title(&clean_metadata_query(query));
    let tt = normalize_title(title);
    if qt.is_empty() || tt.is_empty() {
        return false;
    }
    if tt.contains(&qt) || qt.contains(&tt) {
        return true;
    }
    let mut significant = 0usize;
    let mut matched = 0usize;
    for token in qt.split_whitespace() {
        if token.len() < 2 || is_stop_word(token) || token.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        significant += 1;
        if tt.split_whitespace().any(|word| word == token || word.contains(token)) {
            matched += 1;
        }
    }
    if significant == 0 {
        return true;
    }
    matched > 0 && matched * 2 >= significant
}

/// Fills normalized metadata fields from the release name when providers did
/// not supply them. Values are only derived from the title, never invented.
pub fn enrich_result(result: &mut SearchResult) {
    if result.year == 0 {
        result.year = parse_release_year(&result.title);
    }
    if result.season == 0 && result.episode == 0 {
        let (season, episode) = season_episode(&result.title);
        if season > 0 && episode > 0 {
            result.season = season;
            result.episode = episode;
        } else {
            let season_only = parse_season_only(&result.title);
            if season_only > 0 {
                result.season = season_only;
            }
        }
    }
    if result.quality.is_empty() {
        result.quality = parse_quality(&result.title);
    }
    if result.format.is_empty() {
        result.format = parse_format(&result.title);
    }
    if result.imdb_id.is_empty() {
        result.imdb_id = imdb_id(&result.title).unwrap_or_default();
    }
    if result.tmdb_id.is_empty() {
        result.tmdb_id = extract_tmdb_id(&result.title);
    }
}

pub fn parse_date(value: &str) -> Option<DateTime<Utc>> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let normalized = value.replace(" GMT", " +0000").replace(" UTC", " +0000");
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Some(date.with_timezone(&Utc));
    }
    if let Ok(date) = DateTime::parse_from_rfc2822(value) {
        return Some(date.with_timezone(&Utc));
    }
    let layouts = [
        "%Y-%m-%dT%H:%M:%S%.fZ",
        "%Y-%m-%dT%H:%M:%SZ",
        "%Y-%m-%d %H:%M:%S",
        "%a, %d %b %Y %H:%M:%S %z",
        "%d %b %Y %H:%M:%S %z",
    ];
    for layout in layouts {
        if let Ok(date) = DateTime::parse_from_str(&normalized, layout) {
            return Some(date.with_timezone(&Utc));
        }
        if let Ok(naive) = NaiveDateTime::parse_from_str(&normalized, layout) {
            return Some(naive.and_utc());
        }
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S") {
        return Some(naive.and_utc());
    }
    None
}

pub fn format_date(date: DateTime<Utc>) -> String {
    date.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn html_unescape(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

#[allow(dead_code)]
pub fn sanitize_body_snippet(value: &str) -> String {
    let mut text = value.replace(['\n', '\r'], " ");
    text = text.trim().to_string();
    if text.len() > 200 {
        let mut end = 200;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("...");
    }
    text
}

pub fn clamp_limit(limit: i64) -> usize {
    if limit <= 0 {
        50
    } else {
        limit.min(100) as usize
    }
}

pub fn url_encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_from_hex_magnet() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Test";
        assert_eq!(
            extract_info_hash(magnet),
            "0123456789abcdef0123456789abcdef01234567"
        );
    }

    #[test]
    fn category_detection() {
        assert_eq!(detect_category("Dune 2021 2160p BluRay", ""), "movie");
        assert_eq!(detect_category("Some Show S02E03 1080p", ""), "tv");
        assert_eq!(detect_category("[SubsPlease] Anime 01", ""), "anime");
    }

    #[test]
    fn parses_release_metadata() {
        assert_eq!(parse_year("Dune 2021 2160p"), 2021);
        assert_eq!(parse_release_year("Blade Runner 2049 2017 2160p"), 2017);
        assert_eq!(parse_quality("Movie 4K HDR"), "2160p");
        assert_eq!(parse_format("Movie.2020.1080p.WEB-DL.mkv"), "WEB-DL");
        assert_eq!(season_episode("Show 1x02 720p"), (1, 2));
        assert_eq!(season_episode("Show S02.E04 1080p"), (2, 4));
        assert_eq!(season_episode("Show Season 3 Episode 5"), (3, 5));
        assert_eq!(parse_season_only("Breaking Bad S02 1080p"), 2);
        assert_eq!(parse_season_only("Breaking Bad Season 2"), 2);
        assert_eq!(extract_tmdb_id("Movie tmdb:603"), "603");
    }

    #[test]
    fn cleans_metadata_queries() {
        assert_eq!(clean_metadata_query("Dune 2021 2160p BluRay"), "Dune 2021");
        assert_eq!(clean_metadata_query("Breaking.Bad.S02E03.1080p"), "Breaking Bad");
        assert_eq!(clean_metadata_query("Breaking Bad Season 2"), "Breaking Bad");
        assert_eq!(strip_year_from_query("Dune 2021"), "Dune");
    }

    #[test]
    fn matches_titles_conservatively() {
        assert!(title_matches_query("Dune (2021) [1080p] [WEBRip]", "Dune 2021"));
        assert!(!title_matches_query("Completely Unrelated Film 2021", "Dune 2021"));
    }

    #[test]
    fn enrich_fills_missing_metadata() {
        let mut result = SearchResult {
            title: "The.Last.of.Us.S01E02.1080p.WEB-DL.mkv".into(),
            ..SearchResult::default()
        };
        enrich_result(&mut result);
        assert_eq!(result.season, 1);
        assert_eq!(result.episode, 2);
        assert_eq!(result.quality, "1080p");
        assert_eq!(result.format, "WEB-DL");
    }

    #[test]
    fn torrentio_size_and_seeders_parse() {
        assert_eq!(extract_size_bytes("💾 4.2 GB"), 4_509_715_660);
        assert_eq!(extract_size_bytes("💾 512 MiB"), 536_870_912);
        assert_eq!(extract_seeders("👤 1,234 💾 2 GB"), Some(1234));
    }

    #[test]
    fn builds_magnet_with_trackers() {
        let magnet = build_magnet(
            "0123456789abcdef0123456789abcdef01234567",
            "Dune (2021)",
            &["udp://custom.example:80/announce".to_string()],
        );
        assert!(magnet.starts_with("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"));
        assert!(magnet.contains("custom.example"));
        assert!(magnet.contains("tracker.opentrackr.org"));
    }
}
