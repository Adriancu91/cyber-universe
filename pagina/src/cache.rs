//! The memory of a browser for HTTP answers (RFC 9111, and the cache modes of Fetch): which answers may be kept, for how
//! long, and what to ask the server about those that are old. Used by the test runner; the browser's network may use it
//! too: `look` before a request goes out, `came` when its answer is here. Answers of one site are never given to the pages
//! of another (`Request::partition`).

use crate::cookies::http_date;
use crate::tree::{Request, Response};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// `cache` of a request in Fetch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CacheMode {
    #[default]
    Default,
    /// Neither read nor kept.
    NoStore,
    /// Not read, but kept.
    Reload,
    /// The server is always asked whether what we have is still good.
    NoCache,
    /// What we have, however old.
    ForceCache,
    /// The same, or nothing.
    OnlyIfCached,
}

/// What `look` has found.
#[derive(Debug)]
pub enum Found {
    /// The answer: nothing has to be asked. `refresh` = it is a little old: give it, and ask again in the background with
    /// these headers added (`stale-while-revalidate`).
    Here { answer: Response, refresh: Option<Vec<(String, String)>> },
    /// Ask, with these headers added.
    Ask(Vec<(String, String)>),
    /// Nothing is kept and nothing may be asked (`OnlyIfCached`): a network error.
    Nothing,
}

struct Entry {
    partition: String,
    url: String,
    answer: Response,
    /// The headers of the request that the answer depends on (`Vary`), with their values.
    vary: Vec<(String, Option<String>)>,
    /// Asked for with cookies or without: not the same answer.
    cookies: bool,
    /// Corrected age at `at` (seconds), and when that was (milliseconds since the Unix epoch).
    age: f64,
    at: f64,
}

/// Everything in memory, the least used answers go first when there is no more room.
pub struct Cache {
    entries: VecDeque<Entry>,
    size: usize,
    room: usize,
}

/// Statuses that may be kept without an explicit life time (RFC 9110, 15.1).
const USUAL: &[u16] = &[200, 203, 204, 300, 301, 308, 404, 405, 410, 414, 501];

fn get<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|x| x.0.eq_ignore_ascii_case(name)).map(|x| x.1.as_str())
}

/// All the values of a header, in one.
fn all(h: &[(String, String)], name: &str) -> Option<String> {
    let l: Vec<&str> = h.iter().filter(|x| x.0.eq_ignore_ascii_case(name)).map(|x| x.1.as_str()).collect();
    (!l.is_empty()).then(|| l.join(", "))
}

/// `Cache-Control`: (name in lower case, argument).
fn directives(h: &[(String, String)]) -> Vec<(String, Option<String>)> {
    let (text, mut out) = (all(h, "cache-control").unwrap_or_default(), Vec::new());
    let (mut quoted, mut start) = (false, 0);
    for (i, c) in text.char_indices().chain([(text.len(), ',')]) {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted || i == text.len() => {
                let part = text[start..i].trim();
                start = (i + 1).min(text.len());
                if !part.is_empty() {
                    let (k, v) = part.split_once('=').map_or((part, None), |(k, v)| (k.trim(), Some(v.trim().trim_matches('"').to_string())));
                    out.push((k.to_ascii_lowercase(), v));
                }
            }
            _ => {}
        }
    }
    out
}

fn has(d: &[(String, Option<String>)], name: &str) -> bool {
    d.iter().any(|x| x.0 == name)
}

/// The seconds of a directive; something that is not a number counts as zero.
fn seconds(d: &[(String, Option<String>)], name: &str) -> Option<f64> {
    let v = &d.iter().find(|x| x.0 == name)?.1;
    Some(v.as_deref().and_then(|v| if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) { v.parse::<f64>().ok() } else { None }).unwrap_or(0.0))
}

fn date(h: &[(String, String)], name: &str) -> Option<f64> {
    http_date(get(h, name)?)
}

/// How long an answer is good, in seconds, from when the server made it.
fn life(a: &Response) -> f64 {
    let d = directives(&a.headers);
    if let Some(s) = seconds(&d, "max-age") {
        return s;
    }
    let made = date(&a.headers, "date");
    if get(&a.headers, "expires").is_some() {
        return match (date(&a.headers, "expires"), made) {
            (Some(e), Some(m)) => ((e - m) / 1000.0).max(0.0),
            _ => 0.0,
        };
    }
    // The server did not say: a tenth of the time since the last change.
    match (date(&a.headers, "last-modified"), made) {
        (Some(l), Some(m)) if USUAL.contains(&a.status) || has(&d, "public") => ((m - l) / 10_000.0).clamp(0.0, 86_400.0 * 7.0),
        _ => 0.0,
    }
}

fn without_fragment(u: &str) -> &str {
    u.split('#').next().unwrap_or(u)
}

