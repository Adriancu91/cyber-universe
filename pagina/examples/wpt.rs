//! The WPT runner of the bridge (the measure: `PROGRES.md`).
//!
//! `cargo run --release --example wpt -- <WPT copy> <folder or file> ...`
//!
//! Counts the files written with `testharness.js` (`.html`, `.htm`, `.xhtml`, `.xht`, `.xml`, `.svg` that load it, and
//! `.any.js` / `.window.js`); support files, reftests and crash tests are not counted. A file passes only if its
//! harness ends without an error and every test in it passes. Each file runs in its own process, so a crash or an
//! endless loop fails that file only. Time is virtual: when a page only waits, the clock jumps to its next timer.
//!
//! The failed files, with reasons, go to `/tmp/wpt-rezultate/picate.txt`.

use cyber_pagina::arbore::Arbore;
use cyber_pagina::{Limits, Page, Request, Resource, Response};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);
const HOST: &str = "web-platform.test:8000";
const REPORT: &str = "setup({output: false}); add_completion_callback(function (tests, status) { console.log('@@' + JSON.stringify([status.status, status.message || '', \
    tests.map(function (t) { return [t.name, t.status, t.message || '']; })])); });";

/// The vendor part of testdriver: real input, given to the page the way the browser's window will give it.
const VENDOR: &str = r#"
(function () {
  const I = window.__intrare, d = window.test_driver_internal;
  const tick = () => new Promise((r) => setTimeout(r, 16));
  const at = (x, y) => document.elementsFromPoint(x, y)[0] || document.documentElement;
  const codes = { '\uE007': 'Enter', '\uE006': 'Enter', '\uE004': 'Tab', '\uE003': 'Backspace', '\uE008': 'Shift', '\uE009': 'Control', '\uE00A': 'Alt', '\uE00C': 'Escape', '\uE012': 'ArrowLeft',
    '\uE013': 'ArrowUp', '\uE014': 'ArrowRight', '\uE015': 'ArrowDown', '\uE017': 'Delete', '\uE00D': ' ', '\uE03D': 'Meta' };
  const key = (type, c) => { const k = codes[c] || c; I.key(type, k, k.length === 1 ? (/[a-z]/i.test(k) ? 'Key' + k.toUpperCase() : k === ' ' ? 'Space' : '') : k); };
  d.in_automation = true;
  d.click = async (el) => { I.mouse('move', el, 1, 1, 0); I.mouse('down', el, 1, 1, 0); I.mouse('up', el, 1, 1, 0); await tick(); };
  d.send_keys = async (el, keys) => { el.focus(); for (const c of keys) { key('down', c); key('up', c); } await tick(); };
  d.delete_all_cookies = async () => { console.log('@!cookies'); await tick(); };
  d.action_sequence = async (sources) => {
    const n = Math.max(0, ...sources.map((s) => s.actions.length)), state = new Map();
    for (let i = 0; i < n; i++) {
      for (const s of sources) {
        const a = s.actions[i];
        if (!a || a.type === 'pause') continue;
        if (s.type === 'key') { key(a.type === 'keyDown' ? 'down' : 'up', a.value); continue; }
        const p = state.get(s.id) || { x: 0, y: 0, el: null, down: false };
        state.set(s.id, p);
        const touch = s.parameters && s.parameters.pointerType === 'touch';
        if (a.type === 'pointerMove' || a.type === 'scroll') {
          if (a.origin && typeof a.origin === 'object') { p.el = a.origin; p.x = a.x; p.y = a.y; } else if (a.origin === 'pointer') { p.x += a.x; p.y += a.y; } else { p.x = a.x; p.y = a.y; p.el = at(a.x, a.y); }
          if (a.type === 'scroll') I.wheel(p.el, p.x, p.y, a.deltaX, a.deltaY);
          else if (!touch) I.mouse('move', p.el, p.x, p.y, 0);
          else if (p.down) I.touch('move', p.el, p.x, p.y, 0);
        } else if (a.type === 'pointerDown') { p.down = true; if (touch) I.touch('start', p.el, p.x, p.y, 0); else I.mouse('down', p.el, p.x, p.y, a.button); }
        else if (a.type === 'pointerUp') { p.down = false; if (touch) I.touch('end', p.el, p.x, p.y, 0); else I.mouse('up', p.el, p.x, p.y, a.button); }
      }
      await tick();
    }
  };
  // No layout: the checks of "is it in view" cannot be made.
  window.test_driver.click = function (el) { return d.click(el); };
  window.test_driver.send_keys = function (el, keys) { return d.send_keys(el, keys); };
})();
"#;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
/// Milliseconds the virtual clock is ahead.
static AHEAD: AtomicU64 = AtomicU64::new(0);

