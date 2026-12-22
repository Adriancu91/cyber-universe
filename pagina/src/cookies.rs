//! A cookie jar after RFC 6265bis: what a site may set, which cookies go to which address. Used by the test page;
//! the browser's network may use it too (`Set-Cookie` lines in, the `Cookie` header out).

use crate::url::Url;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SameSite {
    Strict,
    Lax,
    None,
    /// Not written: treated as `Lax`.
    Default,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    /// Milliseconds since the Unix epoch; `None` = until the browser closes.
    pub expires: Option<f64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
    created: u64,
}

/// Where a request or a script comes from, as seen from the cookie's site.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum From {
    #[default]
    SameSite,
    /// A link followed from another site (a safe, top-level navigation).
    OtherSiteLink,
    /// A form sent by another site, whose answer is the page shown: what comes back may be kept.
    OtherSiteForm,
    OtherSite,
    /// A frame or a file of another site, in a browser that keeps cookies from them (`Pagina::third_party_cookies`).
    Nobody,
}

#[derive(Default)]
pub struct Jar {
    cookies: Vec<Cookie>,
    clock: u64,
}

const MAX_AGE_MS: f64 = 400.0 * 86_400_000.0;
const PER_DOMAIN: usize = 180;
/// Common endings under which anyone can register a name. The full Public Suffix List is not here yet: until then
/// a site under another such ending could set a cookie for its neighbours.
const SHARED: &[&str] = &[
    "com.ro", "org.ro", "info.ro", "firm.ro", "store.ro", "nom.ro", "rec.ro", "arts.ro", "tm.ro", "nt.ro", "www.ro", "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "co.jp", "co.nz", "com.br",
    "com.tr", "co.in", "co.za", "com.cn", "com.mx", "com.pl", "com.ua", "github.io", "gitlab.io", "pages.dev", "vercel.app", "netlify.app", "herokuapp.com", "blogspot.com", "web.app",
];

