//! One HTTP request for the browsers (P6-53 /bin/web, P6-TUF-51 /bin/navigator): HTTPS through `http_client` (the
//! certificate checked), plain HTTP/1.0 here. Included with `#[path]` next to `http_client.rs` and `cache_http.rs`,
//! with the decoders of `pagina/src` (`comprimare`, `brotli`, `zstd`) at the program's root.
//! P6-TUF-125: compressed answers (`Content-Encoding`: gzip, deflate, br, zstd; RFC 9110 §8.4) and, when the program
//! turns it on (`use_cache`), the HTTP cache of `cache_http` for GET.

use crate::cache_http::{Cache, Look};
use crate::http_client;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::{error_text, println};
use cyber_user::net::{TcpStream, parse_ip, resolve};

static mut CACHE: Option<Cache> = None;
static mut LOG: bool = false;

/// Turns on the cache (at most `max` bytes of answers) and the "retea:" lines that say what it did.
pub fn use_cache(max: usize, log: bool) {
    // SAFETY: programs have one thread.
    unsafe {
        *core::ptr::addr_of_mut!(CACHE) = Some(Cache::new(max));
        *core::ptr::addr_of_mut!(LOG) = log;
    }
}

fn cache() -> Option<&'static mut Cache> {
    // SAFETY: programs have one thread, and no caller keeps the reference past one request.
    unsafe { (*core::ptr::addr_of_mut!(CACHE)).as_mut() }
}

fn log() -> bool {
    // SAFETY: as above.
    unsafe { *core::ptr::addr_of!(LOG) }
}

fn uptime_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

const ENCODINGS: &str = "Accept-Encoding: gzip, deflate, br, zstd\r\n";

/// Undoes `Content-Encoding` (the codings in the order they were applied, so undone from the last one).
pub fn decode(headers: &[(String, String)], mut body: Vec<u8>, max: usize) -> Result<Vec<u8>, String> {
    let Some(list) = crate::cache_http::find(headers, "content-encoding") else { return Ok(body) };
    for coding in list.rsplit(',').map(|c| c.trim().to_ascii_lowercase()) {
        body = match coding.as_str() {
            "" | "identity" => body,
            "gzip" | "x-gzip" => unpack(crate::comprimare::Inflate::new(crate::comprimare::Form::Gzip), &body, max, &coding)?,
            // RFC 9110 §8.4.1.2 says zlib; some old servers send raw DEFLATE, which every browser also accepts.
            "deflate" => {
                let zlib = body.len() >= 2 && body[0] & 0x0f == 8 && (u16::from(body[0]) << 8 | u16::from(body[1])) % 31 == 0;
                let form = if zlib { crate::comprimare::Form::Zlib } else { crate::comprimare::Form::Raw };
                unpack(crate::comprimare::Inflate::new(form), &body, max, &coding)?
            }
            "br" => unpack(crate::brotli::Unbrotli::new(), &body, max, &coding)?,
            "zstd" => unpack(crate::zstd::Unzstd::new(), &body, max, &coding)?,
            other => return Err(format!("raspuns codat altfel decat stiu ({})", other)),
        };
    }
    Ok(body)
}

/// The three decoders have the same shape: `add` gives what a piece brings (about 1 MB at most, `more` set when there is
/// more to take) and whether the data is good so far; `ended` once the end mark came.
trait Unpack {
    fn add(&mut self, data: &[u8]) -> (Vec<u8>, bool);
    fn more(&self) -> bool;
    fn ended(&self) -> bool;
}
impl Unpack for crate::comprimare::Inflate {
    fn add(&mut self, d: &[u8]) -> (Vec<u8>, bool) {
        crate::comprimare::Inflate::add(self, d)
    }
    fn more(&self) -> bool {
        self.more
    }
    fn ended(&self) -> bool {
        crate::comprimare::Inflate::ended(self)
    }
}
impl Unpack for crate::brotli::Unbrotli {
    fn add(&mut self, d: &[u8]) -> (Vec<u8>, bool) {
        crate::brotli::Unbrotli::add(self, d)
    }
    fn more(&self) -> bool {
        self.more
    }
    fn ended(&self) -> bool {
        crate::brotli::Unbrotli::ended(self)
    }
}
impl Unpack for crate::zstd::Unzstd {
    fn add(&mut self, d: &[u8]) -> (Vec<u8>, bool) {
        crate::zstd::Unzstd::add(self, d)
    }
    fn more(&self) -> bool {
        self.more
    }
    fn ended(&self) -> bool {
        crate::zstd::Unzstd::ended(self)
    }
}