fn now() -> f64 {
    let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    real + AHEAD.load(Ordering::Relaxed) as f64
}

const TYPES: &[(&str, &str)] = &[
    (".html", "text/html"), (".htm", "text/html"), (".xhtml", "application/xhtml+xml"), (".xht", "application/xhtml+xml"), (".xml", "application/xml"), (".svg", "image/svg+xml"),
    (".js", "text/javascript"), (".mjs", "text/javascript"), (".css", "text/css"), (".txt", "text/plain"), (".png", "image/png"), (".gif", "image/gif"), (".jpg", "image/jpeg"), (".bmp", "image/bmp"), (".json", "application/json"),
];

fn load(url: &str) -> Option<Resource> {
    let name = url.split(['?', '#']).next()?;
    // Like the WPT server: the type comes from the extension. Its Python scripts are not run.
    let content_type = TYPES.iter().find(|t| name.ends_with(t.0))?.1.to_string();
    Some(Resource { url: String::new(), content_type, body: load_text(url)? })
}

/// The files of the WPT copy, as its server gives them: the type from the extension, extra headers from
/// `<file>.headers`. The server's Python scripts (`.py`) are not run: they answer 404, so their tests fail.
fn exchange(r: &Request) -> Option<Response> {
    let reply = |status: u16, text: &str, headers: Vec<(String, String)>, body: Vec<u8>| Some(Response { status, status_text: text.into(), headers, body });
    let h = |k: &str, v: &str| (k.to_string(), v.to_string());
    if !r.url.split_once("://")?.1.split([':', '/']).next()?.ends_with("web-platform.test") {
        return None;
    }
    let path = r.url.split_once("://")?.1.split_once('/')?.1.split(['?', '#']).next()?;
    let file = ROOT.get()?.join(path);
    if path.ends_with(".py") || !file.is_file() {
        return reply(404, "Not Found", vec![h("Content-Type", "text/html")], b"404".to_vec());
    }
    let name = r.url.split(['?', '#']).next()?;
    let mut headers = vec![h("Content-Type", TYPES.iter().find(|t| name.ends_with(t.0)).map_or("application/octet-stream", |t| t.1))];
    if let Ok(extra) = std::fs::read_to_string(ROOT.get()?.join(format!("{path}.headers"))) {
        for (k, v) in extra.lines().filter_map(|l| l.split_once(':')) {
            headers.retain(|x| !x.0.eq_ignore_ascii_case(k));
            headers.push(h(k, v.trim()));
        }
    }
    let mut body = std::fs::read(&file).ok()?;
    if path.contains(".sub.") {
        body = substitute(path, String::from_utf8_lossy(&body).into_owned(), &r.url).into_bytes();
    }
    headers.push(h("Content-Length", &body.len().to_string()));
    reply(200, "OK", headers, if r.method == "HEAD" { Vec::new() } else { body })
}

