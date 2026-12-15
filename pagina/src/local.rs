//! Addresses that need no network: `blob:` (File API, 8) and `data:` (Fetch, 6 "`data:` URLs").

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::encoding;
use crate::tree::Resource;
use crate::url::percent_decode;

/// What a `blob:` or `data:` address holds.
#[derive(Clone, PartialEq, Debug)]
pub struct LocalData {
    /// The media type with its parameters.
    pub content_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Local {
    blobs: BTreeMap<String, LocalData>,
}

impl Local {
    pub fn keep(&mut self, url: &str, content_type: &str, bytes: &[u8]) {
        self.blobs.insert(url.to_string(), LocalData { content_type: content_type.to_string(), bytes: bytes.to_vec() });
    }

    pub fn drop(&mut self, url: &str) {
        self.blobs.remove(url);
    }

    pub fn get(&self, url: &str) -> Option<LocalData> {
        let url = url.split('#').next().unwrap_or("");
        if url.starts_with("blob:") {
            return self.blobs.get(url).cloned();
        }
        data_url(url)
    }

    /// The same as text, for scripts and frames.
    pub fn load(&self, url: &str) -> Option<Resource> {
        let d = self.get(url)?;
        let mut parts = d.content_type.split(';');
        let essence = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let label = parts.find_map(|p| p.trim().strip_prefix("charset=").map(|c| c.trim_matches('"').to_string()));
        let label = label.as_deref().and_then(encoding::name).unwrap_or("utf-8");
        let body = encoding::decode(label, &d.bytes, false).unwrap_or_default();
        Some(Resource { url: url.to_string(), content_type: essence, body })
    }
}

pub fn is_local(url: &str) -> bool {
    url.starts_with("blob:") || url.starts_with("data:")
}

/// "`data:` URL processor".
fn data_url(url: &str) -> Option<LocalData> {
    let (head, body) = url.strip_prefix("data:")?.split_once(',')?;
    let mut head = head.trim_matches(|c: char| c.is_ascii_whitespace());
    let mut bytes = percent_decode(body);
    if let Some(at) = head.rfind(';') {
        if head[at + 1..].trim_matches(' ').eq_ignore_ascii_case("base64") {
            head = &head[..at];
            bytes = base64(&bytes)?;
        }
    }
    let content_type = match head {
        "" => "text/plain;charset=US-ASCII".to_string(),
        h if h.starts_with(';') => alloc::format!("text/plain{h}"),
        h if h.contains('/') => h.to_string(),
        _ => "text/plain;charset=US-ASCII".to_string(),
    };
    Some(LocalData { content_type, bytes })
}

/// "Forgiving-base64 decode" (Infra, 7).
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let mut t: Vec<u8> = text.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    if t.len() % 4 == 0 {
        for _ in 0..2 {
            if t.last() == Some(&b'=') {
                t.pop();
            }
        }
    }
    if t.len() % 4 == 1 {
        return None;
    }
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(t.len() / 4 * 3 + 2), 0u32, 0u32);
    for b in t {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6 | v as u32) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_addresses() {
        let get = |u: &str| Local::default().get(u).map(|d| (d.content_type, String::from_utf8_lossy(&d.bytes).into_owned()));
        let ok = |t: &str, b: &str| Some((t.to_string(), b.to_string()));
        assert_eq!(get("data:,a%20b#c"), ok("text/plain;charset=US-ASCII", "a b"));
        assert_eq!(get("data:text/html;charset=utf-8;base64,YcSD"), ok("text/html;charset=utf-8", "aă"));
        assert_eq!(get("data:;base64,YQ"), ok("text/plain;charset=US-ASCII", "a"));
        assert_eq!(get("data:;base64,Y"), None);
        assert_eq!(get("data:text/html"), None);
        assert_eq!(get("blob:x"), None);
    }
}
