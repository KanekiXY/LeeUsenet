use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use ureq::{Agent, AgentBuilder};
use url::form_urlencoded::Serializer;

pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after_ms: Option<u64>,
}

impl HttpResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Result<serde_json::Value, String> {
        serde_json::from_slice(&self.body)
            .map_err(|_| "Provider returned an invalid response.".into())
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Config,
    Auth,
    RateLimited,
    Timeout,
    Cancelled,
    Network,
    Upstream,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct HttpError {
    pub kind: ErrorKind,
    pub status: u16,
    pub retryable: bool,
    pub message: String,
    pub retry_after_ms: Option<u64>,
}

impl HttpError {
    pub fn into_message(self) -> String {
        self.message
    }
}

fn shared_agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        AgentBuilder::new()
            .max_idle_connections(32)
            .max_idle_connections_per_host(8)
            .timeout_connect(Duration::from_secs(6))
            .build()
    })
}

fn execute(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<(&[u8], &str)>,
    timeout: Duration,
) -> Result<HttpResponse, HttpError> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(HttpError {
            kind: ErrorKind::Config,
            status: 0,
            retryable: false,
            message: "The server URL must use http or https.".into(),
            retry_after_ms: None,
        });
    }
    let mut request = shared_agent().request(method, url).timeout(timeout);
    for (name, value) in headers {
        request = request.set(name, value);
    }
    if let Some((bytes, content_type)) = body {
        request = request.set("Content-Type", content_type);
        let result = request.send_bytes(bytes);
        return finish(result);
    }
    finish(request.call())
}

fn finish(result: Result<ureq::Response, ureq::Error>) -> Result<HttpResponse, HttpError> {
    let response = match result {
        Ok(resp) => resp,
        Err(ureq::Error::Status(_, resp)) => resp,
        Err(ureq::Error::Transport(t)) => {
            let message = t.to_string();
            let lower = message.to_lowercase();
            if lower.contains("timed out") || lower.contains("timeout") {
                return Err(HttpError {
                    kind: ErrorKind::Timeout,
                    status: 0,
                    retryable: true,
                    message: "The connection timed out. Check your network and source URL.".into(),
                    retry_after_ms: None,
                });
            }
            if lower.contains("dns") {
                return Err(HttpError {
                    kind: ErrorKind::Network,
                    status: 0,
                    retryable: true,
                    message: "Could not reach the server. Check the URL and your connection.".into(),
                    retry_after_ms: None,
                });
            }
            return Err(HttpError {
                kind: ErrorKind::Network,
                status: 0,
                retryable: true,
                message: "Could not connect to the server. Check your network and settings.".into(),
                retry_after_ms: None,
            });
        }
    };
    let status = response.status();
    let retry_after_ms = response
        .header("retry-after")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|secs| secs.min(5) * 1000);
    let mut body = Vec::new();
    response
        .into_reader()
        .take(4 * 1024 * 1024)
        .read_to_end(&mut body)
        .map_err(|_| HttpError {
            kind: ErrorKind::Network,
            status,
            retryable: true,
            message: "Could not read the server response.".to_string(),
            retry_after_ms: None,
        })?;
    Ok(HttpResponse {
        status,
        body,
        retry_after_ms,
    })
}

