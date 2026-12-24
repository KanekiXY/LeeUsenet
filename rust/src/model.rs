use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub source: String,
    pub source_id: String,
    pub category: String,
    pub size_bytes: i64,
    pub seeders: Option<i64>,
    pub leechers: Option<i64>,
    pub magnet: String,
    pub torrent_url: String,
    pub info_url: String,
    pub info_hash: String,
    pub published_at: String,
    pub year: i32,
    pub season: i32,
    pub episode: i32,
    pub quality: String,
    pub format: String,
    pub imdb_id: String,
    pub tmdb_id: String,
    #[serde(skip)]
    pub score: f64,
}

impl Default for SearchResult {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            source: String::new(),
            source_id: String::new(),
            category: "all".into(),
            size_bytes: 0,
            seeders: None,
            leechers: None,
            magnet: String::new(),
            torrent_url: String::new(),
            info_url: String::new(),
            info_hash: String::new(),
            published_at: String::new(),
            year: 0,
            season: 0,
            episode: 0,
            quality: String::new(),
            format: String::new(),
            imdb_id: String::new(),
            tmdb_id: String::new(),
            score: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub name: String,
    pub configured: bool,
    pub ok: bool,
    pub error: String,
    pub elapsed_ms: i64,
    pub count: usize,
    pub pending: bool,
    pub circuit_open: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub search_id: String,
    pub query: String,
    pub category: String,
    pub results: Vec<SearchResult>,
    pub sources: Vec<SourceStatus>,
    pub partial: bool,
    pub cached: bool,
    pub in_progress: bool,
    pub cancelled: bool,
    pub completed_sources: usize,
    pub total_sources: usize,
    pub took_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub api_key: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedEndpoint {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub api_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub timeout_ms: u64,
    #[serde(default)]
    pub bypass_cache: bool,
    #[serde(default)]
    pub torrentio_url: String,
    #[serde(default)]
    pub cinemeta_url: String,
    #[serde(default)]
    pub eztv_url: String,
    #[serde(default)]
    pub internet_archive_url: String,
    #[serde(default)]
    pub torrents_csv_url: String,
    #[serde(default)]
    pub knaben_url: String,
    #[serde(default)]
    pub apibay_url: String,
    #[serde(default)]
    pub prowlarr: Option<EndpointConfig>,
    #[serde(default)]
    pub jackett: Option<EndpointConfig>,
    #[serde(default)]
    pub torznab: Vec<NamedEndpoint>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub provider: String,
    pub username: String,
    pub email: String,
    pub status: String,
    pub premium: bool,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SubmitResult {
    pub provider: String,
    pub transfer_id: String,
    pub name: String,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferFile {
    pub id: String,
    pub name: String,
    pub size_bytes: i64,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferLink {
    pub url: String,
    pub name: String,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferInfo {
    pub provider: String,
    pub transfer_id: String,
    pub name: String,
    pub status: String,
    pub progress: f64,
    pub size_bytes: i64,
    pub info_hash: String,
    pub files: Vec<TransferFile>,
    pub links: Vec<TransferLink>,
    pub message: String,
    pub raw_status: String,
}