fn unpack(mut u: impl Unpack, body: &[u8], max: usize, name: &str) -> Result<Vec<u8>, String> {
    let (mut out, mut good) = u.add(body);
    while good && u.more() {
        if out.len() > max {
            return Err(format!("raspuns {} prea mare despachetat (peste {} KiB)", name, max >> 10));
        }
        let (piece, g) = u.add(&[]);
        out.extend_from_slice(&piece);
        good = g;
    }
    if !good || !u.ended() {
        return Err(format!("raspuns {} stricat", name));
    }
    if out.len() > max {
        return Err(format!("raspuns {} prea mare despachetat (peste {} KiB)", name, max >> 10));
    }
    Ok(out)
}

fn copy(s: &crate::cache_http::Stored) -> http_client::Response {
    let h = |n: &str| s.header(n).map(String::from);
    http_client::Response {
        status: s.status,
        location: h("location"),
        etag: h("etag"),
        content_type: h("content-type"),
        disposition: h("content-disposition"),
        headers: s.headers.clone(),
        body: s.body.clone(),
    }
}

/// GET (or POST with a form body) over HTTPS (http_client) or plain HTTP (HTTP/1.0, read until the server closes),
/// through the cache when it is on and the answer decoded.
pub fn get(url: &str, method: &str, body: &[u8], address: Option<&str>, accept: &str, max_body: usize) -> Result<http_client::Response, String> {
    fetch(url, method, body, address, accept, max_body, false)
}

/// `reload`: the user asked for the page again, so the cache is only used after the server says it did not change.
pub fn fetch(url: &str, method: &str, body: &[u8], address: Option<&str>, accept: &str, max_body: usize, reload: bool) -> Result<http_client::Response, String> {
    let now = uptime_ms();
    let mut cond = String::new();
    if method == "GET"
        && let Some(c) = cache()
    {
        match c.look(url, now, reload) {
            Look::Fresh(s) => {
                if log() {
                    println!("retea: din cache, fara retea: {}", url);
                }
                return Ok(copy(s));
            }
            Look::Check(h) => cond = h,
            Look::Miss => {}
        }
    } else if let Some(c) = cache() {
        // RFC 9111 §4.4: an unsafe method makes what was kept for the address stale.
        c.forget(url);
    }
    let mut r = request(url, method, body, address, accept, &cond, max_body)?;
    if let Some(c) = cache() {
        if r.status == 304 && !cond.is_empty() {
            if let Some(s) = c.refresh(url, &r.headers, uptime_ms()) {
                if log() {
                    println!("retea: neschimbat (304), din cache: {}", url);
                }
                return Ok(copy(s));
            }
        }
    }
    let size = r.body.len();
    let coding = crate::cache_http::find(&r.headers, "content-encoding").map(String::from);
    r.body = decode(&r.headers, core::mem::take(&mut r.body), max_body)?;
    if let Some(cd) = coding.filter(|c| !c.eq_ignore_ascii_case("identity")) {
        if log() {
            println!("retea: {} despachetat: {} -> {} octeti ({})", cd, size, r.body.len(), url);
        }
        // What is kept is the decoded body.
        r.headers.retain(|(k, _)| k != "content-encoding" && k != "content-length");
    }
    if method == "GET"
        && let Some(c) = cache()
        && c.store(url, r.status, &r.headers, &r.body, uptime_ms())
        && log()
    {
        println!("retea: pastrat in cache: {}", url);
    }
    Ok(r)
}

/// The TLS connection as the pipe under HTTP/2.
struct TlsPipe<'a, 'b> {
    io: &'a mut cyber_user::https::Tcp,
    tls: &'a mut cyber_tls::Tls<'b>,
}

impl crate::h2::Pipe for TlsPipe<'_, '_> {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.tls.send(self.io, data).map_err(|e| format!("trimitere: {:?}", e))
    }
    fn recv(&mut self, out: &mut [u8]) -> Result<usize, String> {
        match self.tls.recv(self.io, out) {
            Ok(n) => Ok(n),
            Err(cyber_tls::Error::Io) => Ok(0),
            Err(e) => Err(format!("primire: {:?}", e)),
        }
    }
}

