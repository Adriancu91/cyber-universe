//! One HTTP request for the browsers (P6-53 /bin/web, P6-TUF-51 /bin/navigator): HTTPS through `http_client` (the
//! certificate checked), plain HTTP/1.0 here. Included with `#[path]` next to `http_client.rs`.

use crate::http_client;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::error_text;
use cyber_user::net::{TcpStream, parse_ip, resolve};

/// GET (or POST with a form body) over HTTPS (http_client) or plain HTTP (HTTP/1.0, read until the server closes).
pub fn get(url: &str, method: &str, body: &[u8], address: Option<&str>, accept: &str, max_body: usize) -> Result<http_client::Response, String> {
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
        let head = format!("Accept: {}\r\n{}", accept, form_head);
        return http_client::request("web", address, &host, port, method, &path, &head, body, max_body);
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
        "{} {} HTTP/1.0\r\nHost: {}\r\nUser-Agent: CyberUniverse-web\r\nAccept: {}\r\n{}{}Connection: close\r\n\r\n",
        method, path, host, accept, form_head, length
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
    Ok(http_client::Response { status, location, etag: None, content_type, disposition, body: raw })
}

