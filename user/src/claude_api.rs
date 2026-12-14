//! The Claude API client shared by /bin/claude (P6-04) and /bin/claude-app (P6-05): configuration, the key, the
//! request (Messages API, JSON over HTTPS) and the answer. Included with `#[path]` by programs that have a heap.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_json::Value;
use cyber_tls::MIN_BUFFER;
use cyber_user::println;

const API_VERSION: &str = "2023-06-01";
/// The largest answer we keep (the program's heap is 1 MiB).
const MAX_ANSWER: usize = 512 * 1024;

static mut TLS_BUF: [u8; MIN_BUFFER] = [0; MIN_BUFFER];

pub struct Config {
    pub model: String,
    pub max_tokens: i64,
    /// P6-469 (PLAN-OS 4.4, cost on screen): $ per million tokens, in thousandths (`pret_intrare`, `pret_iesire` in
    /// /etc/claude.conf); the defaults are the careful ones of the on-board agent (Opus prices: never shown too low).
    pub price_in: u64,
    pub price_out: u64,
    pub host: String,
    pub port: u16,
    pub address: Option<String>,
    pub key: String,
}

pub fn read_file(path: &str, max: usize) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 || out.len() >= max {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    Some(out)
}

pub fn config() -> Config {
    let mut c = Config {
        model: "claude-sonnet-5-5".to_string(),
        max_tokens: 1024,
        price_in: 15_000,
        price_out: 75_000,
        host: "api.anthropic.com".to_string(),
        port: 443,
        address: None,
        key: "/usb/claude.key".to_string(),
    };
    let Some(text) = read_file("/etc/claude.conf", 4096) else { return c };
    for line in core::str::from_utf8(&text).unwrap_or("").lines() {
        let line = line.trim();
        let Some((name, value)) = line.split_once('=') else { continue };
        let (name, value) = (name.trim(), value.trim().to_string());
        if line.starts_with('#') || value.is_empty() {
            continue;
        }
        match name {
            "model" => c.model = value,
            "max_tokens" => c.max_tokens = value.parse().unwrap_or(c.max_tokens),
            "host" => c.host = value,
            "port" => c.port = value.parse().unwrap_or(c.port),
            "address" => c.address = Some(value),
            "key" => c.key = value,
            "pret_intrare" => c.price_in = thousandths(&value).unwrap_or(c.price_in),
            "pret_iesire" => c.price_out = thousandths(&value).unwrap_or(c.price_out),
            _ => println!("claude: /etc/claude.conf: nume necunoscut: {}", name),
        }
    }
    c
}

/// "3" or "0.8" or "3.75" -> thousandths (3000, 800, 3750).
fn thousandths(v: &str) -> Option<u64> {
    let (int, frac) = v.split_once('.').unwrap_or((v, ""));
    if frac.len() > 3 || int.is_empty() && frac.is_empty() || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut f: u64 = if frac.is_empty() { 0 } else { frac.parse().ok()? };
    for _ in frac.len()..3 {
        f *= 10;
    }
    Some(int.parse::<u64>().unwrap_or(0) * 1000 + f)
}

#[allow(dead_code)] // used by /bin/claude-app
/// What one answer cost: (micro-dollars, input tokens with the cache ones, output tokens), from its `usage` — a cache
/// write at 1.25 x the input price, a cache read at 0.1 x (Anthropic's rule, as the on-board agent counts it).
pub fn cost(c: &Config, answer: &Value) -> (u64, u64, u64) {
    let u = answer.get("usage");
    let n = |k: &str| u.and_then(|u| u.get(k)).and_then(Value::as_i64).unwrap_or(0).max(0) as u64;
    let (input, output) = (n("input_tokens"), n("output_tokens"));
    let (written, read) = (n("cache_creation_input_tokens"), n("cache_read_input_tokens"));
    let milli = input * c.price_in + (written * c.price_in * 5).div_ceil(4) + (read * c.price_in).div_ceil(10) + output * c.price_out;
    (milli.div_ceil(1000), input + written + read, output)
}