impl Default for Cache {
    fn default() -> Self {
        Cache::new(64 << 20)
    }
}

impl Cache {
    /// `room` = how many bytes of answers may be kept.
    pub fn new(room: usize) -> Self {
        Cache { entries: VecDeque::new(), size: 0, room }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.size = 0;
    }

    /// `Clear-Site-Data: "cache"`: the answers of this origin that are kept for `partition`.
    pub fn clear_site(&mut self, url: &str, partition: &str) {
        let origin = |u: &str| crate::url::Url::parse(u, None).map(|u| u.origin());
        let gone = origin(url);
        for i in (0..self.entries.len()).rev() {
            if self.entries[i].partition == partition && origin(&self.entries[i].url) == gone {
                self.remove(i);
            }
        }
    }

    /// Bytes in use.
    pub fn size(&self) -> usize {
        self.size
    }

    fn find(&self, r: &Request) -> Option<usize> {
        let url = without_fragment(&r.url);
        self.entries.iter().position(|e| e.url == url && e.partition == r.partition && e.cookies == r.cookies && e.vary.iter().all(|(k, v)| all(&r.headers, k) == *v))
    }

    fn remove(&mut self, i: usize) {
        if let Some(e) = self.entries.remove(i) {
            self.size -= weight(&e);
        }
    }

    /// Before a request goes out. `now` = milliseconds since the Unix epoch.
    pub fn look(&mut self, r: &Request, now: f64) -> Found {
        let mut mode = r.cache;
        // A page that asks with conditions of its own gets the server's answer.
        if mode == CacheMode::Default && ["if-modified-since", "if-none-match", "if-unmodified-since", "if-match", "if-range"].iter().any(|h| get(&r.headers, h).is_some()) {
            mode = CacheMode::NoStore;
        }
        let mut more = Vec::new();
        let says = get(&r.headers, "cache-control").is_some();
        match mode {
            CacheMode::NoStore | CacheMode::Reload => {
                if get(&r.headers, "pragma").is_none() {
                    more.push(("Pragma".to_string(), "no-cache".to_string()));
                }
                if !says {
                    more.push(("Cache-Control".to_string(), "no-cache".to_string()));
                }
                return Found::Ask(if r.cache == mode { more } else { Vec::new() });
            }
            CacheMode::NoCache if !says => more.push(("Cache-Control".to_string(), "max-age=0".to_string())),
            _ => {}
        }
        if r.method != "GET" || get(&r.headers, "range").is_some() {
            return if mode == CacheMode::OnlyIfCached { Found::Nothing } else { Found::Ask(more) };
        }
        let wants = directives(&r.headers);
        let Some(i) = self.find(r) else {
            if mode == CacheMode::OnlyIfCached {
                return Found::Nothing;
            }
            if has(&wants, "only-if-cached") {
                return Found::Here { answer: Response { status: 504, status_text: "Gateway Timeout".into(), ..Response::default() }, refresh: None };
            }
            return Found::Ask(more);
        };
        let Some(e) = self.entries.remove(i) else { return Found::Ask(more) };
        // (The last used ones are at the front.)
        self.entries.push_front(e);
        let e = &self.entries[0];
        let says = directives(&e.answer.headers);
        let (age, life) = (e.age + ((now - e.at) / 1000.0).max(0.0), life(&e.answer));
        let old = age - life;
        let mut again: Vec<(String, String)> = Vec::new();
        if let Some(t) = get(&e.answer.headers, "etag") {
            again.push(("If-None-Match".into(), t.into()));
        }
        if let Some(t) = get(&e.answer.headers, "last-modified") {
            again.push(("If-Modified-Since".into(), t.into()));
        }
        let mut given = e.answer.clone();
        given.headers.retain(|h| !h.0.eq_ignore_ascii_case("age"));
        given.headers.push(("Age".into(), format!("{}", age as u64)));
        let mut refresh = None;
        let good = match mode {
            CacheMode::ForceCache | CacheMode::OnlyIfCached => true,
            CacheMode::NoCache => false,
            _ if has(&says, "no-cache") || has(&wants, "no-cache") || has(&wants, "no-store") || (wants.is_empty() && get(&r.headers, "pragma").is_some_and(|p| p.eq_ignore_ascii_case("no-cache"))) => false,
            _ if seconds(&wants, "max-age").is_some_and(|m| age > m || m == 0.0) || seconds(&wants, "min-fresh").is_some_and(|m| -old < m) => false,
            _ if old < 0.0 => true,
            _ if has(&says, "must-revalidate") => false,
            _ => match (wants.iter().find(|x| x.0 == "max-stale"), seconds(&says, "stale-while-revalidate")) {
                (Some((_, None)), _) => true,
                (Some(_), _) if seconds(&wants, "max-stale").is_some_and(|m| old <= m) => true,
                (_, Some(m)) if old <= m => {
                    refresh = Some(again.clone());
                    true
                }
                _ => false,
            },
        };
        if good {
            return Found::Here { answer: given, refresh };
        }
        more.extend(again);
        Found::Ask(more)
    }

