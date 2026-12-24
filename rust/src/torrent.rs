use crate::util::{hex_bytes, url_encode};
use sha1::{Digest, Sha1};

fn parse_string(data: &[u8], pos: usize) -> Result<(&[u8], usize), String> {
    if pos >= data.len() {
        return Err("Malformed torrent file.".into());
    }
    let mut i = pos;
    let mut length: usize = 0;
    let mut digits = 0;
    while i < data.len() && data[i].is_ascii_digit() {
        length = length
            .checked_mul(10)
            .and_then(|v| v.checked_add((data[i] - b'0') as usize))
            .ok_or_else(|| "Malformed torrent file.".to_string())?;
        digits += 1;
        i += 1;
    }
    if digits == 0 || i >= data.len() || data[i] != b':' {
        return Err("Malformed torrent file.".into());
    }
    i += 1;
    let end = i
        .checked_add(length)
        .filter(|end| *end <= data.len())
        .ok_or_else(|| "Malformed torrent file.".to_string())?;
    Ok((&data[i..end], end))
}

fn skip_value(data: &[u8], pos: usize) -> Result<usize, String> {
    if pos >= data.len() {
        return Err("Malformed torrent file.".into());
    }
    match data[pos] {
        b'i' => {
            let end = data[pos..]
                .iter()
                .position(|b| *b == b'e')
                .map(|v| pos + v)
                .ok_or_else(|| "Malformed torrent file.".to_string())?;
            Ok(end + 1)
        }
        b'l' | b'd' => {
            let mut i = pos + 1;
            loop {
                if i >= data.len() {
                    return Err("Malformed torrent file.".into());
                }
                if data[i] == b'e' {
                    return Ok(i + 1);
                }
                if data[pos] == b'd' {
                    let (_, next) = parse_string(data, i)?;
                    i = skip_value(data, next)?;
                } else {
                    i = skip_value(data, i)?;
                }
            }
        }
        b'0'..=b'9' => {
            let (_, end) = parse_string(data, pos)?;
            Ok(end)
        }
        _ => Err("Malformed torrent file.".into()),
    }
}

/// Extract the magnet URI and torrent name from a .torrent payload.
/// The v1 info-hash is the SHA-1 of the exact bencoded info dictionary.
pub fn extract_magnet(data: &[u8]) -> Result<(String, String), String> {
    if data.len() < 2 || data[0] != b'd' {
        return Err("That URL did not return a valid .torrent file.".into());
    }
    let mut i = 1;
    let mut info: Option<(usize, usize)> = None;
    let mut name = String::new();
    loop {
        if i >= data.len() {
            return Err("Malformed torrent file.".into());
        }
        if data[i] == b'e' {
            break;
        }
        let (key, next) = parse_string(data, i)?;
        let value_start = next;
        let value_end = skip_value(data, value_start)?;
        if key == b"info" {
            info = Some((value_start, value_end));
        } else if key == b"name" || key == b"name.utf-8" {
            if let Ok((raw, _)) = parse_string(data, value_start) {
                if let Ok(text) = std::str::from_utf8(raw) {
                    name = text.trim().to_string();
                }
            }
        }
        i = value_end;
    }
    let (start, end) = info.ok_or_else(|| "Torrent file has no info section.".to_string())?;
    if end <= start {
        return Err("Malformed torrent file.".into());
    }
    if name.is_empty() {
        name = name_from_info(data, start, end);
    }
    let mut hasher = Sha1::new();
    hasher.update(&data[start..end]);
    let hash = hex_bytes(&hasher.finalize());
    if name.is_empty() {
        name = hash.clone();
    }
    let magnet = format!("magnet:?xt=urn:btih:{hash}&dn={}", url_encode(&name));
    Ok((magnet, name))
}

fn name_from_info(data: &[u8], start: usize, end: usize) -> String {
    if start >= end || data[start] != b'd' {
        return String::new();
    }
    let mut i = start + 1;
    while i < end {
        if data[i] == b'e' {
            break;
        }
        let Ok((key, next)) = parse_string(data, i) else {
            break;
        };
        if key == b"name" || key == b"name.utf-8" {
            if let Ok((raw, _)) = parse_string(data, next) {
                return String::from_utf8_lossy(raw).trim().to_string();
            }
            return String::new();
        }
        match skip_value(data, next) {
            Ok(next_value) => i = next_value,
            Err(_) => break,
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_infohash_and_name() {
        // top-level dict: info -> {name: "My File", piece length: 16384, pieces: "abc"}, comment -> ...
        let info = b"d4:name7:My File12:piece lengthi16384e6:pieces3:abce";
        let mut payload = Vec::new();
        payload.extend_from_slice(b"d4:info");
        payload.extend_from_slice(info);
        payload.extend_from_slice(b"7:comment5:hello");
        payload.push(b'e');

        let (magnet, name) = extract_magnet(&payload).unwrap();
        let mut hasher = Sha1::new();
        hasher.update(info);
        let expected = hex_bytes(&hasher.finalize());
        assert_eq!(name, "My File");
        assert!(magnet.contains(&format!("xt=urn:btih:{expected}")));
        assert!(magnet.contains("dn=My+File"));
    }

    #[test]
    fn rejects_invalid_payload() {
        assert!(extract_magnet(b"not-a-torrent").is_err());
        assert!(extract_magnet(b"d4:name").is_err());
    }
}