pub fn classify_status(
    provider: &str,
    status: u16,
    snippet: &str,
    retry_after_ms: Option<u64>,
) -> HttpError {
    match status {
        401 | 403 => HttpError {
            kind: ErrorKind::Auth,
            status,
            retryable: false,
            message: format!("{provider} denied access (HTTP {status})."),
            retry_after_ms: None,
        },
        429 => HttpError {
            kind: ErrorKind::RateLimited,
            status,
            retryable: true,
            message: format!("{provider} rate limit reached (HTTP 429)."),
            retry_after_ms,
        },
        408 | 500..=599 => HttpError {
            kind: ErrorKind::Upstream,
            status,
            retryable: true,
            message: if snippet.is_empty() {
                format!("{provider} temporarily unavailable (HTTP {status}).")
            } else {
                format!("{provider} status {status}: {snippet}")
            },
            retry_after_ms,
        },
        _ => HttpError {
            kind: ErrorKind::Upstream,
            status,
            retryable: false,
            message: if snippet.is_empty() {
                format!("{provider} returned HTTP {status}.")
            } else {
                format!("{provider} status {status}: {snippet}")
            },
            retry_after_ms: None,
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub fn request_with_retry(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<(&[u8], &str)>,
    provider: &str,
    timeout: Duration,
    max_retries: usize,
    cancel: Option<&AtomicBool>,
) -> Result<HttpResponse, HttpError> {
    let deadline = Instant::now() + timeout;
    let mut attempt = 0usize;
    loop {
        if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err(HttpError {
                kind: ErrorKind::Cancelled,
                status: 0,
                retryable: false,
                message: "Search cancelled.".into(),
                retry_after_ms: None,
            });
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Err(HttpError {
                kind: ErrorKind::Timeout,
                status: 0,
                retryable: false,
                message: format!("{provider} timed out."),
                retry_after_ms: None,
            });
        };
        let attempt_timeout = remaining.min(Duration::from_secs(10));
        let res = execute(method, url, headers, body, attempt_timeout);
        let err = match res {
            Ok(resp) if resp.is_success() => return Ok(resp),
            Ok(resp) => {
                let text = resp.text();
                let snippet: String = text.chars().take(180).collect();
                let cleaned = clean_error(&snippet);
                classify_status(provider, resp.status, &cleaned, resp.retry_after_ms)
            }
            Err(e) => e,
        };

        if !err.retryable || attempt >= max_retries {
            return Err(err);
        }
        attempt += 1;
        let base_backoff_ms = 250u64.saturating_mul(1u64 << (attempt - 1)).min(2_000);
        let wait_ms = err.retry_after_ms.unwrap_or(base_backoff_ms).min(2_500);
        let wait = Duration::from_millis(wait_ms);
        let Some(remaining_after) = deadline.checked_duration_since(Instant::now()) else {
            return Err(err);
        };
        if remaining_after <= wait + Duration::from_millis(250) {
            return Err(err);
        }
        if !sleep_cancellable(wait, cancel) {
            return Err(HttpError {
                kind: ErrorKind::Cancelled,
                status: 0,
                retryable: false,
                message: "Search cancelled.".into(),
                retry_after_ms: None,
            });
        }
    }
}

fn sleep_cancellable(duration: Duration, cancel: Option<&AtomicBool>) -> bool {
    let start = Instant::now();
    while start.elapsed() < duration {
        if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
            return false;
        }
        let slice = Duration::from_millis(40).min(duration.saturating_sub(start.elapsed()));
        if !slice.is_zero() {
            std::thread::sleep(slice);
        }
    }
    true
}

pub fn get(url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
    execute("GET", url, headers, None, Duration::from_secs(25)).map_err(HttpError::into_message)
}

pub fn get_timeout(
    url: &str,
    headers: &[(&str, &str)],
    timeout: Duration,
) -> Result<HttpResponse, String> {
    execute("GET", url, headers, None, timeout).map_err(HttpError::into_message)
}

pub fn post_form(
    url: &str,
    headers: &[(&str, &str)],
    form: &[(&str, &str)],
) -> Result<HttpResponse, String> {
    let encoded = form_encode(form);
    execute(
        "POST",
        url,
        headers,
        Some((encoded.as_bytes(), "application/x-www-form-urlencoded")),
        Duration::from_secs(25),
    )
    .map_err(HttpError::into_message)
}

pub fn post_json(
    url: &str,
    headers: &[(&str, &str)],
    body: &serde_json::Value,
) -> Result<HttpResponse, String> {
    let encoded = serde_json::to_vec(body).map_err(|_| "Could not encode request.".to_string())?;
    execute(
        "POST",
        url,
        headers,
        Some((&encoded, "application/json")),
        Duration::from_secs(25),
    )
    .map_err(HttpError::into_message)
}

pub fn delete(url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
    execute("DELETE", url, headers, None, Duration::from_secs(25)).map_err(HttpError::into_message)
}

pub fn form_encode(form: &[(&str, &str)]) -> String {
    let mut serializer = Serializer::new(String::new());
    for (key, value) in form {
        serializer.append_pair(key, value);
    }
    serializer.finish()
}

pub fn clean_error(message: &str) -> String {
    let mut text = message.replace(['\n', '\r', '\t'], " ");
    text = text.trim().to_string();
    for marker in ["apikey=", "api_key=", "token=", "password=", "passkey="] {
        if let Some(pos) = text.to_lowercase().find(marker) {
            let start = pos;
            let end = text[start..]
                .find([' ', '&', '"'])
                .map(|v| start + v)
                .unwrap_or(text.len());
            text.replace_range(start..end, "[redacted]");
        }
    }
    if text.len() > 260 {
        let mut end = 257;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("...");
    }
    if text.is_empty() {
        "The provider request failed.".into()
    } else {
        text
    }
}

pub fn provider_message(response: &HttpResponse, provider: &str, fallback: &str) -> String {
    if let Ok(value) = response.json() {
        for key in ["detail", "error", "message"] {
            if let Some(text) = value.get(key).and_then(|v| v.as_str()) {
                if !text.trim().is_empty() {
                    return clean_error(text);
                }
            }
        }
        if let Some(text) = value
            .get("error")
            .and_then(|v| v.get("message"))
            .and_then(|v| v.as_str())
        {
            if !text.trim().is_empty() {
                return clean_error(text);
            }
        }
    }
    let fallback = fallback.replace("{provider}", provider);
    match response.status {
        401 | 403 => format!("{provider} rejected the API key or denied access."),
        404 => format!("{provider} could not find that transfer."),
        429 => format!("{provider} rate limit reached. Try again shortly."),
        500..=599 => format!("{provider} is temporarily unavailable."),
        _ => clean_error(&fallback),
    }
}
