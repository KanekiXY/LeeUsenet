use crate::http::{
    clean_error, delete as http_delete, get, get_timeout, post_form, post_json, provider_message,
    HttpResponse,
};
use crate::model::{Account, SubmitResult, TransferFile, TransferInfo, TransferLink};
use crate::torrent::extract_magnet;
use crate::util::{clean_magnet, format_date, url_encode};
use chrono::{TimeZone, Utc};
use serde_json::{json, Value};
use std::time::Duration;
use url::Url;

const TORBOX: &str = "torbox";
const REALDEBRID: &str = "realdebrid";
const PREMIUMIZE: &str = "premiumize";
const ALLDEBRID: &str = "alldebrid";

fn normalize_provider(value: &str) -> Result<&'static str, String> {
    match value.trim().to_lowercase().replace('-', "").as_str() {
        "torbox" => Ok(TORBOX),
        "realdebrid" => Ok(REALDEBRID),
        "premiumize" => Ok(PREMIUMIZE),
        "alldebrid" => Ok(ALLDEBRID),
        _ => Err("Unknown debrid provider.".into()),
    }
}

fn string_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn int_field(value: &Value, key: &str) -> i64 {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.parse().unwrap_or(0),
        _ => 0,
    }
}

fn float_field(value: &Value, key: &str) -> f64 {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn bool_field(value: &Value, key: &str) -> bool {
    value.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn require_key(request: &Value) -> Result<String, String> {
    let key = string_field(request, "apiKey");
    if key.is_empty() {
        return Err("Enter an API key first.".into());
    }
    if key.len() > 4096 {
        return Err("That API key is too long.".into());
    }
    Ok(key)
}

fn require_transfer_id(request: &Value) -> Result<String, String> {
    let id = string_field(request, "transferId");
    if id.is_empty() {
        return Err("A transfer ID is required.".into());
    }
    Ok(id)
}

fn url_with_query(base: &str, params: &[(&str, &str)]) -> Result<String, String> {
    let mut url = Url::parse(base).map_err(|_| "Invalid provider URL.".to_string())?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in params {
            query.append_pair(key, value);
        }
    }
    Ok(url.to_string())
}

pub fn validate(request: &Value) -> Result<Account, String> {
    let provider = normalize_provider(&string_field(request, "provider"))?;
    let key = require_key(request)?;
    match provider {
        TORBOX => torbox_validate(&key),
        REALDEBRID => realdebrid_validate(&key),
        PREMIUMIZE => premiumize_validate(&key),
        ALLDEBRID => alldebrid_validate(&key),
        _ => Err("Unknown debrid provider.".into()),
    }
}

pub fn submit(request: &Value) -> Result<SubmitResult, String> {
    let provider = normalize_provider(&string_field(request, "provider"))?;
    let key = require_key(request)?;
    let mut magnet = clean_magnet(&string_field(request, "magnet"));
    let torrent_url = string_field(request, "torrentUrl");
    let name = string_field(request, "name");
    if name.len() > 300 {
        return Err("The title is too long.".into());
    }
    if magnet.is_empty() && !torrent_url.is_empty() {
        let (resolved, _) = resolve_torrent_url(&torrent_url)?;
        magnet = resolved;
    }
    if magnet.is_empty() {
        return Err("A magnet link or .torrent URL is required.".into());
    }
    let mut result = match provider {
        TORBOX => torbox_submit(&key, &magnet, &name),
        REALDEBRID => realdebrid_submit(&key, &magnet, &name),
        PREMIUMIZE => premiumize_submit(&key, &magnet, &name),
        ALLDEBRID => alldebrid_submit(&key, &magnet, &name),
        _ => Err("Unknown debrid provider.".into()),
    }?;

    if provider == REALDEBRID && !result.transfer_id.is_empty() {
        let _ = realdebrid_select_all(&key, &result.transfer_id);
        if let Ok(info) = realdebrid_status(&key, &result.transfer_id) {
            result.status = info.status;
            if result.name.is_empty() {
                result.name = info.name;
            }
        }
    }
    Ok(result)
}

pub fn status(request: &Value) -> Result<TransferInfo, String> {
    let provider = normalize_provider(&string_field(request, "provider"))?;
    let key = require_key(request)?;
    let id = require_transfer_id(request)?;
    match provider {
        TORBOX => torbox_status(&key, &id),
        REALDEBRID => realdebrid_status(&key, &id),
        PREMIUMIZE => premiumize_status(&key, &id),
        ALLDEBRID => alldebrid_status(&key, &id),
        _ => Err("Unknown debrid provider.".into()),
    }
}

pub fn links(request: &Value) -> Result<Vec<TransferLink>, String> {
    let provider = normalize_provider(&string_field(request, "provider"))?;
    let key = require_key(request)?;
    let id = require_transfer_id(request)?;
    match provider {
        TORBOX => torbox_links(&key, &id),
        REALDEBRID => realdebrid_links(&key, &id),
        PREMIUMIZE => premiumize_links(&key, &id),
        ALLDEBRID => alldebrid_links(&key, &id),
        _ => Err("Unknown debrid provider.".into()),
    }
}

pub fn delete(request: &Value) -> Result<(), String> {
    let provider = normalize_provider(&string_field(request, "provider"))?;
    let key = require_key(request)?;
    let id = require_transfer_id(request)?;
    match provider {
        TORBOX => torbox_delete(&key, &id),
        REALDEBRID => realdebrid_delete(&key, &id),
        PREMIUMIZE => premiumize_delete(&key, &id),
        ALLDEBRID => alldebrid_delete(&key, &id),
        _ => Err("Unknown debrid provider.".into()),
    }
}

pub fn resolve(request: &Value) -> Result<(String, String), String> {
    let url = string_field(request, "torrentUrl");
    if url.is_empty() {
        return Err("A .torrent URL is required.".into());
    }
    resolve_torrent_url(&url)
}

fn resolve_torrent_url(url: &str) -> Result<(String, String), String> {
    let parsed = Url::parse(url).map_err(|_| "Invalid .torrent URL.".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("The .torrent URL must use http or https.".into());
    }
    let response = get_timeout(
        url,
        &[("User-Agent", "CineBridge-Android/1.0")],
        Duration::from_secs(25),
    )?;
    if !response.is_success() {
        return Err(format!(
            "Could not fetch the .torrent file (status {}).",
            response.status
        ));
    }
    if response.body.is_empty() {
        return Err("The .torrent file was empty.".into());
    }
    if response.body[0] != b'd' {
        return Err("That URL did not return a .torrent file.".into());
    }
    extract_magnet(&response.body)
}

// ---------------- TorBox ----------------

const TORBOX_BASE: &str = "https://api.torbox.app/v1/api";

fn torbox_validate(key: &str) -> Result<Account, String> {
    let auth = format!("Bearer {}", key.trim());
    let url = format!("{}/user/me?settings=false", TORBOX_BASE);
    let response = get(
        &url,
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if response.status != 200 || !bool_field(&data, "success") {
        return Err(provider_message(
            &response,
            "TorBox",
            "TorBox rejected this API key.",
        ));
    }
    let payload = data.get("data").cloned().unwrap_or(Value::Null);
    let plan = int_field(&payload, "plan");
    Ok(Account {
        provider: TORBOX.into(),
        username: string_field(&payload, "customer"),
        email: string_field(&payload, "email"),
        status: string_field(&payload, "plan_name"),
        premium: bool_field(&payload, "is_subscribed") || plan > 0,
        expires_at: string_field(&payload, "premium_expires_at"),
    })
}

fn torbox_submit(key: &str, magnet: &str, name: &str) -> Result<SubmitResult, String> {
    let auth = format!("Bearer {}", key.trim());
    let mut form: Vec<(&str, &str)> = vec![("magnet", magnet), ("seed", "1")];
    if !name.is_empty() {
        form.push(("name", name));
    }
    let url = format!("{}/torrents/createtorrent", TORBOX_BASE);
    let response = post_form(
        &url,
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &form,
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || !bool_field(&data, "success") {
        return Err(provider_message(
            &response,
            "TorBox",
            "TorBox could not add this torrent.",
        ));
    }
    let payload = data.get("data").cloned().unwrap_or(Value::Null);
    let id = string_field(&payload, "torrent_id");
    if id.is_empty() {
        return Err("TorBox did not return a transfer ID.".into());
    }
    Ok(SubmitResult {
        provider: TORBOX.into(),
        transfer_id: id,
        name: {
            let value = string_field(&payload, "name");
            if value.is_empty() {
                name.to_string()
            } else {
                value
            }
        },
        status: "queued".into(),
        message: "Magnet submitted to TorBox".into(),
    })
}

fn torbox_torrent(data: &Value, transfer_id: &str) -> Result<Value, String> {
    let raw = data.get("data").cloned().unwrap_or(Value::Null);
    if let Some(array) = raw.as_array() {
        if let Some(first) = array.first() {
            return Ok(first.clone());
        }
    }
    if raw.is_object() {
        return Ok(raw);
    }
    Err(format!("TorBox transfer {transfer_id} was not found."))
}

fn torbox_status(key: &str, transfer_id: &str) -> Result<TransferInfo, String> {
    let auth = format!("Bearer {}", key.trim());
    let url = format!(
        "{}/torrents/mylist?id={}",
        TORBOX_BASE,
        url_encode(transfer_id)
    );
    let response = get(
        &url,
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if response.status != 200 || !bool_field(&data, "success") {
        return Err(provider_message(
            &response,
            "TorBox",
            "TorBox could not load this transfer.",
        ));
    }
    let item = torbox_torrent(&data, transfer_id)?;
    let progress_raw = float_field(&item, "progress");
    let progress = (progress_raw * 100.0).clamp(0.0, 100.0);
    let state = string_field(&item, "download_state");
    let status = torbox_map_status(&item, &state, progress_raw);
    let files = item
        .get("files")
        .and_then(|v| v.as_array())
        .map(|array| {
            array
                .iter()
                .map(|file| {
                    let name = {
                        let short = string_field(file, "short_name");
                        if short.is_empty() {
                            string_field(file, "name")
                        } else {
                            short
                        }
                    };
                    TransferFile {
                        id: string_field(file, "id"),
                        name,
                        size_bytes: int_field(file, "size"),
                        selected: true,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(TransferInfo {
        provider: TORBOX.into(),
        transfer_id: transfer_id.to_string(),
        name: string_field(&item, "name"),
        status: status.into(),
        progress,
        size_bytes: int_field(&item, "size"),
        info_hash: string_field(&item, "hash").to_lowercase(),
        files,
        links: Vec::new(),
        message: if state.is_empty() {
            if bool_field(&item, "download_present") {
                "Ready".into()
            } else {
                "Processing".into()
            }
        } else {
            state.clone()
        },
        raw_status: state,
    })
}

fn torbox_map_status(item: &Value, state: &str, progress: f64) -> &'static str {
    match state.trim().to_lowercase().as_str() {
        "completed" | "cached" | "uploading (no peers)" | "seeding" => {
            if bool_field(item, "download_present")
                || state.eq_ignore_ascii_case("completed")
                || progress >= 1.0
            {
                "ready"
            } else {
                "processing"
            }
        }
        "downloading" | "uploading" | "stalled (no seeds)" | "metadl" | "checkingresumedata"
        | "checking" | "paused" => "processing",
        "queued" | "processing" => "queued",
        "error" | "failed" | "missingfiles" | "reported missing" | "dead" => "failed",
        _ => {
            if bool_field(item, "download_present") && progress >= 1.0 {
                "ready"
            } else if bool_field(item, "active") {
                "processing"
            } else if progress >= 1.0 {
                "ready"
            } else {
                "unknown"
            }
        }
    }
}

fn torbox_links(key: &str, transfer_id: &str) -> Result<Vec<TransferLink>, String> {
    let info = torbox_status(key, transfer_id)?;
    if info.status != "ready" {
        return Err(format!(
            "The transfer is not ready yet ({}).",
            status_label(&info.status)
        ));
    }
    let auth = format!("Bearer {}", key.trim());
    let url = format!(
        "{}/torrents/mylist?id={}",
        TORBOX_BASE,
        url_encode(transfer_id)
    );
    let response = get(
        &url,
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || !bool_field(&data, "success") {
        return Err(provider_message(
            &response,
            "TorBox",
            "TorBox could not list the torrent files.",
        ));
    }
    let item = torbox_torrent(&data, transfer_id)?;
    let files = item
        .get("files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if files.is_empty() {
        let link = torbox_download_link(key, transfer_id, "", true)?;
        return Ok(vec![TransferLink {
            url: link,
            name: info.name,
            size_bytes: info.size_bytes,
        }]);
    }
    let mut links = Vec::new();
    for file in files {
        let file_id = string_field(&file, "id");
        let link = torbox_download_link(key, transfer_id, &file_id, false)?;
        let name = {
            let short = string_field(&file, "short_name");
            if short.is_empty() {
                string_field(&file, "name")
            } else {
                short
            }
        };
        links.push(TransferLink {
            url: link,
            name,
            size_bytes: int_field(&file, "size"),
        });
    }
    Ok(links)
}

fn torbox_download_link(
    key: &str,
    transfer_id: &str,
    file_id: &str,
    zip: bool,
) -> Result<String, String> {
    let mut params: Vec<(&str, &str)> = vec![
        ("token", key.trim()),
        ("torrent_id", transfer_id),
        ("redirect", "false"),
    ];
    if !file_id.is_empty() {
        params.push(("file_id", file_id));
    }
    if zip {
        params.push(("zip_link", "true"));
    }
    let url = url_with_query(&format!("{}/torrents/requestdl", TORBOX_BASE), &params)?;
    let response = get(&url, &[("User-Agent", "CineBridge-Android/1.0")])?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || !bool_field(&data, "success") {
        return Err(provider_message(
            &response,
            "TorBox",
            "TorBox could not create a download link.",
        ));
    }
    let payload = data.get("data").cloned().unwrap_or(Value::Null);
    if let Some(link) = payload.as_str() {
        if !link.trim().is_empty() {
            return Ok(link.trim().to_string());
        }
    }
    if let Some(object) = payload.as_object() {
        for key in ["link", "download", "url"] {
            if let Some(link) = object.get(key).and_then(|v| v.as_str()) {
                if !link.trim().is_empty() {
                    return Ok(link.trim().to_string());
                }
            }
        }
    }
    Err("TorBox did not return a download link.".into())
}

fn torbox_delete(key: &str, transfer_id: &str) -> Result<(), String> {
    let id: i64 = transfer_id
        .parse()
        .map_err(|_| "Invalid TorBox transfer ID.".to_string())?;
    let auth = format!("Bearer {}", key.trim());
    let payload = json!({ "operation": "delete", "torrent_id": id });
    let response = post_json(
        &format!("{}/torrents/controltorrent", TORBOX_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &payload,
    )?;
    if response.is_success() {
        let data = response.json().unwrap_or(Value::Null);
        if bool_field(&data, "success") {
            return Ok(());
        }
    }
    if response.status == 404 {
        return Ok(());
    }
    Err(provider_message(
        &response,
        "TorBox",
        "TorBox could not delete this transfer.",
    ))
}

// ---------------- Real-Debrid ----------------

const RD_BASE: &str = "https://api.real-debrid.com/rest/1.0";

fn realdebrid_validate(key: &str) -> Result<Account, String> {
    let auth = format!("Bearer {}", key.trim());
    let response = get(
        &format!("{}/user", RD_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    if !response.is_success() {
        return Err(provider_message(
            &response,
            "Real-Debrid",
            "Real-Debrid rejected this API token.",
        ));
    }
    let data = response.json()?;
    let account_type = string_field(&data, "type");
    Ok(Account {
        provider: REALDEBRID.into(),
        username: string_field(&data, "username"),
        email: string_field(&data, "email"),
        status: account_type.clone(),
        premium: int_field(&data, "premium") > 0 || account_type.eq_ignore_ascii_case("premium"),
        expires_at: string_field(&data, "expiration"),
    })
}

fn realdebrid_submit(key: &str, magnet: &str, name: &str) -> Result<SubmitResult, String> {
    let auth = format!("Bearer {}", key.trim());
    let response = post_form(
        &format!("{}/torrents/addMagnet", RD_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &[("magnet", magnet)],
    )?;
    if response.status != 201 && response.status != 200 {
        return Err(provider_message(
            &response,
            "Real-Debrid",
            "Real-Debrid could not add this magnet.",
        ));
    }
    let data = response.json().unwrap_or(Value::Null);
    let mut id = string_field(&data, "id");
    if id.is_empty() {
        id = last_path_segment(&string_field(&data, "uri"));
    }
    if id.is_empty() {
        return Err("Real-Debrid did not return a transfer ID.".into());
    }
    Ok(SubmitResult {
        provider: REALDEBRID.into(),
        transfer_id: id,
        name: name.to_string(),
        status: "queued".into(),
        message: "Magnet submitted to Real-Debrid".into(),
    })
}

fn realdebrid_select_all(key: &str, transfer_id: &str) -> Result<(), String> {
    let auth = format!("Bearer {}", key.trim());
    let response = post_form(
        &format!(
            "{}/torrents/selectFiles/{}",
            RD_BASE,
            url_encode(transfer_id)
        ),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &[("files", "all")],
    )?;
    match response.status {
        200 | 202 | 204 => Ok(()),
        _ => Err(provider_message(
            &response,
            "Real-Debrid",
            "Real-Debrid could not select files.",
        )),
    }
}

fn realdebrid_status(key: &str, transfer_id: &str) -> Result<TransferInfo, String> {
    let auth = format!("Bearer {}", key.trim());
    let url = format!("{}/torrents/info/{}", RD_BASE, url_encode(transfer_id));
    let mut response = get(
        &url,
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    if !response.is_success() {
        return Err(provider_message(
            &response,
            "Real-Debrid",
            "Real-Debrid could not load this transfer.",
        ));
    }
    let mut data = response.json()?;
    if string_field(&data, "status").eq_ignore_ascii_case("waiting_files_selection") {
        let _ = realdebrid_select_all(key, transfer_id);
        response = get(
            &url,
            &[
                ("Authorization", &auth),
                ("User-Agent", "CineBridge-Android/1.0"),
            ],
        )?;
        if response.is_success() {
            data = response.json().unwrap_or(data);
        }
    }
    let raw_status = string_field(&data, "status");
    let status = realdebrid_map_status(&raw_status);
    let files = data
        .get("files")
        .and_then(|v| v.as_array())
        .map(|array| {
            array
                .iter()
                .map(|file| TransferFile {
                    id: string_field(file, "id"),
                    name: string_field(file, "path"),
                    size_bytes: int_field(file, "bytes"),
                    selected: int_field(file, "selected") == 1,
                })
                .collect()
        })
        .unwrap_or_default();
    let links = data
        .get("links")
        .and_then(|v| v.as_array())
        .map(|array| {
            array
                .iter()
                .filter_map(|link| link.as_str())
                .map(|link| TransferLink {
                    url: link.to_string(),
                    name: string_field(&data, "filename"),
                    size_bytes: 0,
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(TransferInfo {
        provider: REALDEBRID.into(),
        transfer_id: {
            let id = string_field(&data, "id");
            if id.is_empty() {
                transfer_id.to_string()
            } else {
                id
            }
        },
        name: string_field(&data, "filename"),
        status: status.into(),
        progress: float_field(&data, "progress").clamp(0.0, 100.0),
        size_bytes: int_field(&data, "bytes"),
        info_hash: string_field(&data, "hash").to_lowercase(),
        files,
        links,
        message: realdebrid_status_message(&raw_status),
        raw_status,
    })
}

fn realdebrid_links(key: &str, transfer_id: &str) -> Result<Vec<TransferLink>, String> {
    let info = realdebrid_status(key, transfer_id)?;
    if info.status != "ready" {
        return Err(format!(
            "The transfer is not ready yet ({}).",
            status_label(&info.status)
        ));
    }
    if info.links.is_empty() {
        return Err("Real-Debrid has no links for this transfer yet.".into());
    }
    let auth = format!("Bearer {}", key.trim());
    let mut output = Vec::new();
    for link in info.links {
        let response = post_form(
            &format!("{}/unrestrict/link", RD_BASE),
            &[
                ("Authorization", &auth),
                ("User-Agent", "CineBridge-Android/1.0"),
            ],
            &[("link", &link.url)],
        )?;
        if !response.is_success() {
            return Err(provider_message(
                &response,
                "Real-Debrid",
                "Real-Debrid could not unlock a download link.",
            ));
        }
        let data = response.json()?;
        let download = string_field(&data, "download");
        if download.is_empty() {
            return Err("Real-Debrid did not return a downloadable link.".into());
        }
        output.push(TransferLink {
            url: download,
            name: string_field(&data, "filename"),
            size_bytes: int_field(&data, "filesize"),
        });
    }
    if output.is_empty() {
        return Err("No downloadable links could be resolved.".into());
    }
    Ok(output)
}

fn realdebrid_delete(key: &str, transfer_id: &str) -> Result<(), String> {
    let auth = format!("Bearer {}", key.trim());
    let response = http_delete(
        &format!("{}/torrents/delete/{}", RD_BASE, url_encode(transfer_id)),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    if matches!(response.status, 200 | 204 | 404) {
        return Ok(());
    }
    Err(provider_message(
        &response,
        "Real-Debrid",
        "Real-Debrid could not delete this transfer.",
    ))
}

fn realdebrid_map_status(status: &str) -> &'static str {
    match status.trim().to_lowercase().as_str() {
        "magnet_conversion" | "queued" | "waiting_files_selection" => "queued",
        "downloading" | "compressing" | "uploading" => "processing",
        "downloaded" => "ready",
        "magnet_error" | "error" | "virus" | "dead" => "failed",
        _ => "unknown",
    }
}

fn realdebrid_status_message(status: &str) -> String {
    match status.trim().to_lowercase().as_str() {
        "magnet_conversion" => "Converting magnet",
        "waiting_files_selection" => "Waiting for file selection",
        "queued" => "Queued on Real-Debrid",
        "downloading" => "Downloading to Real-Debrid",
        "downloaded" => "Ready",
        "error" => "Provider reported an error",
        "virus" => "Flagged as a virus by the provider",
        "compressing" => "Compressing",
        "uploading" => "Uploading",
        "dead" => "Torrent is dead or unavailable",
        "magnet_error" => "Magnet error",
        _ => status,
    }
    .to_string()
}

// ---------------- Premiumize ----------------

const PM_BASE: &str = "https://www.premiumize.me/api";

fn premiumize_validate(key: &str) -> Result<Account, String> {
    let url = url_with_query(
        &format!("{}/account/info", PM_BASE),
        &[("apikey", key.trim())],
    )?;
    let response = get(&url, &[("User-Agent", "CineBridge-Android/1.0")])?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(provider_message(
            &response,
            "Premiumize",
            "Premiumize rejected this API key.",
        ));
    }
    let premium_until = int_field(&data, "premium_until");
    let premium = premium_until > Utc::now().timestamp();
    let expires_at = if premium_until > 0 {
        Utc.timestamp_opt(premium_until, 0)
            .single()
            .map(format_date)
            .unwrap_or_default()
    } else {
        String::new()
    };
    Ok(Account {
        provider: PREMIUMIZE.into(),
        username: string_field(&data, "customer_id"),
        email: String::new(),
        status: if premium {
            "premium".into()
        } else {
            "free".into()
        },
        premium,
        expires_at,
    })
}

fn premiumize_submit(key: &str, magnet: &str, name: &str) -> Result<SubmitResult, String> {
    let mut form: Vec<(&str, &str)> = vec![("apikey", key.trim()), ("src", magnet)];
    if !name.is_empty() {
        form.push(("name", name));
    }
    let response = post_form(
        &format!("{}/transfer/create", PM_BASE),
        &[("User-Agent", "CineBridge-Android/1.0")],
        &form,
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(provider_message(
            &response,
            "Premiumize",
            "Premiumize could not add this magnet.",
        ));
    }
    let id = string_field(&data, "id");
    if id.is_empty() {
        return Err("Premiumize did not return a transfer ID.".into());
    }
    Ok(SubmitResult {
        provider: PREMIUMIZE.into(),
        transfer_id: id,
        name: {
            let value = string_field(&data, "name");
            if value.is_empty() {
                name.to_string()
            } else {
                value
            }
        },
        status: "queued".into(),
        message: "Magnet submitted to Premiumize".into(),
    })
}

fn premiumize_status(key: &str, transfer_id: &str) -> Result<TransferInfo, String> {
    let url = url_with_query(
        &format!("{}/transfer/list", PM_BASE),
        &[("apikey", key.trim())],
    )?;
    let response = get(&url, &[("User-Agent", "CineBridge-Android/1.0")])?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(provider_message(
            &response,
            "Premiumize",
            "Premiumize could not load your transfers.",
        ));
    }
    let transfers = data
        .get("transfers")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let Some(transfer) = transfers
        .iter()
        .find(|item| string_field(item, "id") == transfer_id)
    else {
        return Err("That Premiumize transfer was not found.".into());
    };
    let raw_status = string_field(transfer, "status");
    let status = premiumize_map_status(&raw_status);
    let mut info = TransferInfo {
        provider: PREMIUMIZE.into(),
        transfer_id: transfer_id.to_string(),
        name: string_field(transfer, "name"),
        status: status.into(),
        progress: (float_field(transfer, "progress") * 100.0).clamp(0.0, 100.0),
        message: {
            let message = string_field(transfer, "message");
            if message.is_empty() {
                raw_status.clone()
            } else {
                message
            }
        },
        raw_status,
        ..TransferInfo::default()
    };
    if info.status == "ready" {
        let file_id = string_field(transfer, "file_id");
        let folder_id = string_field(transfer, "folder_id");
        if let Ok(links) = premiumize_resolve_links(key, &file_id, &folder_id) {
            info.links = links;
        }
    }
    Ok(info)
}

fn premiumize_map_status(status: &str) -> &'static str {
    match status.trim().to_lowercase().as_str() {
        "waiting" | "queued" => "queued",
        "running" => "processing",
        "seeding" | "finished" => "ready",
        "error" | "banned" | "timeout" => "failed",
        "deleted" => "cancelled",
        _ => "unknown",
    }
}

fn premiumize_resolve_links(
    key: &str,
    file_id: &str,
    folder_id: &str,
) -> Result<Vec<TransferLink>, String> {
    if !file_id.is_empty() {
        let url = url_with_query(
            &format!("{}/item/details", PM_BASE),
            &[("apikey", key.trim()), ("id", file_id)],
        )?;
        let response = get(&url, &[("User-Agent", "CineBridge-Android/1.0")])?;
        let data = response.json().unwrap_or(Value::Null);
        if response.is_success() && string_field(&data, "status") == "success" {
            let link = string_field(&data, "link");
            if !link.is_empty() {
                return Ok(vec![TransferLink {
                    url: link,
                    name: string_field(&data, "name"),
                    size_bytes: int_field(&data, "size"),
                }]);
            }
        }
    }
    if !folder_id.is_empty() {
        let url = url_with_query(
            &format!("{}/folder/list", PM_BASE),
            &[("apikey", key.trim()), ("id", folder_id)],
        )?;
        let response = get(&url, &[("User-Agent", "CineBridge-Android/1.0")])?;
        let data = response.json().unwrap_or(Value::Null);
        if response.is_success() && string_field(&data, "status") == "success" {
            let mut links = Vec::new();
            if let Some(content) = data.get("content").and_then(|v| v.as_array()) {
                for item in content {
                    if string_field(item, "type") == "file" {
                        let link = string_field(item, "link");
                        if !link.is_empty() {
                            links.push(TransferLink {
                                url: link,
                                name: string_field(item, "name"),
                                size_bytes: int_field(item, "size"),
                            });
                        }
                    }
                }
            }
            return Ok(links);
        }
    }
    Ok(Vec::new())
}

fn premiumize_links(key: &str, transfer_id: &str) -> Result<Vec<TransferLink>, String> {
    let info = premiumize_status(key, transfer_id)?;
    if info.status != "ready" {
        return Err(format!(
            "The transfer is not ready yet ({}).",
            status_label(&info.status)
        ));
    }
    if info.links.is_empty() {
        return Err("No downloadable links are available from Premiumize yet.".into());
    }
    Ok(info.links)
}

fn premiumize_delete(key: &str, transfer_id: &str) -> Result<(), String> {
    let response = post_form(
        &format!("{}/transfer/delete", PM_BASE),
        &[("User-Agent", "CineBridge-Android/1.0")],
        &[("apikey", key.trim()), ("id", transfer_id)],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if response.is_success() && string_field(&data, "status") == "success" {
        return Ok(());
    }
    if string_field(&data, "message")
        .to_lowercase()
        .contains("not found")
    {
        return Ok(());
    }
    Err(provider_message(
        &response,
        "Premiumize",
        "Premiumize could not delete this transfer.",
    ))
}

// ---------------- AllDebrid ----------------

const AD_BASE: &str = "https://api.alldebrid.com/v4";

fn alldebrid_validate(key: &str) -> Result<Account, String> {
    let auth = format!("Bearer {}", key.trim());
    let response = get(
        &format!("{}/user", AD_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(alldebrid_error(
            &response,
            &data,
            "AllDebrid rejected this API key.",
        ));
    }
    let user = data
        .get("data")
        .and_then(|d| d.get("user"))
        .cloned()
        .unwrap_or(Value::Null);
    let premium = bool_field(&user, "isPremium");
    let premium_until = int_field(&user, "premiumUntil");
    let mut status = if premium { "premium" } else { "free" }.to_string();
    if !premium && bool_field(&user, "isTrial") {
        status = "trial".into();
    }
    Ok(Account {
        provider: ALLDEBRID.into(),
        username: string_field(&user, "username"),
        email: string_field(&user, "email"),
        status,
        premium,
        expires_at: if premium_until > 0 {
            Utc.timestamp_opt(premium_until, 0)
                .single()
                .map(format_date)
                .unwrap_or_default()
        } else {
            String::new()
        },
    })
}

fn alldebrid_submit(key: &str, magnet: &str, name: &str) -> Result<SubmitResult, String> {
    let auth = format!("Bearer {}", key.trim());
    let response = post_form(
        &format!("{}/magnet/upload", AD_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &[("magnets[]", magnet)],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(alldebrid_error(
            &response,
            &data,
            "AllDebrid could not add this magnet.",
        ));
    }
    let magnets = data
        .get("data")
        .and_then(|d| d.get("magnets"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let Some(magnet_result) = magnets.first() else {
        return Err("AllDebrid returned no magnet result.".into());
    };
    if magnet_result
        .get("error")
        .map(|e| !e.is_null())
        .unwrap_or(false)
    {
        return Err(string_field(
            magnet_result.get("error").unwrap_or(&Value::Null),
            "message",
        ));
    }
    let id = string_field(magnet_result, "id");
    if id.is_empty() {
        return Err("AllDebrid did not return a transfer ID.".into());
    }
    let mut name_value = string_field(magnet_result, "name");
    if name_value.is_empty() {
        name_value = name.to_string();
    }
    Ok(SubmitResult {
        provider: ALLDEBRID.into(),
        transfer_id: id,
        name: name_value,
        status: if bool_field(magnet_result, "ready") {
            "ready".into()
        } else {
            "queued".into()
        },
        message: "Magnet submitted to AllDebrid".into(),
    })
}

fn alldebrid_status(key: &str, transfer_id: &str) -> Result<TransferInfo, String> {
    let id: i64 = transfer_id
        .parse()
        .map_err(|_| "Invalid AllDebrid transfer ID.".to_string())?;
    let auth = format!("Bearer {}", key.trim());
    let id_text = id.to_string();
    let response = post_form(
        &format!("{}/magnet/status", AD_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &[("id", &id_text)],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(alldebrid_error(
            &response,
            &data,
            "AllDebrid could not load this transfer.",
        ));
    }
    let raw_magnets = data
        .get("data")
        .and_then(|d| d.get("magnets"))
        .cloned()
        .unwrap_or(Value::Null);
    let magnet = if raw_magnets.is_object() {
        raw_magnets
    } else {
        raw_magnets
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| int_field(item, "id") == id)
                    .or_else(|| items.first())
                    .cloned()
            })
            .unwrap_or(Value::Null)
    };
    if magnet.is_null() {
        return Err("That AllDebrid transfer was not found.".into());
    }
    let size = int_field(&magnet, "size");
    let downloaded = int_field(&magnet, "downloaded");
    let code = int_field(&magnet, "statusCode");
    let mut progress = if downloaded > 0 && size > 0 {
        downloaded as f64 / size as f64 * 100.0
    } else {
        0.0
    };
    if code == 4 {
        progress = 100.0;
    }
    let raw_status = string_field(&magnet, "status");
    let status = alldebrid_map_status(code);
    let files = flatten_alldebrid_links(&magnet)
        .into_iter()
        .map(|link| TransferFile {
            id: String::new(),
            name: link.name,
            size_bytes: link.size_bytes,
            selected: true,
        })
        .collect();
    Ok(TransferInfo {
        provider: ALLDEBRID.into(),
        transfer_id: if magnet.get("id").is_some() {
            string_field(&magnet, "id")
        } else {
            transfer_id.to_string()
        },
        name: string_field(&magnet, "filename"),
        status: status.into(),
        progress,
        size_bytes: size,
        info_hash: string_field(&magnet, "hash").to_lowercase(),
        files,
        links: flatten_alldebrid_links(&magnet),
        message: raw_status.clone(),
        raw_status,
    })
}

fn alldebrid_map_status(code: i64) -> &'static str {
    match code {
        0 => "queued",
        1..=3 => "processing",
        4 => "ready",
        5..=11 => "failed",
        _ => {
            if code > 4 {
                "failed"
            } else {
                "unknown"
            }
        }
    }
}

fn flatten_alldebrid_links(magnet: &Value) -> Vec<TransferLink> {
    fn walk(items: &[Value], output: &mut Vec<TransferLink>) {
        for item in items {
            if let Some(files) = item.get("files").and_then(|v| v.as_array()) {
                if !files.is_empty() {
                    walk(files, output);
                    continue;
                }
            }
            let link = string_field(item, "link");
            if !link.is_empty() {
                output.push(TransferLink {
                    url: link,
                    name: string_field(item, "filename"),
                    size_bytes: int_field(item, "size"),
                });
            }
        }
    }
    let mut links = Vec::new();
    if let Some(items) = magnet.get("links").and_then(|v| v.as_array()) {
        walk(items, &mut links);
    }
    links
}

fn alldebrid_links(key: &str, transfer_id: &str) -> Result<Vec<TransferLink>, String> {
    let info = alldebrid_status(key, transfer_id)?;
    if info.status != "ready" {
        return Err(format!(
            "The transfer is not ready yet ({}).",
            status_label(&info.status)
        ));
    }
    if info.links.is_empty() {
        return Err("AllDebrid has no links for this transfer yet.".into());
    }
    let auth = format!("Bearer {}", key.trim());
    let mut output = Vec::new();
    for link in info.links {
        let unlocked = alldebrid_unlock(&auth, &link.url, 0)?;
        let mut unlocked = unlocked;
        if unlocked.name.is_empty() {
            unlocked.name = link.name;
        }
        output.push(unlocked);
    }
    if output.is_empty() {
        return Err("No downloadable links could be resolved.".into());
    }
    Ok(output)
}

fn alldebrid_unlock(auth: &str, link: &str, depth: usize) -> Result<TransferLink, String> {
    if depth > 2 {
        return Err("AllDebrid could not unlock this link.".into());
    }
    let response = post_form(
        &format!("{}/link/unlock", AD_BASE),
        &[
            ("Authorization", auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &[("link", link)],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if !response.is_success() || string_field(&data, "status") != "success" {
        return Err(alldebrid_error(
            &response,
            &data,
            "AllDebrid could not unlock a download link.",
        ));
    }
    let payload = data.get("data").cloned().unwrap_or(Value::Null);
    let delayed = int_field(&payload, "delayed");
    if delayed != 0 {
        return alldebrid_poll_delayed(auth, delayed);
    }
    let download = string_field(&payload, "link");
    if download.is_empty() {
        return Err("AllDebrid did not return a download link.".into());
    }
    Ok(TransferLink {
        url: download,
        name: string_field(&payload, "filename"),
        size_bytes: int_field(&payload, "filesize"),
    })
}

fn alldebrid_poll_delayed(auth: &str, delayed_id: i64) -> Result<TransferLink, String> {
    let id = delayed_id.to_string();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(2));
        let response = post_form(
            &format!("{}/link/delayed", AD_BASE),
            &[
                ("Authorization", auth),
                ("User-Agent", "CineBridge-Android/1.0"),
            ],
            &[("id", &id)],
        )?;
        let data = response.json().unwrap_or(Value::Null);
        if !response.is_success() || string_field(&data, "status") != "success" {
            return Err(alldebrid_error(
                &response,
                &data,
                "AllDebrid delayed link lookup failed.",
            ));
        }
        let payload = data.get("data").cloned().unwrap_or(Value::Null);
        match int_field(&payload, "status") {
            2 => {
                let link = string_field(&payload, "link");
                if link.is_empty() {
                    return Err("AllDebrid returned an empty delayed link.".into());
                }
                return Ok(TransferLink {
                    url: link,
                    name: String::new(),
                    size_bytes: 0,
                });
            }
            3 => return Err("AllDebrid delayed link generation failed.".into()),
            _ => continue,
        }
    }
    Err("Timed out waiting for AllDebrid to prepare the download link.".into())
}

fn alldebrid_delete(key: &str, transfer_id: &str) -> Result<(), String> {
    let auth = format!("Bearer {}", key.trim());
    let response = post_form(
        &format!("{}/magnet/delete", AD_BASE),
        &[
            ("Authorization", &auth),
            ("User-Agent", "CineBridge-Android/1.0"),
        ],
        &[("id", transfer_id)],
    )?;
    let data = response.json().unwrap_or(Value::Null);
    if response.is_success() && string_field(&data, "status") == "success" {
        return Ok(());
    }
    let code = data
        .get("error")
        .and_then(|e| e.get("code"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_uppercase();
    if code.contains("NOT_FOUND") {
        return Ok(());
    }
    Err(alldebrid_error(
        &response,
        &data,
        "AllDebrid could not delete this transfer.",
    ))
}

fn alldebrid_error(response: &HttpResponse, data: &Value, fallback: &str) -> String {
    if let Some(message) = data
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|v| v.as_str())
    {
        if !message.trim().is_empty() {
            return clean_error(message);
        }
    }
    provider_message(response, "AllDebrid", fallback)
}

fn last_path_segment(uri: &str) -> String {
    let trimmed = uri.trim().trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or("").to_string()
}

fn status_label(status: &str) -> &'static str {
    match status {
        "queued" => "Queued",
        "processing" => "Processing",
        "ready" => "Ready",
        "failed" => "Failed",
        "cancelled" => "Cancelled",
        _ => "Unknown",
    }
}