    /// The answer to a request (with its whole body) is here. `asked` = what `look` had added; `sent` and `now` = when the
    /// request went out and when the answer came. `Some` = the server says that what we have is still good: give this to
    /// the page in place of its 304.
    pub fn came(&mut self, r: &Request, asked: &[(String, String)], answer: &Response, sent: f64, now: f64) -> Option<Response> {
        let url = without_fragment(&r.url);
        // (An answer that empties the memory is not the first thing to be put in it.)
        if all(&answer.headers, "clear-site-data").is_some_and(|t| t.contains("\"cache\"") || t.contains("\"*\"")) {
            return None;
        }
        if !matches!(r.method.as_str(), "GET" | "HEAD" | "OPTIONS" | "TRACE") {
            // Something has changed there.
            if (200..400).contains(&answer.status) {
                let mut gone = alloc::vec![url.to_string()];
                for h in ["location", "content-location"] {
                    if let Some(u) = get(&answer.headers, h).and_then(|l| crate::url::resolve(l, url)) {
                        if crate::url::Url::parse(&u, None).map(|u| u.origin()) == crate::url::Url::parse(url, None).map(|u| u.origin()) {
                            gone.push(without_fragment(&u).into());
                        }
                    }
                }
                for i in (0..self.entries.len()).rev() {
                    if gone.contains(&self.entries[i].url) {
                        self.remove(i);
                    }
                }
            }
            // What was changed may come back whole, for the next GET (RFC 9110, 8.7).
            let here = get(&answer.headers, "content-location").and_then(|l| crate::url::resolve(l, url)).is_some_and(|u| without_fragment(&u) == url);
            if answer.status != 200 || !here || life(answer) <= 0.0 {
                return None;
            }
            let r = Request { method: "GET".into(), ..r.clone() };
            return self.came(&r, &[], answer, sent, now);
        }
        if r.method != "GET" {
            return None;
        }
        let ours = asked.iter().any(|h| h.0.starts_with("If-"));
        if answer.status == 304 {
            let i = ours.then(|| self.find(r)).flatten()?;
            let mut e = self.entries.remove(i)?;
            self.size -= weight(&e);
            for (k, _) in &answer.headers {
                if !keeps_old(k) {
                    e.answer.headers.retain(|h| !h.0.eq_ignore_ascii_case(k));
                }
            }
            e.answer.headers.extend(answer.headers.iter().filter(|h| !keeps_old(&h.0)).cloned());
            (e.age, e.at) = (age_now(answer, sent, now), now);
            let out = e.answer.clone();
            self.size += weight(&e);
            self.entries.push_front(e);
            return Some(out);
        }
        if r.cache == CacheMode::NoStore || get(&r.headers, "range").is_some() || (r.cache == CacheMode::Default && !ours && ["if-modified-since", "if-none-match", "if-unmodified-since", "if-match", "if-range"].iter().any(|h| get(&r.headers, h).is_some())) {
            return None;
        }
        // A server in trouble does not take away what we have.
        if let Some(i) = self.find(r).filter(|_| answer.status < 500) {
            self.remove(i);
        }
        let d = directives(&answer.headers);
        let said = seconds(&d, "max-age").is_some() || get(&answer.headers, "expires").is_some() || has(&d, "public");
        let varies = all(&answer.headers, "vary").unwrap_or_default();
        if has(&d, "no-store") || has(&directives(&r.headers), "no-store") || answer.status < 200 || answer.status == 206 || !(said || USUAL.contains(&answer.status)) || varies.split(',').any(|v| v.trim() == "*") {
            return None;
        }
        let vary = varies.split(',').map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty()).map(|v| { let x = all(&r.headers, &v); (v, x) }).collect();
        let mut answer = answer.clone();
        answer.headers.retain(|h| !h.0.eq_ignore_ascii_case("set-cookie"));
        let (age, at) = (age_now(&answer, sent, now), now);
        // Without a date, it was made when it came.
        if get(&answer.headers, "date").is_none() {
            answer.headers.push(("Date".into(), crate::cookies::write_date(now)));
        }
        let e = Entry { partition: r.partition.clone(), url: url.into(), cookies: r.cookies, answer, vary, age, at };
        if weight(&e) > self.room / 4 {
            return None;
        }
        self.size += weight(&e);
        self.entries.push_front(e);
        while self.size > self.room {
            self.remove(self.entries.len() - 1);
        }
        None
    }
}

