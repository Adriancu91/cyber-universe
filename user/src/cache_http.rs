//! P6-TUF-125: the browser's HTTP cache (RFC 9111, the parts a private cache of one program needs): what may be kept
//! (§3), how long it stays fresh (§4.2: `max-age`, `Expires` - `Date`, the 10 % heuristic from `Last-Modified`), its
//! age (§4.2.3, with the `Age` header), and the conditional request when it is stale (§4.3: `If-None-Match`,
//! `If-Modified-Since`; a 304 refreshes the stored answer, §4.3.4). Kept in memory, the oldest used dropped first.
//! No clock is needed: lifetimes come from the server's own dates, ages from the program's uptime.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// One stored answer.
pub struct Stored {
    pub url: String,
    pub status: u16,
    /// Header names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Uptime when it was received or last validated.
    at_ms: u64,
    /// Its age when received (the `Age` header), seconds.
    age0: u64,
    /// How long it stays fresh, seconds.
    life: u64,
}

impl Stored {
    pub fn header(&self, name: &str) -> Option<&str> {
        find(&self.headers, name)
    }
    fn age(&self, now_ms: u64) -> u64 {
        self.age0 + now_ms.saturating_sub(self.at_ms) / 1000
    }
}

/// What the cache has for an address.
pub enum Look<'a> {
    /// Fresh: use it without asking the server.
    Fresh(&'a Stored),
    /// Stale, or must be checked: these request headers make the request conditional.
    Check(String),
    Miss,
}

pub struct Cache {
    items: Vec<Stored>,
    bytes: usize,
    max: usize,
}

pub fn find<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// The value of a `Cache-Control` directive: Some("") for a directive without a value.
fn directive<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().filter(|(k, _)| k == "cache-control").flat_map(|(_, v)| v.split(',')).find_map(|d| {
        let d = d.trim();
        let (k, v) = d.split_once('=').unwrap_or((d, ""));
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().trim_matches('"'))
    })
}

fn seconds(v: &str) -> Option<u64> {
    let v = v.trim();
    (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())).then(|| v.parse().unwrap_or(u64::MAX))
}

/// An HTTP date (RFC 9110 §5.6.7: IMF-fixdate, the obsolete RFC 850 form and asctime) as seconds since 1970.
pub fn http_date(v: &str) -> Option<u64> {
    let words: Vec<&str> = v.split([' ', ',', '-']).filter(|w| !w.is_empty()).collect();
    let month = |m: &str| ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|x| m.eq_ignore_ascii_case(x)).map(|i| i as u64 + 1);
    // [weekday, day, month, year, time, GMT] or asctime [weekday, month, day, time, year].
    let (day, mon, year, time) = match words.as_slice() {
        [_, d, m, y, t, ..] if d.bytes().all(|b| b.is_ascii_digit()) => (d.parse::<u64>().ok()?, month(m)?, y.parse::<u64>().ok()?, *t),
        [_, m, d, t, y] => (d.parse().ok()?, month(m)?, y.parse().ok()?, *t),
        _ => return None,
    };
    let year = if year < 70 { year + 2000 } else if year < 100 { year + 1900 } else { year };
    let mut hms = time.split(':').map(|x| x.parse::<u64>().ok());
    let (h, mi, s) = (hms.next()??, hms.next()??, hms.next()??);
    if !(1..=31).contains(&day) || year < 1970 || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    // Days since 1970 from the civil date (the usual shift of the year to start in March).
    let (y, m) = if mon <= 2 { (year - 1, mon + 9) } else { (year, mon - 3) };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s)
}