#[allow(dead_code)] // used by /bin/claude-app
/// Micro-dollars as "0.0123 $".
pub fn dollars(micro: u64) -> String {
    alloc::format!("{}.{:04} $", micro / 1_000_000, (micro % 1_000_000).div_ceil(100).min(9999))
}

/// Removes HTTP/1.1 chunked framing (RFC 9112 §7.1): size in hex, CRLF, data, CRLF … until a size of 0.
fn dechunk(mut body: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let eol = body.windows(2).position(|w| w == b"\r\n")?;
        let line = core::str::from_utf8(&body[..eol]).ok()?;
        let size = usize::from_str_radix(line.split(';').next()?.trim(), 16).ok()?;
        body = &body[eol + 2..];
        if size == 0 {
            return Some(out);
        }
        if body.len() < size + 2 {
            return None;
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

/// Splits an HTTP response into (status code, body), undoing chunked transfer encoding.
fn http_response(raw: &[u8]) -> Option<(u16, Vec<u8>)> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = core::str::from_utf8(&raw[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let chunked = lines.any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    let body = &raw[end + 4..];
    Some((status, if chunked { dechunk(body)? } else { body.to_vec() }))
}

/// The API key from the key file, or why there is none. The key is never printed.
pub fn key(c: &Config) -> Result<String, String> {
    // P6-23: the key file is visible only to a program that asks for it; given up right after reading, so nothing
    // this program does later (its file tools included) can read it again.
    let _ = cyber_user::rights::ask_secret(&c.key);
    let read = read_file(&c.key, 512);
    let _ = cyber_user::rights::drop_secrets();
    let key = match read {
        Some(k) => String::from_utf8(k).unwrap_or_default().trim().to_string(),
        None => String::new(),
    };
    if key.is_empty() || key.contains(['\r', '\n']) {
        return Err(alloc::format!("nu am gasit cheia API (un singur rand in {})", c.key));
    }
    Ok(key)
}

/// Sends the conversation (`(role, text)` pairs, "user" / "assistant", ending with "user") and returns Claude's
/// answer, or a message saying what went wrong (in Romanian, for the screen).
#[allow(dead_code)] // used by /bin/claude, not by the chat window
pub fn ask(c: &Config, key: &str, messages: &[(&str, &str)]) -> Result<String, String> {
    let list: Vec<Value> =
        messages.iter().map(|(role, text)| Value::object([("role", Value::str(role)), ("content", Value::str(text))])).collect();
    Ok(text_of(&send(c, key, &list, None)?))
}

/// The text blocks of an answer, joined.
pub fn text_of(answer: &Value) -> String {
    let mut out = String::new();
    for part in answer.get("content").and_then(Value::as_array).unwrap_or(&[]) {
        if part.get("type").and_then(Value::as_str) == Some("text") {
            out.push_str(part.get("text").and_then(Value::as_str).unwrap_or(""));
        }
    }
    out
}

/// Sends the messages exactly as given (objects with "role" and "content", which may be text or a list of blocks:
/// text, tool_use, tool_result) and, when `tools` is given, the tools Claude may ask for. Returns the whole answer
/// (its "content" list and "stop_reason"), or a message saying what went wrong.
pub fn send(c: &Config, key: &str, messages: &[Value], tools: Option<&Value>) -> Result<Value, String> {
    send_with(c, key, None, messages, tools)
}

/// P6-209: `{"type": "ephemeral"}` (the 5-minute prompt cache).
fn ephemeral() -> Value {
    Value::object([("type", Value::str("ephemeral"))])
}

/// `send` with a system prompt (P6-203: the on-board agent says who it is and what it may do).
pub fn send_with(c: &Config, key: &str, system: Option<&str>, messages: &[Value], tools: Option<&Value>) -> Result<Value, String> {
    let mut fields = alloc::vec![
        (String::from("model"), Value::str(&c.model)),
        (String::from("max_tokens"), Value::int(c.max_tokens)),
    ];
    // P6-209 (C-166, centre note 25 Nov 14:30: "cache = 0"): prompt caching — a cache breakpoint on the system prompt,
    // on the last tool and on the last block of the last message, so each round of a question re-reads what came before
    // from the cache (read at 1/10 of the input price) instead of paying it again.
    if let Some(sys) = system {
        let block = Value::object([("type", Value::str("text")), ("text", Value::str(sys)), ("cache_control", ephemeral())]);
        fields.push((String::from("system"), Value::Array(alloc::vec![block])));
    }
    let mut messages = messages.to_vec();
    if let Some(Value::Object(last)) = messages.last_mut() {
        if let Some((_, content)) = last.iter_mut().find(|(k, _)| k == "content") {
            match content {
                Value::String(t) => {
                    let text = core::mem::take(t);
                    *content = Value::Array(alloc::vec![Value::object([("type", Value::str("text")), ("text", Value::String(text)), ("cache_control", ephemeral())])]);
                }
                Value::Array(blocks) => {
                    if let Some(Value::Object(b)) = blocks.last_mut() {
                        b.push((String::from("cache_control"), ephemeral()));
                    }
                }
                _ => {}
            }
        }
    }
    fields.push((String::from("messages"), Value::Array(messages)));
    if let Some(t) = tools {
        let mut t = t.clone();
        if let Value::Array(list) = &mut t {
            if let Some(Value::Object(last)) = list.last_mut() {
                last.push((String::from("cache_control"), ephemeral()));
            }
        }
        fields.push((String::from("tools"), t));
    }
    let body = Value::Object(fields).to_string();

    // SAFETY: the program has one thread and uses this buffer for one request at a time.
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(TLS_BUF) };
    let Some((mut io, mut tls)) = cyber_user::https::open("claude", &c.host, c.port, c.address.as_deref(), buf) else {
        return Err("nu m-am putut conecta (detalii mai sus)".to_string());
    };
    let length = body.len().to_string();
    let request = [
        "POST /v1/messages HTTP/1.1\r\nHost: ",
        &c.host,
        "\r\nx-api-key: ",
        key,
        "\r\nanthropic-version: ",
        API_VERSION,
        "\r\ncontent-type: application/json\r\ncontent-length: ",
        &length,
        "\r\nUser-Agent: CyberUniverse\r\nConnection: close\r\n\r\n",
        &body,
    ]
    .concat();
    drop(body);
    if let Err(e) = tls.send(&mut io, request.as_bytes()) {
        return Err(alloc::format!("trimitere: {:?}", e));
    }
    drop(request);
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match tls.recv(&mut io, &mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(cyber_tls::Error::Io) => break, // closed without close_notify
            Err(e) => return Err(alloc::format!("primire: {:?}", e)),
        }
        if raw.len() > MAX_ANSWER {
            return Err(alloc::format!("raspunsul e prea mare (peste {} KiB)", MAX_ANSWER / 1024));
        }
    }
    let _ = tls.close(&mut io);

    let Some((status, body)) = http_response(&raw) else {
        return Err(alloc::format!("raspuns HTTP de neinteles ({} octeti)", raw.len()));
    };
    drop(raw);
    let json = core::str::from_utf8(&body).ok().and_then(|t| cyber_json::parse(t).ok());
    let message = json.as_ref().and_then(|j| j.get("error")).and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or("");
    match status {
        200 => {}
        401 => return Err("cheia API e gresita sau a expirat (401)".to_string()),
        429 => return Err("prea multe cereri sau limita de cheltuieli atinsa (429), incearca mai tarziu".to_string()),
        529 => return Err("serviciul e supraincarcat acum (529), incearca mai tarziu".to_string()),
        s => return Err(alloc::format!("eroare {}: {}", s, message)),
    }
    match json {
        Some(j) if j.get("content").and_then(Value::as_array).is_some() => Ok(j),
        _ => Err("raspuns fara continut".to_string()),
    }
}