fn is_ip(host: &str) -> bool {
    host.starts_with('[') || host.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn domain_match(host: &str, domain: &str) -> bool {
    host == domain || (!is_ip(host) && host.strip_suffix(domain).is_some_and(|r| r.ends_with('.')))
}

/// The domain that can be registered, under which a host lives ("site" in HTML); the host itself when there is none.
pub fn site(host: &str) -> &str {
    if is_ip(host) {
        return host;
    }
    let mut best = host;
    for (i, _) in host.match_indices('.') {
        let rest = &host[i + 1..];
        if !rest.contains('.') || SHARED.contains(&rest) {
            break;
        }
        best = rest;
    }
    best
}

fn path_match(path: &str, cookie: &str) -> bool {
    path == cookie || path.strip_prefix(cookie).is_some_and(|r| cookie.ends_with('/') || r.starts_with('/'))
}

fn trim(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

impl Jar {
    /// One `Set-Cookie` value (`http`) or one write to `document.cookie`. False = refused.
    pub fn set(&mut self, url: &Url, text: &str, http: bool, from: From, now: f64) -> bool {
        if from == From::Nobody {
            return false;
        }
        // Control characters: the cookie is refused; NUL, CR and LF end the line in scripts' view too.
        if text.chars().any(|c| (c as u32) < 0x20 && c != '\t' || c == '\x7f') {
            return false;
        }
        let Some(host) = url.host.clone().filter(|h| !h.is_empty()) else { return false };
        let (pair, rest) = text.split_once(';').unwrap_or((text, ""));
        let (name, value) = match pair.split_once('=') {
            Some((n, v)) => (trim(n), trim(v)),
            None => ("", trim(pair)),
        };
        if (name.is_empty() && value.is_empty()) || name.len() + value.len() > 4096 {
            return false;
        }
        let trusted = matches!(url.scheme.as_str(), "https" | "wss") || host == "localhost" || host == "127.0.0.1";
        self.clock += 1;
        let mut c = Cookie {
            name: name.into(),
            value: value.into(),
            domain: host.clone(),
            host_only: true,
            path: String::new(),
            expires: None,
            secure: false,
            http_only: false,
            same_site: SameSite::Default,
            created: self.clock,
        };
        let (mut max_age, mut expires, mut domain, mut path) = (None, None, None, None);
        for a in rest.split(';') {
            let (k, v) = a.split_once('=').unwrap_or((a, ""));
            let (k, v) = (trim(k).to_ascii_lowercase(), trim(v));
            if v.len() > 1024 {
                continue;
            }
            match k.as_str() {
                "expires" => expires = parse_date(v).or(expires),
                "max-age" => {
                    let digits = v.strip_prefix('-').unwrap_or(v);
                    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                        max_age = Some(if v.starts_with('-') { 0.0 } else { digits.parse::<f64>().unwrap_or(f64::MAX) * 1000.0 });
                    }
                }
                // Names are written in ASCII ("xn--"); a dot alone is no name.
                "domain" if v == "." || !v.is_ascii() => return false,
                "domain" => domain = Some(v.strip_prefix('.').unwrap_or(v).to_ascii_lowercase()),
                "path" => path = Some(v.to_string()),
                "secure" => c.secure = true,
                "httponly" => c.http_only = true,
                "samesite" => {
                    c.same_site = match v.to_ascii_lowercase().as_str() {
                        "strict" => SameSite::Strict,
                        "lax" => SameSite::Lax,
                        "none" => SameSite::None,
                        _ => SameSite::Default,
                    }
                }
                _ => {}
            }
        }
        c.expires = max_age.map(|m| now + m.min(MAX_AGE_MS)).or(expires.map(|e: f64| e.min(now + MAX_AGE_MS)));
        let domain_given = domain.as_deref().is_some_and(|d| !d.is_empty());
        if let Some(d) = domain.filter(|d| !d.is_empty()) {
            let Some(d) = Url::parse(&format!("http://{d}/"), None).and_then(|u| u.host) else { return false };
            let shared = !d.contains('.') || SHARED.contains(&d.as_str());
            if shared && d != host || !domain_match(&host, &d) {
                return false;
            }
            c.host_only = shared || is_ip(&host);
            c.domain = d;
        }
        let path_given = path.clone();
        c.path = path.filter(|p| p.starts_with('/')).unwrap_or_else(|| {
            let p = url.path_text();
            match p.rfind('/') {
                Some(i) if i > 0 && p.starts_with('/') => p[..i].to_string(),
                _ => "/".into(),
            }
        });
        if (c.secure && !trusted) || (c.http_only && !http) || (c.same_site == SameSite::None && !c.secure) {
            return false;
        }
        if from != From::SameSite && c.same_site != SameSite::None && !(matches!(from, From::OtherSiteLink | From::OtherSiteForm) && http) {
            return false;
        }
        // The names that promise something (4.1.3).
        let low = name.to_ascii_lowercase();
        let hidden = |v: &str| name.is_empty() && ["__secure-", "__host-", "__http-", "__host-http-"].iter().any(|p| v.to_ascii_lowercase().starts_with(p));
        let host_ok = c.secure && !domain_given && path_given.as_deref() == Some("/");
        if hidden(value)
            || (low.starts_with("__secure-") && !c.secure)
            || (low.starts_with("__host-") && !host_ok)
            || ((low.starts_with("__http-") || low.starts_with("__host-http-")) && !(c.secure && c.http_only && http))
        {
            return false;
        }
        // A page without https cannot hide a secure cookie.
        if !c.secure && !trusted {
            let covers = |o: &Cookie| o.secure && o.name == c.name && (domain_match(&o.domain, &c.domain) || domain_match(&c.domain, &o.domain)) && path_match(&c.path, &o.path);
            if self.cookies.iter().any(covers) {
                return false;
            }
        }
        if let Some(i) = self.cookies.iter().position(|o| o.name == c.name && o.domain == c.domain && o.host_only == c.host_only && o.path == c.path) {
            if self.cookies[i].http_only && !http {
                return false;
            }
            c.created = self.cookies[i].created;
            self.cookies.remove(i);
        }
        if c.expires.is_some_and(|e| e <= now) {
            return true;
        }
        self.cookies.push(c);
        self.trim_domain(&host, now);
        true
    }

    /// The oldest cookies of a site go first when it has too many.
    fn trim_domain(&mut self, host: &str, now: f64) {
        self.cookies.retain(|c| c.expires.is_none_or(|e| e > now));
        while self.cookies.iter().filter(|c| domain_match(host, &c.domain)).count() > PER_DOMAIN {
            let Some(i) = self.cookies.iter().enumerate().filter(|(_, c)| domain_match(host, &c.domain)).min_by_key(|(_, c)| (c.secure, c.created)).map(|x| x.0) else { return };
            self.cookies.remove(i);
        }
    }

    /// The `Cookie` header for a request (`http`), or `document.cookie`.
    pub fn get(&mut self, url: &Url, http: bool, from: From, now: f64) -> String {
        self.cookies.retain(|c| c.expires.is_none_or(|e| e > now));
        let Some(host) = &url.host else { return String::new() };
        let path = url.path_text();
        let trusted = matches!(url.scheme.as_str(), "https" | "wss") || host == "localhost" || host == "127.0.0.1";
        let mut l: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| {
                (if c.host_only { *host == c.domain } else { domain_match(host, &c.domain) })
                    && path_match(&path, &c.path)
                    && (trusted || !c.secure)
                    && (http || !c.http_only)
                    && match from {
                        From::SameSite => true,
                        From::OtherSiteLink => c.same_site != SameSite::Strict,
                        From::Nobody => false,
                        From::OtherSite | From::OtherSiteForm => c.same_site == SameSite::None,
                    }
            })
            .collect();
        l.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.created.cmp(&b.created)));
        l.iter().map(|c| if c.name.is_empty() { c.value.clone() } else { format!("{}={}", c.name, c.value) }).collect::<Vec<_>>().join("; ")
    }

    pub fn all(&self) -> &[Cookie] {
        &self.cookies
    }

    pub fn clear(&mut self) {
        self.cookies.clear();
    }

    /// `Clear-Site-Data: "cookies"`: all the cookies of the whole site (`a.exemplu.ro` and `b.exemplu.ro` are one).
    pub fn clear_site(&mut self, url: &str) {
        let Some(host) = Url::parse(url, None).and_then(|u| u.host) else { return };
        self.cookies.retain(|c| site(&c.domain) != site(&host));
    }
}