/// §3 and §4.2.1: None when the answer may not be kept; else how long it stays fresh, in seconds (0: keep, but check
/// it every time).
pub fn lifetime(status: u16, headers: &[(String, String)]) -> Option<u64> {
    if directive(headers, "no-store").is_some() || find(headers, "vary").is_some_and(|v| v.trim() == "*") {
        return None;
    }
    let validator = find(headers, "etag").is_some() || find(headers, "last-modified").is_some();
    if directive(headers, "no-cache").is_some() {
        return validator.then_some(0);
    }
    let explicit = directive(headers, "max-age").and_then(seconds).or_else(|| {
        let expires = find(headers, "expires")?;
        // An Expires that is not a date means "already expired" (§5.3).
        let date = find(headers, "date").and_then(http_date)?;
        Some(http_date(expires).map_or(0, |e| e.saturating_sub(date)))
    });
    // §4.2.2: the heuristic only for answers that are cacheable by default.
    let by_default = matches!(status, 200 | 203 | 204 | 300 | 301 | 308 | 404 | 405 | 410 | 414 | 501);
    match explicit {
        Some(s) if by_default || s > 0 => Some(s),
        Some(_) => validator.then_some(0),
        None if !by_default => None,
        None => {
            let heuristic = match (find(headers, "date").and_then(http_date), find(headers, "last-modified").and_then(http_date)) {
                (Some(d), Some(lm)) if d > lm => ((d - lm) / 10).min(86_400),
                _ => 0,
            };
            (heuristic > 0 || validator).then_some(heuristic)
        }
    }
}

/// Headers a 304 may not replace (RFC 9111 §3.2).
fn kept(name: &str) -> bool {
    matches!(name, "content-encoding" | "content-length" | "content-range" | "content-type" | "transfer-encoding")
}

impl Cache {
    pub fn new(max: usize) -> Cache {
        Cache { items: Vec::new(), bytes: 0, max }
    }

    /// `reload`: the user asked for the page again (F5), so even a fresh answer is checked.
    pub fn look(&mut self, url: &str, now_ms: u64, reload: bool) -> Look<'_> {
        let Some(i) = self.items.iter().position(|s| s.url == url) else { return Look::Miss };
        // The most recently used goes last.
        let s = self.items.remove(i);
        self.items.push(s);
        let s = self.items.last().expect("just pushed");
        if !reload && s.age(now_ms) < s.life {
            return Look::Fresh(s);
        }
        let mut cond = String::new();
        if let Some(e) = s.header("etag") {
            cond.push_str("If-None-Match: ");
            cond.push_str(e);
            cond.push_str("\r\n");
        }
        if let Some(lm) = s.header("last-modified") {
            cond.push_str("If-Modified-Since: ");
            cond.push_str(lm);
            cond.push_str("\r\n");
        }
        if cond.is_empty() { Look::Miss } else { Look::Check(cond) }
    }

    /// Keeps a full answer when the rules allow it; true when kept.
    pub fn store(&mut self, url: &str, status: u16, headers: &[(String, String)], body: &[u8], now_ms: u64) -> bool {
        self.forget(url);
        let Some(life) = lifetime(status, headers) else { return false };
        if body.len() > self.max / 4 {
            return false;
        }
        let age0 = find(headers, "age").and_then(seconds).unwrap_or(0);
        self.bytes += body.len();
        self.items.push(Stored { url: url.to_string(), status, headers: headers.to_vec(), body: body.to_vec(), at_ms: now_ms, age0, life });
        while self.bytes > self.max && self.items.len() > 1 {
            let old = self.items.remove(0);
            self.bytes -= old.body.len();
        }
        true
    }

    /// §4.3.4: a 304 for `url` updates the stored headers and its freshness; the stored answer to use, if any.
    pub fn refresh(&mut self, url: &str, headers: &[(String, String)], now_ms: u64) -> Option<&Stored> {
        let i = self.items.iter().position(|s| s.url == url)?;
        let s = &mut self.items[i];
        for (k, v) in headers {
            if kept(k) {
                continue;
            }
            match s.headers.iter_mut().find(|(n, _)| n == k) {
                Some(slot) => slot.1 = v.clone(),
                None => s.headers.push((k.clone(), v.clone())),
            }
        }
        match lifetime(s.status, &s.headers) {
            Some(life) => {
                s.life = life;
                s.at_ms = now_ms;
                s.age0 = find(headers, "age").and_then(seconds).unwrap_or(0);
                Some(&self.items[i])
            }
            // Now marked no-store: this once it is still the answer, but it is never fresh again.
            None => {
                s.life = 0;
                Some(&self.items[i])
            }
        }
    }

    pub fn forget(&mut self, url: &str) {
        if let Some(i) = self.items.iter().position(|s| s.url == url) {
            let s = self.items.remove(i);
            self.bytes -= s.body.len();
        }
    }
}