/// Files with `.sub.` in their name are templates of the WPT server; these are the values its documents give.
fn substitute(path: &str, text: String, url: &str) -> String {
    if !path.contains(".sub.") {
        return text;
    }
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("{{") {
        let Some(e) = rest[i..].find("}}").map(|e| e + i) else { break };
        out.push_str(&rest[..i]);
        let key = rest[i + 2..e].trim();
        let query = url.split_once('?').map_or("", |q| q.1.split('#').next().unwrap_or(""));
        let value = match key {
            "host" | "domains[]" | "hosts[][]" | "location[hostname]" => "web-platform.test".to_string(),
            "location[host]" => HOST.into(),
            "location[server]" => format!("http://{HOST}"),
            "location[scheme]" => "http".into(),
            "location[port]" | "ports[http][0]" => "8000".into(),
            "ports[http][1]" => "8001".into(),
            "ports[https][0]" => "8443".into(),
            "ports[https][1]" => "8444".into(),
            "ports[ws][0]" => "8888".into(),
            "hosts[alt][]" => "not-web-platform.test".into(),
            _ => {
                if let Some(n) = key.strip_prefix("domains[").or_else(|| key.strip_prefix("hosts[][")).and_then(|k| k.strip_suffix(']')) {
                    format!("{n}.web-platform.test")
                } else if let Some(n) = key.strip_prefix("hosts[alt][").and_then(|k| k.strip_suffix(']')) {
                    format!("{n}.not-web-platform.test")
                } else if let Some(n) = key.strip_prefix("GET[").and_then(|k| k.strip_suffix(']')) {
                    query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == n).map_or(String::new(), |p| p.1.into())
                } else {
                    format!("{{{{{key}}}}}")
                }
            }
        };
        out.push_str(&value);
        rest = &rest[e + 2..];
    }
    out + rest
}

fn load_text(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let (host, path) = rest.split_at(rest.find('/')?);
    if !host.split(':').next()?.ends_with("web-platform.test") {
        return None;
    }
    let path = path.split(['?', '#']).next()?.trim_start_matches('/');
    // The WPT server gives this file under another name.
    let path = if path == "resources/WebIDLParser.js" { "resources/webidl2/lib/webidl2.js" } else { path };
    if path == "resources/testharnessreport.js" {
        return Some(REPORT.into());
    }
    if path == "resources/testdriver-vendor.js" {
        return Some(VENDOR.into());
    }
    let bytes = std::fs::read(ROOT.get()?.join(path)).ok()?;
    Some(substitute(path, String::from_utf8_lossy(&bytes).into_owned(), url))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: wpt <WPT copy> <folder or file> ...");
        std::process::exit(2);
    }
    let _ = ROOT.set(PathBuf::from(&args[0]));
    if args[1] == "--one" {
        let file = args[2].clone();
        let t = std::thread::Builder::new().stack_size(512 << 20).spawn(move || one(&file));
        let _ = t.map(|t| t.join());
        return;
    }
    let root = PathBuf::from(&args[0]);
    let mut tests = Vec::new();
    for a in &args[1..] {
        collect(&root, &root.join(a.trim_end_matches('/')), &mut tests);
    }
    tests.sort();
    tests.dedup();
    let results: Mutex<Vec<(String, Outcome)>> = Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    let exe = std::env::current_exe().expect("own path");
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                while let Some(t) = tests.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let o = run(&exe, &root, t);
                    results.lock().unwrap().push((t.clone(), o));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by(|a, b| a.0.cmp(&b.0));
    let passed = results.iter().filter(|r| r.1.ok).count();
    let (sp, st) = results.iter().fold((0, 0), |a, r| (a.0 + r.1.sub.0, a.1 + r.1.sub.1));
    let mut out = String::new();
    for (t, o) in results.iter().filter(|r| !r.1.ok) {
        out.push_str(&format!("{t}\t{}/{}\t{}\n", o.sub.0, o.sub.1, o.why));
    }
    let _ = std::fs::create_dir_all("/tmp/wpt-rezultate");
    let _ = std::fs::write("/tmp/wpt-rezultate/picate.txt", out);
    let mut dirs: Vec<String> = results.iter().map(|r| r.0.rsplit_once('/').map_or("", |d| d.0).to_string()).collect();
    dirs.dedup();
    if dirs.len() > 1 {
        for d in dirs {
            let here: Vec<_> = results.iter().filter(|r| r.0.rsplit_once('/').map_or("", |d| d.0) == d).collect();
            let ok = here.iter().filter(|r| r.1.ok).count();
            println!("  {d:<44} {ok:>4} / {}", here.len());
        }
    }
    let crashes = results.iter().filter(|r| r.1.crash).count();
    println!("WPT {:<24} {passed} / {} = {:.1} %   (inner tests {sp} / {st}, crashes {crashes})", args[1..].join(" "), results.len(), 100.0 * passed as f64 / results.len().max(1) as f64);
}

struct Outcome {
    ok: bool,
    sub: (usize, usize),
    why: String,
    crash: bool,
}