/// A date in an HTTP header, in milliseconds since the Unix epoch.
pub(crate) fn http_date(s: &str) -> Option<f64> {
    // The three forms of RFC 9110 5.6.7 are all read by the tolerant rules of cookies; a bare number is none of them.
    if s.bytes().filter(u8::is_ascii_alphabetic).count() < 3 { None } else { parse_date(s) }
}

/// The same, written: "Sun, 06 Nov 1994 08:49:37 GMT".
pub(crate) fn write_date(ms: f64) -> String {
    let secs = (ms / 1000.0) as i64;
    let (days, t) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    let (w, n) = (["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"], ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]);
    format!("{}, {d:02} {} {y:04} {:02}:{:02}:{:02} GMT", w[days.rem_euclid(7) as usize], n[(m - 1) as usize], t / 3600, t / 60 % 60, t % 60)
}

/// The date of `Expires` (5.1.1): very tolerant about the order and the separators.
fn parse_date(s: &str) -> Option<f64> {
    let delimiter = |c: char| matches!(c, '\t' | ' '..='/' | ';'..='@' | '['..='`' | '{'..='~');
    let (mut time, mut day, mut month, mut year) = (None, None, None, None);
    let number = |t: &str, min: usize, max: usize| {
        let n = t.bytes().take_while(u8::is_ascii_digit).count();
        (n >= min && n <= max).then(|| t[..n].parse::<i64>().ok()).flatten()
    };
    for t in s.split(delimiter).filter(|t| !t.is_empty()) {
        if time.is_none() {
            let p: Vec<&str> = t.splitn(3, ':').collect();
            if p.len() == 3 && p[0].len() <= 2 && p[1].len() <= 2 {
                if let (Some(h), Some(m), Some(x)) = (number(p[0], 1, 2), number(p[1], 1, 2), number(p[2], 1, 2)) {
                    time = Some((h, m, x));
                    continue;
                }
            }
        }
        if day.is_none() {
            if let Some(d) = number(t, 1, 2) {
                day = Some(d);
                continue;
            }
        }
        if month.is_none() {
            let m = t.get(..3).map(str::to_ascii_lowercase);
            if let Some(i) = m.and_then(|m| "janfebmaraprmayjunjulaugsepoctnovdec".find(&m).filter(|i| i % 3 == 0)) {
                month = Some(i as i64 / 3 + 1);
                continue;
            }
        }
        if year.is_none() {
            year = number(t, 2, 4);
        }
    }
    let ((h, m, x), d, mo, mut y) = (time?, day?, month?, year?);
    if (70..=99).contains(&y) {
        y += 1900;
    } else if (0..=69).contains(&y) {
        y += 2000;
    }
    if !(1..=31).contains(&d) || y < 1601 || h > 23 || m > 59 || x > 59 {
        return None;
    }
    // Days from 1 Jan 1970 (proleptic Gregorian calendar).
    let (yy, mm) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let days = yy * 365 + yy / 4 - yy / 100 + yy / 400 + (mm * 153 + 2) / 5 + d - 719_469;
    let last = [31, if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if d > last[mo as usize - 1] {
        return None;
    }
    Some(((days * 24 + h) * 3600 + m * 60 + x) as f64 * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s, None).unwrap()
    }

    #[test]
    fn who_gets_what() {
        let mut j = Jar::default();
        let a = url("https://cont.banca.ro/a/b");
        let put = |j: &mut Jar, t: &str, http| j.set(&a, t, http, From::SameSite, 0.0);
        assert!(put(&mut j, "x=1; Path=/; Domain=banca.ro", true));
        assert!(put(&mut j, "y=2; HttpOnly", true));
        assert!(put(&mut j, "z=3; Secure; SameSite=None; Path=/", true));
        assert!(!put(&mut j, "r=1; Domain=alta.ro", true));
        assert!(!put(&mut j, "r=1; Domain=ro", true));
        assert!(!put(&mut j, "r=1; SameSite=None", true));
        assert!(!put(&mut j, "y=5; Path=/a", false));
        assert!(!put(&mut j, "__Host-r=1; Secure", true));
        assert!(put(&mut j, "__Host-r=1; Secure; Path=/", true));
        assert_eq!(j.get(&a, true, From::SameSite, 0.0), "y=2; x=1; z=3; __Host-r=1");
        assert_eq!(j.get(&a, false, From::SameSite, 0.0), "x=1; z=3; __Host-r=1");
        assert_eq!(j.get(&a, true, From::OtherSite, 0.0), "z=3");
        assert_eq!(j.get(&url("http://www.banca.ro/"), true, From::SameSite, 0.0), "x=1");
        assert_eq!(j.get(&url("https://cont.banca.ro/ab"), true, From::SameSite, 0.0), "x=1; z=3; __Host-r=1");
    }

    #[test]
    fn time() {
        assert_eq!(parse_date("Sun, 06 Nov 1994 08:49:37 GMT"), Some(784_111_777_000.0));
        assert_eq!(parse_date("Sunday, 06-Nov-94 08:49:37 GMT"), Some(784_111_777_000.0));
        assert_eq!(parse_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0.0));
        assert_eq!(parse_date("29 Feb 2023 00:00:00"), None);
        for t in ["Sun, 06 Nov 1994 08:49:37 GMT", "Thu, 29 Feb 2024 23:59:59 GMT", "Thu, 01 Jan 1970 00:00:00 GMT"] {
            assert_eq!(write_date(parse_date(t).unwrap()), t);
        }
        let (mut j, u) = (Jar::default(), url("https://a.ro/"));
        j.set(&u, "a=1; Max-Age=10", true, From::SameSite, 0.0);
        j.set(&u, "b=1; Max-Age=10; Expires=Thu, 01 Jan 1970 00:00:00 GMT", true, From::SameSite, 0.0);
        assert_eq!(j.get(&u, true, From::SameSite, 9_999.0), "a=1; b=1");
        assert_eq!(j.get(&u, true, From::SameSite, 10_000.0), "");
    }
}