fn request(url: &str, method: &str, body: &[u8], address: Option<&str>, accept: &str, cond: &str, max_body: usize) -> Result<http_client::Response, String> {
    // P6-369: no control characters in the address (a CR / LF there would add lines to the request); a space is sent
    // as %20, like other browsers do.
    if url.chars().any(|c| c.is_control()) {
        return Err(String::from("adresa contine caractere nepermise"));
    }
    let spaced = url.replace(' ', "%20");
    let url = spaced.as_str();
    let form_head = if method == "POST" { "Content-Type: application/x-www-form-urlencoded\r\n" } else { "" };
    if url.starts_with("https://") {
        let (host, port, path) = http_client::split_url(url).ok_or("adresa de neinteles")?;
        let head = format!("Accept: {}\r\n{}{}{}", accept, ENCODINGS, cond, form_head);
        // P6-TUF-125: HTTP/2 when the server chooses it (ALPN), else HTTP/1.1 on the same connection.
        let Some((mut io, mut tls)) = cyber_user::https::open_alpn("web", &host, port, address, http_client::tls_buf(), &[b"h2", b"http/1.1"]) else {
            return Err(format!("nu m-am putut conecta la {}", host));
        };
        if log() && tls.version == 0x0303 {
            println!("retea: TLS 1.2 cu {}:{} (serverul nu stie TLS 1.3)", host, port);
        }
        if tls.alpn() != b"h2" {
            return http_client::request_on("web", &mut io, &mut tls, &host, method, &path, &head, body, max_body);
        }
        let authority = if port == 443 { host.clone() } else { format!("{}:{}", host, port) };
        let mut fields = crate::h2::header_lines(&head);
        fields.push((String::from("user-agent"), String::from("CyberUniverse-web")));
        let answer = {
            let mut pipe = TlsPipe { io: &mut io, tls: &mut tls };
            crate::h2::exchange(&mut pipe, method, &authority, &path, &fields, body, max_body)
        };
        let _ = tls.close(&mut io);
        let a = answer?;
        if log() {
            println!("retea: HTTP/2 {} cu {} ({} octeti)", a.status, authority, a.body.len());
        }
        let h = |n: &str| crate::cache_http::find(&a.headers, n).map(String::from);
        return Ok(http_client::Response {
            status: a.status,
            location: h("location"),
            etag: h("etag"),
            content_type: h("content-type"),
            disposition: h("content-disposition"),
            headers: a.headers.clone(),
            body: a.body,
        });
    }
    let rest = url.strip_prefix("http://").ok_or("doar adrese https:// si http://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "port invalid")?),
        None => (authority, 80),
    };
    let ip = match address {
        Some(a) => parse_ip(a).ok_or("adresa IP invalida")?,
        None => resolve(host).map_err(|e| format!("{}: {}", host, error_text(e)))?,
    };
    let mut conn = TcpStream::connect(ip, port, 5000).map_err(|e| format!("{}:{}: {}", host, port, error_text(e)))?;
    let length = if method == "POST" { format!("Content-Length: {}\r\n", body.len()) } else { String::new() };
    let req = format!(
        "{} {} HTTP/1.0\r\nHost: {}\r\nUser-Agent: CyberUniverse-web\r\nAccept: {}\r\n{}{}{}{}Connection: close\r\n\r\n",
        method, path, host, accept, ENCODINGS, cond, form_head, length
    );
    conn.write_all(req.as_bytes()).map_err(|e| format!("trimitere: {}", error_text(e)))?;
    if !body.is_empty() {
        conn.write_all(body).map_err(|e| format!("trimitere: {}", error_text(e)))?;
    }
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match conn.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e) => return Err(format!("primire: {}", error_text(e))),
        }
        if raw.len() > max_body + 64 * 1024 {
            return Err(format!("raspuns prea mare (peste {} KiB)", max_body >> 10));
        }
    }
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("raspuns HTTP de neinteles")?;
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).ok_or("raspuns HTTP fara cod")?;
    let header = |name: &str| {
        head.split("\r\n").skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    let (location, content_type, disposition) = (header("location"), header("content-type"), header("content-disposition"));
    raw.drain(..end + 4);
    let headers = http_client::header_list(&head);
    Ok(http_client::Response { status, location, etag: None, content_type, disposition, headers, body: raw })
}