fn collect(root: &Path, p: &Path, out: &mut Vec<String>) {
    if p.is_dir() {
        if matches!(p.file_name().and_then(|n| n.to_str()), Some("support" | "resources" | "crashtests")) {
            return;
        }
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for e in rd.flatten() {
            collect(root, &e.path(), out);
        }
        return;
    }
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.contains("-crash.") || name.contains("-manual.") {
        return;
    }
    let js = name.ends_with(".any.js") || name.ends_with(".window.js");
    let page = [".html", ".htm", ".xhtml", ".xht", ".xml", ".svg"].iter().any(|e| name.ends_with(e))
        && std::fs::read(p).is_ok_and(|b| String::from_utf8_lossy(&b).contains("testharness.js"));
    if js || page {
        out.push(p.strip_prefix(root).unwrap_or(p).to_string_lossy().into_owned());
    }
}

/// Runs one file in a process of its own.
fn run(exe: &Path, root: &Path, t: &str) -> Outcome {
    let fail = |why: &str, crash| Outcome { ok: false, sub: (0, 0), why: why.into(), crash };
    let child = Command::new(exe).arg(root).arg("--one").arg(t).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return fail("process", true) };
    let stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || std::io::read_to_string(stdout).unwrap_or_default());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            _ if start.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            _ => std::thread::sleep(Duration::from_millis(3)),
        }
    };
    let text = reader.join().unwrap_or_default();
    let Some(status) = status else { return fail("time exceeded", false) };
    if !status.success() {
        return fail("crash", true);
    }
    let Some(r) = text.lines().find(|l| l.starts_with("RESULT\t")) else {
        return fail(&format!("no result; {}", text.lines().take(3).collect::<Vec<_>>().join(" | ")), false);
    };
    let f: Vec<&str> = r.splitn(5, '\t').collect();
    let sub = (f[2].parse().unwrap_or(0), f[3].parse().unwrap_or(0));
    Outcome { ok: f[1] == "ok", sub, why: f.get(4).unwrap_or(&"").to_string(), crash: false }
}

fn one(t: &str) {
    let root = ROOT.get().expect("root");
    let text = substitute(t, String::from_utf8_lossy(&std::fs::read(root.join(t)).unwrap_or_default()).into_owned(), "");
    let scheme = if t.contains(".https.") { "https" } else { "http" };
    let mut xml = [".xhtml", ".xht", ".xml", ".svg"].iter().any(|e| t.ends_with(e));
    let page_text = if t.ends_with(".js") {
        xml = false;
        let mut h = String::from("<!doctype html><meta charset=utf-8><title></title>");
        if t.ends_with(".any.js") {
            // The wrapper the WPT server writes around these files.
            h.push_str("<script>self.GLOBAL = { isWindow: () => true, isWorker: () => false, isShadowRealm: () => false };</script>");
        }
        h.push_str("<script src=/resources/testharness.js></script><script src=/resources/testharnessreport.js></script><div id=log></div>");
        for m in text.lines().take_while(|l| l.starts_with("//") || l.is_empty()) {
            if let Some(s) = m.strip_prefix("// META: script=") {
                h.push_str(&format!("<script src=\"{}\"></script>", s.trim()));
            }
        }
        h + &format!("<script src=\"/{t}\"></script>")
    } else {
        text
    };
    let mut tree = Arbore::new(!xml);
    tree.world.url = format!("{scheme}://{HOST}/{}", t.replace(".any.js", ".any.html").replace(".window.js", ".window.html"));
    tree.world.now_ms = Some(now);
    tree.world.load = Some(load);
    // Like over a network: scripts and frames arrive one by one, while the page goes on.
    tree.world.loads = Some(Vec::new());
    tree.world.exchange = Some(exchange);
    if xml { tree.open_xml(&page_text) } else { tree.open(&page_text) }
    let limits = Limits { max_steps: 4_000_000_000, max_memory_bytes: 1 << 30, ..Limits::default() };
    let mut page = match Page::new(tree, limits) {
        Ok(p) => p,
        Err(e) => return println!("prelude: {e:?}"),
    };
    page.enable_test_input();
    page.load();
    let verbose = std::env::var("V").is_ok();
    let start = Instant::now();
    loop {
        let lines: Vec<String> = page.page_mut().world.lines.drain(..).collect();
        for l in lines {
            match l.strip_prefix("@@") {
                Some(r) => return result(r, verbose),
                None if l == "@!cookies" => page.page_mut().world.cookies.clear(),
                None => println!("{l}"),
            }
        }
        if start.elapsed() > TIMEOUT {
            return println!("time");
        }
        let loads = page.page_mut().world.loads.as_mut().map(|l| l.drain(..).collect::<Vec<_>>()).unwrap_or_default();
        if !loads.is_empty() {
            for (id, url) in loads {
                page.loaded(id, load(&url));
            }
            continue;
        }
        let waiting: Vec<Request> = page.page_mut().world.requests.drain(..).collect();
        if !waiting.is_empty() {
            for r in waiting {
                page.response(r.id, exchange(&r).ok_or_else(|| "no such host".to_string()));
            }
            continue;
        }
        match page.next_timer() {
            None => return println!("the page has nothing more to do"),
            Some(ms) => {
                AHEAD.fetch_add(ms.ceil() as u64, Ordering::Relaxed);
                page.run_timer();
            }
        }
    }
}