fn weight(e: &Entry) -> usize {
    e.answer.body.len() + e.url.len() + e.answer.headers.iter().map(|h| h.0.len() + h.1.len() + 48).sum::<usize>() + 200
}

/// Headers that belong to the bytes we have, whatever a 304 says.
fn keeps_old(name: &str) -> bool {
    ["content-encoding", "content-length", "content-range", "content-type", "transfer-encoding", "set-cookie"].iter().any(|h| name.eq_ignore_ascii_case(h))
}

/// 4.2.3 "Calculating Age", in seconds.
fn age_now(a: &Response, sent: f64, now: f64) -> f64 {
    let said = get(&a.headers, "age").and_then(|v| v.split(',').next()?.trim().parse::<f64>().ok()).unwrap_or(0.0).max(0.0);
    let apparent = date(&a.headers, "date").map_or(0.0, |d| ((now - d) / 1000.0 - 1.0).max(0.0));
    apparent.max(said + ((now - sent) / 1000.0).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(l: &[(&str, &str)]) -> Vec<(String, String)> {
        l.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
    fn ask(cache: CacheMode, headers: &[(&str, &str)]) -> Request {
        Request { method: "GET".into(), url: "https://a.ro/x#y".into(), headers: h(headers), cache, ..Request::default() }
    }
    fn answer(status: u16, headers: &[(&str, &str)]) -> Response {
        Response { status, headers: h(headers), body: b"abc".to_vec(), ..Response::default() }
    }
    const NOW: f64 = 784_111_777_000.0;
    const DATE: (&str, &str) = ("Date", "Sun, 06 Nov 1994 08:49:37 GMT");

    #[test]
    fn keeps_and_asks_again() {
        let mut c = Cache::default();
        let r = ask(CacheMode::Default, &[]);
        assert!(matches!(c.look(&r, NOW), Found::Ask(l) if l.is_empty()));
        assert!(c.came(&r, &[], &answer(200, &[DATE, ("Cache-Control", "max-age=10"), ("ETag", "\"1\""), ("Set-Cookie", "a=b")]), NOW, NOW).is_none());
        let Found::Here { answer: a, refresh: None } = c.look(&r, NOW + 9_000.0) else { panic!() };
        assert_eq!((a.body.as_slice(), get(&a.headers, "age"), get(&a.headers, "set-cookie")), (&b"abc"[..], Some("9"), None));
        let Found::Ask(more) = c.look(&r, NOW + 11_000.0) else { panic!() };
        assert_eq!(more, h(&[("If-None-Match", "\"1\"")]));
        let fresh = c.came(&r, &more, &answer(304, &[("Date", "Sun, 06 Nov 1994 08:49:48 GMT"), ("X", "2")]), NOW + 11_000.0, NOW + 11_000.0).unwrap();
        assert_eq!((fresh.status, get(&fresh.headers, "x")), (200, Some("2")));
        assert!(matches!(c.look(&r, NOW + 12_000.0), Found::Here { .. }));
        // Another site does not see it; a change takes it away.
        assert!(matches!(c.look(&Request { partition: "https://b.ro".into(), ..r.clone() }, NOW + 12_000.0), Found::Ask(_)));
        c.came(&Request { method: "POST".into(), ..r.clone() }, &[], &answer(200, &[]), NOW, NOW);
        assert!(matches!(c.look(&r, NOW + 12_000.0), Found::Ask(_)));
        assert_eq!(c.size(), 0);
    }

    #[test]
    fn modes_and_variants() {
        let mut c = Cache::default();
        assert!(matches!(c.look(&ask(CacheMode::OnlyIfCached, &[]), NOW), Found::Nothing));
        let r = ask(CacheMode::Default, &[("Accept-Language", "ro")]);
        c.came(&r, &[], &answer(200, &[DATE, ("Expires", "0"), ("Vary", "accept-language")]), NOW, NOW);
        assert!(matches!(c.look(&ask(CacheMode::ForceCache, &[("accept-language", "ro")]), NOW + 1e9), Found::Here { .. }));
        assert!(matches!(c.look(&ask(CacheMode::OnlyIfCached, &[("accept-language", "en")]), NOW), Found::Nothing));
        assert!(matches!(c.look(&r, NOW), Found::Ask(_)));
        let Found::Ask(l) = c.look(&ask(CacheMode::Reload, &[]), NOW) else { panic!() };
        assert_eq!(l, h(&[("Pragma", "no-cache"), ("Cache-Control", "no-cache")]));
        // It never grows over its room.
        let mut small = Cache::new(4_000);
        for i in 0..100 {
            let r = Request { method: "GET".into(), url: format!("https://a.ro/{i}"), ..Request::default() };
            small.came(&r, &[], &answer(200, &[DATE, ("Cache-Control", "max-age=10")]), NOW, NOW);
            assert!(small.size() <= 4_000);
        }
    }
}