/// `[status, message, [[name, status, message], …]]`, written by `REPORT`.
fn result(json: &str, verbose: bool) {
    let mut p = Json { s: json.chars().collect(), i: 0 };
    let Some(J::List(top)) = p.value() else { return println!("bad report") };
    let status = top.first().map_or(1.0, J::num);
    let message = top.get(1).map_or("", J::text).to_string();
    let empty = Vec::new();
    let tests = match top.get(2) {
        Some(J::List(l)) => l,
        _ => &empty,
    };
    let mut passed = 0;
    let mut why = if status == 0.0 { String::new() } else { format!("harness {status}: {message} ") };
    for t in tests {
        let J::List(t) = t else { continue };
        let ok = t.get(1).map_or(1.0, J::num) == 0.0;
        passed += ok as usize;
        let (name, msg) = (t.first().map_or("", J::text), t.get(2).map_or("", J::text));
        if !ok && why.len() < 600 {
            why.push_str(&format!("[{name}: {msg}] "));
        }
        if verbose {
            println!("{} {name} {msg}", if ok { "ok  " } else { "FAIL" });
        }
    }
    let ok = status == 0.0 && passed == tests.len() && !tests.is_empty();
    let why: String = why.replace(['\n', '\t'], " ").chars().take(700).collect();
    println!("RESULT\t{}\t{passed}\t{}\t{why}", if ok { "ok" } else { "fail" }, tests.len());
}

enum J {
    Num(f64),
    Text(String),
    List(Vec<J>),
}

impl J {
    fn num(&self) -> f64 {
        if let J::Num(n) = self { *n } else { 1.0 }
    }
    fn text(&self) -> &str {
        if let J::Text(t) = self { t } else { "" }
    }
}

struct Json {
    s: Vec<char>,
    i: usize,
}

impl Json {
    fn value(&mut self) -> Option<J> {
        match *self.s.get(self.i)? {
            '[' => {
                self.i += 1;
                let mut l = Vec::new();
                loop {
                    match *self.s.get(self.i)? {
                        ']' => {
                            self.i += 1;
                            return Some(J::List(l));
                        }
                        ',' => self.i += 1,
                        _ => l.push(self.value()?),
                    }
                }
            }
            '"' => {
                self.i += 1;
                let mut t = String::new();
                loop {
                    let c = *self.s.get(self.i)?;
                    self.i += 1;
                    match c {
                        '"' => return Some(J::Text(t)),
                        '\\' => {
                            let e = *self.s.get(self.i)?;
                            self.i += 1;
                            t.push(match e {
                                'n' => '\n',
                                't' => '\t',
                                'u' => {
                                    let h: String = self.s.get(self.i..self.i + 4)?.iter().collect();
                                    self.i += 4;
                                    u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}')
                                }
                                e => e,
                            });
                        }
                        c => t.push(c),
                    }
                }
            }
            _ => {
                let start = self.i;
                while self.s.get(self.i).is_some_and(|c| !",]".contains(*c)) {
                    self.i += 1;
                }
                self.s[start..self.i].iter().collect::<String>().parse().ok().map(J::Num)
            }
        }
    }
}
