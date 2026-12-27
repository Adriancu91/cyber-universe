//! The WPT runner of the bridge (the measure: `PROGRES.md`).
//!
//! `cargo run --release --example wpt -- <WPT copy> <folder or file> ...`
//!
//! Counts the files written with `testharness.js` (`.html`, `.htm`, `.xhtml`, `.xht`, `.xml`, `.svg` that load it, and
//! `.any.js` / `.window.js`); support files, reftests and crash tests are not counted. A file passes only if its
//! harness ends without an error and every test in it passes. Each file runs in its own process, so a crash or an
//! endless loop fails that file only. Time is virtual: when a page only waits, the clock jumps to its next timer.
//!
//! With the WPT server started on this machine (`tools/SERVER_WPT.md`), `SERVER=1` takes everything from it: the pages,
//! the scripts and the answers of its Python programs. While an answer is on its way the clock is the real one.
//!
//! The failed files, with reasons, go to `/tmp/wpt-rezultate/picate.txt` (`OUT=…` = another folder).

#[path = "comun/inflate.rs"]
mod inflate;
#[path = "comun/png.rs"]
mod png;
#[path = "comun/litere.rs"]
mod litere;
#[path = "comun/retea.rs"]
mod retea;
#[path = "comun/fire_ws.rs"]
mod fire_ws;

use cyber_pagina::arbore::{Arbore, Wire};
use cyber_pagina::cache::{Cache, Found};
use cyber_pagina::cookies::{From as Source, Jar};
use cyber_pagina::url::Url;
use cyber_pagina::{Limits, Page, Request, Resource, Response};
use retea::{Ask, Event};
use std::collections::HashMap;
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);
/// How long a file may take: always `TIMEOUT` for the measure; `LONG=1` gives it three minutes, only to see what is wrong with it.
fn limit() -> Duration {
    if std::env::var_os("LONG").is_some() { TIMEOUT * 9 } else { TIMEOUT }
}
const HOST: &str = "web-platform.test:8000";
/// (Frames and windows of a test may load the harness too: only the page itself reports.)
const REPORT: &str = "setup({output: false}); add_completion_callback(function (tests, status) { if (self.document && (self !== top || opener)) return; console.log('@@' + JSON.stringify([status.status, status.message || '', \
    tests.map(function (t) { return [t.name, t.status, t.message || '']; })])); });";

/// The vendor part of testdriver: real input, given to the page the way the browser's window will give it.
const VENDOR: &str = r#"
(function () {
  const I = window.__intrare, d = window.test_driver_internal;
  const tick = () => new Promise((r) => setTimeout(r, 16));
  // (A real driver is another program: nothing happens inside the call.)
  const soon = () => new Promise((r) => setTimeout(r, 0));
  const at = (x, y) => I.at(x, y) || document.documentElement;
  // Where an element is, in the coordinates of the page's own window: the middle of what is seen of it (WebDriver, "in-view center point").
  const spot = (el, dx, dy) => {
    const b = el.getClientRects?.()[0], v = el.ownerDocument.defaultView;
    if (!b || !v || (b.width === 0 && b.height === 0)) return { x: dx || 1, y: dy || 1, el };
    const l = Math.max(0, b.left), r = Math.min(v.innerWidth, b.right), t = Math.max(0, b.top), m = Math.min(v.innerHeight, b.bottom);
    if (r < l || m < t) return { x: dx || 1, y: dy || 1, el };
    let x = Math.floor((l + r) / 2) + dx, y = Math.floor((t + m) / 2) + dy;
    const hit = el.ownerDocument.elementFromPoint(x, y), in_ = x >= b.left && x < b.right && y >= b.top && y < b.bottom;
    let to = hit && (!in_ || el.contains(hit)) ? hit : el;
    try { for (let w = v; w !== window && w.frameElement; w = w.parent) { const f = w.frameElement, q = f.getBoundingClientRect(); x += q.left + f.clientLeft; y += q.top + f.clientTop; } } catch { /* a frame of another site */ }
    // (In a frame, a shadow tree or the map of a picture: what is seen there.)
    const deep = at(x, y); if (deep !== to && I.inside(el, deep)) to = deep;
    return { x, y, el: to };
  };
  const codes = { '\uE007': 'Enter', '\uE006': 'Enter', '\uE004': 'Tab', '\uE003': 'Backspace', '\uE010': 'End', '\uE011': 'Home', '\uE00E': 'PageUp', '\uE00F': 'PageDown', '\uE008': 'Shift', '\uE009': 'Control', '\uE00A': 'Alt', '\uE00C': 'Escape', '\uE012': 'ArrowLeft',
    '\uE013': 'ArrowUp', '\uE014': 'ArrowRight', '\uE015': 'ArrowDown', '\uE017': 'Delete', '\uE00D': ' ', '\uE03D': 'Meta', '\uE050': 'Shift', '\uE051': 'Control', '\uE052': 'Alt', '\uE053': 'Meta' };
  // (With Shift held a letter is a big one, as on a keyboard.)
  let shift = false;
  const key = (type, c) => { let k = codes[c] || c; if (k === 'Shift') shift = type === 'down'; else if (shift && /^[a-z]$/.test(k)) k = k.toUpperCase(); I.key(type, k, k.length === 1 ? (/[a-z]/i.test(k) ? 'Key' + k.toUpperCase() : k === ' ' ? 'Space' : '') : k); };
  d.in_automation = true;
  d.click = async (el) => { await soon(); const p = spot(el, 0, 0); I.mouse('move', p.el, p.x, p.y, 0); I.mouse('down', p.el, p.x, p.y, 0); I.mouse('up', p.el, p.x, p.y, 0); await tick(); };
  d.send_keys = async (el, keys) => { await soon();
    // (WebDriver: for a field of files, the paths of the files that the user chooses.)
    if (el.localName === 'input' && el.type === 'file') {
      const list = [];
      for (const path of keys.split('\n')) { console.log('@!read ' + path); await tick(); list.push(new File([Uint8Array.fromBase64(window.__read)], path.split('/').pop())); }
      I.files(el, list); await tick(); return;
    }
    const fresh = el.ownerDocument.activeElement !== el; el.focus();
    // (WebDriver: what is written goes after what is there.)
    if (fresh && el.isContentEditable) el.ownerDocument.getSelection().selectAllChildren(el), el.ownerDocument.getSelection().collapseToEnd();
    if (fresh && /^(input|textarea)$/.test(el.localName)) { try { if (el.selectionStart !== null) el.setSelectionRange(el.value.length, el.value.length); } catch { /* not a field of text */ } }
    // (WebDriver: a key like Shift stays down until the end of the text.)
    const kept = [];
    for (const c of keys) { key('down', c); if ('\uE008\uE009\uE00A\uE03D'.includes(c)) kept.push(c); else key('up', c); }
    for (const c of kept) key('up', c);
    await tick(); };
  d.get_computed_role = async (el) => I.heard(el).role;
  d.get_computed_label = async (el) => I.heard(el).label;
  d.get_accessibility_properties_for_element = async (el) => I.heard(el);
  d.get_accessibility_properties_for_accessibility_node = async (id) => I.heard(id);
  d.minimize_window = async () => { console.log('@!visible 0'); await tick(); return { x: 0, y: 0, width: 800, height: 600 }; };
  d.set_window_rect = async () => { console.log('@!visible 1'); await tick(); };
  d.delete_all_cookies = async () => { console.log('@!cookies'); await tick(); };
  d.set_permission = async (p) => { console.log(`@!permission ${p.descriptor.name} ${p.state}`); await tick(); };
  // (A part of WebDriver BiDi: the place of the user and what he allows.)
  d.bidi ??= {};
  d.set_storage_access = async (origin, embedding, state) => { console.log(`@!cookiesapart ${state === true || state === 'blocked' ? 1 : 0}`); await tick(); };
  d.get_fedcm_dialog_type = async () => I.account('kind');
  d.get_fedcm_dialog_title = async () => I.account('title');
  d.get_fedcm_account_list = async () => I.account('list');
  d.select_fedcm_account = async (i) => { I.account('account', i); };
  d.cancel_fedcm_dialog = async () => { I.account('cancel'); };
  d.click_fedcm_dialog_button = async (b) => { I.account(b === 'ConfirmIdpLoginContinue' ? 'enter' : b === 'ErrorMoreDetails' ? 'more' : 'cancel', 0); };
  d.set_fedcm_delay_enabled = async (on) => { I.account('delay', on); };
  d.reset_fedcm_cooldown = async () => { I.account('rest'); };
  d.bidi.permissions = { set_permission: (p) => d.set_permission(p) };
  d.bidi.emulation = { set_geolocation_override: async (p) => { const c = p.coordinates; console.log('@!place ' + (c ? [c.latitude, c.longitude, c.accuracy ?? 1, c.altitude, c.altitudeAccuracy, c.heading, c.speed].map((x) => x ?? 'NaN').join(' ') : p.error ? 'nu' : '')); await tick(); } };
  d.get_all_cookies = async () => { console.log('@!jar'); await tick(); return window.__jar; };
  d.get_named_cookie = async (name) => (await d.get_all_cookies()).find((c) => c.name === name) ?? null;
  // (The tree of the runner says yes to every site.)
  d.set_rph_registration_mode = async () => {};
  d.add_virtual_authenticator = async (o) => I.keys.add(o);
  d.remove_virtual_authenticator = async (id) => I.keys.remove(id);
  d.add_credential = async (id, c) => I.keys.put(id, c);
  d.get_credentials = async (id) => I.keys.list(id);
  d.remove_credential = async (id, key) => I.keys.drop(id, key);
  d.remove_all_credentials = async (id) => I.keys.clear(id);
  d.set_user_verified = async (id, uv) => I.keys.verified(id, uv);
  d.generate_test_report = async (message, w) => { I.report(w || window, message); };
  const again = (p) => { if (!p.el || p.hit === undefined) return; const now = at(p.x, p.y); if (now === p.hit) return; p.hit = p.el = now; I.mouse('stay', now, p.x, p.y, 0); };
  d.action_sequence = async (sources) => {
    await soon();
    // (Each list of actions is a new gesture: a new wheel transaction.)
    I.wheelDone();
    // (A pointer stays where the last actions have left it.)
    const n = Math.max(0, ...sources.map((s) => s.actions.length)), state = (d.places ??= new Map());
    // (Their numbers grow from one list of actions to the next: the first pointer is the first pointer.)
    const key_ = new Map(); sources.forEach((s) => { const k = s.type + (s.parameters?.pointerType ?? ''); let i = 0; while ([...key_.values()].includes(k + i)) i++; key_.set(s.id, k + i); });
    for (let i = 0; i < n; i++) {
      let wait = 0;
      for (const s of sources) {
        const a = s.actions[i];
        if (!a || a.type === 'pause') { if (a?.duration > wait) wait = a.duration; continue; }
        if (s.type === 'key') { key(a.type === 'keyDown' ? 'down' : 'up', a.value); continue; }
        const p = state.get(key_.get(s.id)) || { x: 0, y: 0, el: null, around: [], down: false, num: +/\d+$/.exec(key_.get(s.id))[0] };
        state.set(key_.get(s.id), p);
        // (What was under it has left the page: what was around it is there now.)
        if (p.el && !p.el.isConnected) p.el = p.around.find((x) => x.isConnected) || document.documentElement;
        const touch = s.parameters && s.parameters.pointerType === 'touch';
        I.pen(s.parameters?.pointerType === 'pen' ? [-1, 0, 0] : null);
        // (The page may have changed under it: a browser asks again what is there.)
        if ((a.type === 'pointerDown' || a.type === 'pointerUp') && !touch) again(p);
        if (a.type === 'pointerMove' || a.type === 'scroll') {
          if (a.origin && typeof a.origin === 'object') Object.assign(p, spot(a.origin, a.x, a.y)); else if (a.origin === 'pointer') { p.x += a.x; p.y += a.y; } else { p.x = a.x; p.y = a.y; p.el = at(a.x, a.y); }
          p.hit = at(p.x, p.y);
          if (!d.looks) { d.looks = () => { for (const q of state.values()) if (!q.touch) again(q); }; console.log('@!pointer'); }
          p.touch = touch;
          p.around = []; for (let x = p.el; x; x = x.assignedSlot || x.parentNode || x.host) if (x.nodeType === 1) p.around.push(x);
          if (a.type === 'scroll') I.wheel(p.el, p.x, p.y, a.deltaX, a.deltaY);
          else if (!touch) I.mouse('move', p.el, p.x, p.y, 0);
          else if (p.down) I.touch('move', p.el, p.x, p.y, p.num);
        } else if (a.type === 'pointerDown') { p.down = true; if (touch) I.touch('start', p.el, p.x, p.y, p.num); else I.mouse('down', p.el, p.x, p.y, a.button); }
        else if (a.type === 'pointerUp') { p.down = false; if (touch) I.touch('end', p.el, p.x, p.y, p.num); else I.mouse('up', p.el, p.x, p.y, a.button); }
      }
      // A browser looks again at what is under a pointer that stands still.
      for (const s of sources) { const p = state.get(key_.get(s.id)); if (p && p.el && s.parameters?.pointerType !== 'touch') again(p); }
      for (const [id, p] of state) if (sources.some((s) => key_.get(s.id) === id) && p.el && !p.el.isConnected && !sources.some((s) => key_.get(s.id) === id && s.parameters?.pointerType === 'touch')) { p.el = p.around.find((x) => x.isConnected) || document.documentElement; I.mouse('stay', p.el, p.x, p.y, 0); }
      if (wait > 16) await new Promise((r) => setTimeout(r, wait)); else await tick();
    }
  };
  // No layout: the checks of "is it in view" cannot be made.
  window.test_driver.click = function (el) { return d.click(el); };
  window.test_driver.send_keys = function (el, keys) { return d.send_keys(el, keys); };
})();
"#;

static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// The `.ttf` / `.otf` files right in `fonts/` of the WPT copy, in the order of their names.
fn computer_fonts() -> Vec<Vec<u8>> {
    static FONTS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut l: Vec<PathBuf> = std::fs::read_dir(ROOT.get().map_or_else(|| PathBuf::from("."), |r| r.join("fonts"))).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        l.retain(|p| p.extension().is_some_and(|e| e == "ttf" || e == "otf"));
        l.sort();
        // (One font for each PostScript name, as on a computer: `ahem-visible-zwnj.otf` says it is Ahem too.)
        let mut seen = std::collections::HashSet::new();
        l.iter().filter_map(|p| std::fs::read(p).ok()).filter(|b| cyber_pagina::fonturi::names(b).iter().all(|n| seen.insert(n.postscript.clone()))).collect()
    }).clone()
}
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

/// `CADRU=1` (with the server): the test is shown in a frame of a page of the same site. Not the measure: only to see what works alone and
/// does not in a frame, where sites put their sign-in and their payments.
fn framed() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CADRU").is_some())
}

/// Everything comes from the WPT server.
fn server() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SERVER").is_some())
}

/// The cookies of this run (one process = one test). Never held during an exchange.
static JAR: Mutex<Option<Jar>> = Mutex::new(None);

static ALONE: Mutex<()> = Mutex::new(());

/// What this run remembers of the answers.
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with_cache<T>(f: impl FnOnce(&mut Cache) -> T) -> T {
    f(CACHE.lock().unwrap().get_or_insert_with(Cache::default))
}

/// An exchange under way.
struct Going {
    line: Option<TcpStream>,
    request: Request,
    /// Nobody waits for it: only the memory is refreshed.
    silent: bool,
    asked: Vec<(String, String)>,
    sent: f64,
    answer: Response,
    /// A 304 to a question of ours: the page gets what we had.
    again: bool,
}

fn with_jar(f: &mut dyn FnMut(&mut Jar)) {
    f(JAR.lock().unwrap().get_or_insert_with(Jar::default));
}

fn cookie_header(url: &str, from: Source) -> Option<(String, String)> {
    let u = Url::parse(url, None)?;
    let mut c = String::new();
    with_jar(&mut |jar| c = jar.get(&u, true, from, now()));
    // The jar keeps text; a header is made of bytes.
    (!c.is_empty()).then(|| ("Cookie".to_string(), c.bytes().map(|b| b as char).collect()))
}

fn keep_cookies(url: &str, headers: &[(String, String)], from: Source) {
    let Some(u) = Url::parse(url, None) else { return };
    for (_, v) in headers.iter().filter(|h| h.0.eq_ignore_ascii_case("set-cookie")) {
        let bytes: Vec<u8> = v.chars().map(|c| c as u32 as u8).collect();
        with_jar(&mut |jar| { jar.set(&u, &String::from_utf8_lossy(&bytes), true, from, now()); });
    }
}

/// A cookie as WebDriver shows it.
fn jar_entry(c: &cyber_pagina::cookies::Cookie) -> String {
    use cyber_pagina::cookies::SameSite;
    let same = match c.same_site {
        SameSite::Strict => "Strict",
        SameSite::None => "None",
        SameSite::Lax | SameSite::Default => "Lax",
    };
    let expiry = c.expires.map_or(String::new(), |e| format!(", expiry: {}", (e / 1000.0) as u64));
    format!("{{ name: {:?}, value: {:?}, domain: {:?}, path: {:?}, secure: {}, httpOnly: {}, sameSite: {same:?}{expiry} }}", c.name, c.value, c.domain, c.path, c.secure, c.http_only)
}

const LANGUAGE: (&str, &str) = ("Accept-Language", "en-US,en;q=0.5");

/// A whole GET from the server, redirects followed: a page, a script, a frame.
fn fetch_file(url: &str) -> Option<(String, retea::Answer)> {
    let mut url = url.to_string();
    for _ in 0..20 {
        let mut headers = vec![("Accept".to_string(), "*/*".to_string()), (LANGUAGE.0.into(), LANGUAGE.1.into()), ("Accept-Encoding".into(), "gzip, deflate, br, zstd".into())];
        headers.extend(cookie_header(&url, Source::SameSite));
        let a = retea::whole(&Ask { method: "GET".into(), url: url.clone(), headers, body: None }).ok()?;
        keep_cookies(&url, &a.headers, Source::SameSite);
        let next = a.headers.iter().find(|h| h.0.eq_ignore_ascii_case("location")).filter(|_| matches!(a.status, 301 | 302 | 303 | 307 | 308));
        match next {
            Some((_, l)) => {
                let hash = url.split_once('#').map(|h| h.1.to_string());
                url = Url::parse(l, Some(&Url::parse(&url, None)?))?.href();
                if let Some(h) = hash.filter(|_| !url.contains('#')) {
                    url = format!("{url}#{h}");
                }
            }
            None => return Some((url, a)),
        }
    }
    None
}

/// Files of the WPT copy that the server would give unchanged; and the two that are ours.
fn from_disk(url: &str) -> Option<Resource> {
    let path = url.split_once("://")?.1.split_once('/')?.1;
    matches!(path, "resources/testharness.js" | "resources/testdriver.js" | "resources/testharnessreport.js" | "resources/testdriver-vendor.js")
        .then(|| Some(Resource { url: String::new(), content_type: "text/javascript".into(), body: load_text(url)? }))?
}

fn server_load(url: &str) -> Option<Resource> {
    if let Some(r) = from_disk(url) {
        return Some(r);
    }
    let (last, a) = fetch_file(url)?;
    let content_type = a.headers.iter().find(|h| h.0.eq_ignore_ascii_case("content-type")).map_or(String::new(), |h| h.1.split(';').next().unwrap_or("").trim().to_ascii_lowercase());
    if !(200..300).contains(&a.status) && content_type != "text/html" || matches!(a.status, 204 | 205) {
        return None;
    }
    Some(Resource { url: last, content_type, body: String::from_utf8_lossy(&a.body).into_owned() })
}

fn load(url: &str) -> Option<Resource> {
    if server() {
        return server_load(url);
    }
    let name = url.split(['?', '#']).next()?;
    // Like the WPT server: the type comes from the extension. Its Python scripts are not run.
    let content_type = TYPES.iter().find(|t| name.ends_with(t.0))?.1.to_string();
    Some(Resource { url: String::new(), content_type, body: load_text(url)? })
}

/// The files of the WPT copy, as its server gives them: the type from the extension, extra headers from
/// `<file>.headers`. The server's Python scripts (`.py`) are not run: they answer 404, so their tests fail.
fn exchange(r: &Request) -> Option<Response> {
    if server() {
        let asked = match with_cache(|c| c.look(r, now())) {
            Found::Here { answer, .. } => return Some(answer),
            Found::Ask(more) => more,
            Found::Nothing => return None,
        };
        let sent = now();
        let a = retea::whole(&ask(r, &asked)).ok()?;
        if r.cookies {
            keep_cookies(&r.url, &a.headers, r.from);
        }
        let a = Response { status: a.status, status_text: a.text, headers: a.headers, body: a.body };
        return Some(with_cache(|c| c.came(r, &asked, &a, sent, now())).unwrap_or(a));
    }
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

/// The request as it goes on the wire: what the page engine adds to the bridge's request.
fn ask(r: &Request, asked: &[(String, String)]) -> Ask {
    let mut headers = r.headers.clone();
    headers.extend(asked.iter().cloned());
    let mut add = |k: &str, v: &str| {
        if !headers.iter().any(|h| h.0.eq_ignore_ascii_case(k)) {
            headers.push((k.into(), v.into()));
        }
    };
    add("Accept", "*/*");
    add(LANGUAGE.0, LANGUAGE.1);
    add("User-Agent", "Mozilla/5.0 CyberUniverse");
    // A part of a compressed file could not be read.
    add("Accept-Encoding", if r.headers.iter().any(|h| h.0.eq_ignore_ascii_case("range")) { "identity" } else { "gzip, deflate, br, zstd" });
    if r.cookies {
        headers.extend(cookie_header(&r.url, r.from));
    }
    Ask { method: r.method.clone(), url: r.url.clone(), headers, body: r.body.clone() }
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
        return Some(if framed() { REPORT.replace("(self !== top || opener)", "(self === top || self.frameElement?.id !== '__cadru')").into() } else { REPORT.into() });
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
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()) * if server() { 2 } else { 1 };
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                while let Some(t) = tests.get(next.fetch_add(1, Ordering::SeqCst)) {
                    // (The FedCM tests tell the server what it has to say to the next one who asks: one at a time.)
                    let _alone = t.starts_with("fedcm/").then(|| ALONE.lock());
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
    let folder = std::env::var("OUT").unwrap_or_else(|_| "/tmp/wpt-rezultate".into());
    let _ = std::fs::create_dir_all(&folder);
    let _ = std::fs::write(format!("{folder}/picate.txt"), out);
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

/// Runs one file. With `VARIANTS=1`, once for each address that it asks for (`<meta name=variant>`): it passes only if it passes
/// with all of them. (Without it, as always: once, without any.)
fn run(exe: &Path, root: &Path, t: &str) -> Outcome {
    let variants = if std::env::var_os("VARIANTS").is_some() { variants(&String::from_utf8_lossy(&std::fs::read(root.join(t)).unwrap_or_default())) } else { Vec::new() };
    if variants.is_empty() {
        return run_once(exe, root, t, "");
    }
    let mut all = Outcome { ok: true, sub: (0, 0), why: String::new(), crash: false };
    for v in variants {
        let o = run_once(exe, root, t, &v);
        all.sub = (all.sub.0 + o.sub.0, all.sub.1 + o.sub.1);
        all.crash |= o.crash;
        if !o.ok {
            all.ok = false;
            all.why.push_str(&format!("{{{v}}} {} ", o.why));
        }
    }
    all
}
fn variants(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in text.lines() {
        if let Some(v) = l.strip_prefix("// META: variant=") {
            out.push(v.trim().to_string());
        }
    }
    let mut rest = text;
    while let Some(i) = rest.find("<meta ") {
        rest = &rest[i + 6..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if ["name=\"variant\"", "name='variant'", "name=variant"].iter().any(|n| tag.contains(n)) && let Some(c) = tag.find("content=") {
            let v = tag[c + 8..].trim_end_matches('/').trim();
            out.push(match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").to_string(),
                _ => v.split_whitespace().next().unwrap_or("").to_string(),
            });
        }
    }
    out
}

/// In a process of its own.
fn run_once(exe: &Path, root: &Path, t: &str, variant: &str) -> Outcome {
    let fail = |why: &str, crash| Outcome { ok: false, sub: (0, 0), why: why.into(), crash };
    let child = Command::new(exe).arg(root).arg("--one").arg(t).env("VARIANT", variant).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return fail("process", true) };
    let stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || std::io::read_to_string(stdout).unwrap_or_default());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            _ if start.elapsed() > limit() => {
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
    let address = format!("{scheme}://{}/{}", if scheme == "https" && server() { "web-platform.test:8443" } else { HOST }, t.replace(".any.js", ".any.html").replace(".window.js", ".window.html"));
    let address = address + &std::env::var("VARIANT").unwrap_or_default();
    let mut headers = Vec::new();
    let mut encoding = "UTF-8";
    let began = now();
    let page_text = if server() {
        match fetch_file(&address) {
            Some((_, a)) if a.status == 200 => {
                headers = a.headers;
                let kind = headers.iter().find(|h| h.0.eq_ignore_ascii_case("content-type")).map_or("", |h| h.1.as_str()).to_ascii_lowercase();
                let charset = kind.split_once("charset=").map_or("", |c| c.1.split(';').next().unwrap_or("").trim().trim_matches('"'));
                let (text, name) = cyber_pagina::encoding::file_text(&a.body, charset, !xml, "");
                encoding = name;
                text
            }
            _ => return println!("the server does not give this page"),
        }
    } else {
        page_text
    };
    let (mut xml, mut page_text, mut headers, mut encoding, mut address) = (xml, page_text, headers, encoding, address);
    if framed() {
        page_text = format!("<!doctype html><title></title><body style='margin:0'><iframe id=__cadru src='{address}' style='border:0;width:800px;height:600px'></iframe>");
        (xml, headers, encoding) = (false, Vec::new(), "UTF-8");
        address = format!("{scheme}://{}/common/blank.html", if scheme == "https" { "web-platform.test:8443" } else { HOST });
    }
    let mut tree = Arbore::new(!xml);
    tree.world.url = address;
    tree.world.now_ms = Some(now);
    tree.world.touch = true;
    tree.world.passkeys = true;
    tree.world.accounts = true;
    tree.world.voices = vec![cyber_pagina::Voice { uri: "proba".into(), name: "Proba".into(), lang: "en-US".into() }];
    tree.world.jar = Some(with_jar);
    tree.world.tabs = Some(Vec::new());
    tree.world.all = server();
    // `FILME=noi`: a page engine without decoders of its own (only what the bridge plays).
    tree.world.no_films = std::env::var("FILME").is_ok_and(|v| v == "noi");
    tree.world.services = server();
    // (`PROGRES.md` says how many tests pass only because of this.)
    tree.world.decode = Some(png::decode);
    // A disk in memory, so that the pickers of File System Access are there.
    tree.world.disk = Some(Default::default());
    // The fonts of "the computer" (Local Font Access): those at the top of `fonts/`, as on the machines where WPT is run
    // (Ahem among them); and an eyedropper that nobody uses (it stays open until the page closes it).
    tree.world.local_fonts = Some(computer_fonts());
    tree.world.eyedropper = true;
    tree.world.letters = Some(cyber_pagina::arbore::Letters { add: litere::add, drop: litere::drop, shape: litere::shape });
    tree.world.styled = std::env::var_os("NOSTYLE").is_none();
    // (The same: `NOLAYOUT=1` measures without it.)
    // (The window that the WPT programs open.)
    tree.world.view = Some((800.0, 600.0));
    tree.world.laid = tree.world.styled && std::env::var_os("NOLAYOUT").is_none();
    tree.world.headers = headers;
    tree.world.encoding = encoding.into();
    tree.world.began = Some(began);
    tree.world.wires = server().then(Vec::new);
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
    let (tx, rx) = mpsc::channel::<Event>();
    let mut open: HashMap<u32, Going> = HashMap::new();
    let mut silent = u32::MAX;
    let mut loads_open = 0;
    let mut reading: Vec<(u32, f64)> = Vec::new();
    let mut lines_open: HashMap<u32, (fire_ws::Line, Source)> = HashMap::new();
    let mut froms: HashMap<String, Source> = HashMap::new();
    let (mut drawn, mut paint_at) = (None, None);
    let mut pointer = false;
    loop {
        let lines: Vec<String> = page.page_mut().world.lines.drain(..).collect();
        for l in lines {
            match l.strip_prefix("@@") {
                Some(r) => return result(r, verbose),
                None if l == "@!jar" => {
                    let mut list = String::new();
                    with_jar(&mut |j| list = j.all().iter().map(jar_entry).collect::<Vec<_>>().join(","));
                    let _ = page.run_script(&format!("window.__jar = [{list}];"), "");
                }
                // (WebDriver works on the window in front: a popup that minimizes itself is the one hidden.)
                None if l.starts_with("@!visible ") => page.visible(u32::MAX, l.ends_with('1')),
                None if l.starts_with("@!read ") => {
                    let bytes = std::fs::read(&l[7..]).unwrap_or_default();
                    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                    let _ = page.run_script(&format!("window.__read = Uint8Array.fromHex('{hex}').toBase64();"), "");
                }
                None if l.starts_with("@!cookiesapart ") => page.page_mut().world.apart = l.ends_with('1'),
                // (From now on the page is looked at again under the pointer after each frame.)
                None if l == "@!pointer" => pointer = true,
                None if l == "@!cookies" => with_jar(&mut |j| j.clear()),
                None if l.starts_with("@!permission ") => {
                    let mut w = l.split(' ').skip(1);
                    if let (Some(name), Some(state)) = (w.next(), w.next()) {
                        page.page_mut().world.permissions.insert(name.into(), ["denied", "prompt", "granted"].iter().position(|x| *x == state).unwrap_or(0) as u8);
                        page.permissions_changed();
                    }
                }
                None if l.starts_with("@!place") => {
                    let x: Vec<f64> = l.split(' ').skip(1).filter_map(|x| x.parse().ok()).collect();
                    page.page_mut().world.place = match x[..] {
                        [latitude, longitude, accuracy, altitude, altitude_accuracy, heading, speed] => cyber_pagina::Whereabouts::At(cyber_pagina::Place { latitude, longitude, accuracy, altitude, altitude_accuracy, heading, speed, time: f64::NAN }),
                        _ if l.ends_with("nu") => cyber_pagina::Whereabouts::Unknown,
                        _ => cyber_pagina::Whereabouts::Later,
                    };
                    page.place_changed();
                }
                None => println!("{l}"),
            }
        }
        if start.elapsed() > limit() {
            return println!("time");
        }
        let loads = page.page_mut().world.loads.as_mut().map(|l| l.drain(..).collect::<Vec<_>>()).unwrap_or_default();
        if !loads.is_empty() {
            for (id, url) in loads {
                if !server() || from_disk(&url).is_some() {
                    page.loaded(id, load(&url));
                    continue;
                }
                loads_open += 1;
                let tx = tx.clone();
                std::thread::spawn(move || tx.send(Event::Loaded(id, load(&url))));
            }
            continue;
        }
        for id in page.page_mut().world.cancelled.drain(..) {
            // An answer without a body, or a redirect: it comes to its end by itself, and is remembered.
            if let Some(o) = open.get_mut(&id).filter(|o| matches!(o.answer.status, 204 | 301..=308)) {
                o.silent = true;
            } else if let Some(Going { line: Some(s), .. }) = open.remove(&id) {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
        // A file to keep (`<a download>`): it is asked for, as the browser around the page would do, and thrown away.
        let kept: Vec<Request> = if server() { page.page_mut().world.navigations.extract_if(.., |n| n.download.is_some()).filter(|n| n.url.starts_with("http")).map(|n| {
            silent -= 1;
            let mut headers = n.headers;
            if !n.referrer.is_empty() {
                headers.push(("Referer".to_string(), n.referrer));
            }
            Request { id: silent, method: "GET".into(), url: n.url, headers, cookies: true, from: n.from, ..Request::default() }
        }).collect() } else { Vec::new() };
        for r in kept {
            let asked = r.headers.clone();
            let line = retea::start(r.id, ask(&r, &asked), tx.clone());
            open.insert(r.id, Going { line, request: r, silent: true, asked, sent: now(), answer: Response::default(), again: false });
        }
        let wires: Vec<Wire> = page.page_mut().world.wires.as_mut().map(|w| w.drain(..).collect()).unwrap_or_default();
        for w in wires {
            match w {
                Wire::Open { id, url, protocols, origin, from } => {
                    let mut headers = vec![("Origin".to_string(), origin), ("User-Agent".into(), "Mozilla/5.0 CyberUniverse".into())];
                    headers.extend(cookie_header(&url, from));
                    froms.insert(url.clone(), from);
                    if let Some(l) = fire_ws::open(id, url, protocols, headers, tx.clone()) {
                        lines_open.insert(id, (l, from));
                    }
                }
                Wire::Send { id, data, binary } => {
                    if let Some(l) = lines_open.get_mut(&id) {
                        l.0.send(&data, binary);
                    }
                }
                Wire::Close { id, code, reason } => {
                    if let Some(l) = lines_open.get_mut(&id) {
                        l.0.close(code, &reason);
                    }
                }
            }
        }
        for (url, cookies, cache) in page.page_mut().world.cleared.drain(..) {
            if cookies {
                with_jar(&mut |j| j.clear_site(&url));
            }
            if let Some(partition) = cache {
                with_cache(|c| c.clear_site(&url, &partition));
            }
        }
        // (A voice that reads short texts in no time.)
        for (id, text) in std::mem::take(&mut page.page_mut().world.said).into_iter().filter(|s| s.0 != 0) {
            page.said(id, "start", 0, 0);
            reading.push((id, now() + if text.len() > 20 { 500.0 } else { 0.0 }));
        }
        let at = now();
        for (id, _) in reading.extract_if(.., |r| r.1 <= at).collect::<Vec<_>>() {
            page.said(id, "end", 0, 0);
        }
        let waiting: Vec<Request> = page.page_mut().world.requests.drain(..).collect();
        if !waiting.is_empty() {
            for r in waiting {
                if let Some(f) = from_disk(&r.url).filter(|_| server()) {
                    let headers = vec![("Content-Type".to_string(), f.content_type), ("Access-Control-Allow-Origin".to_string(), "*".to_string())];
                    page.response(r.id, Ok(Response { status: 200, status_text: "OK".into(), headers, body: f.body.into_bytes() }));
                } else if server() {
                    let (asked, quietly) = match with_cache(|c| c.look(&r, now())) {
                        Found::Here { answer, refresh } => {
                            page.response(r.id, Ok(answer));
                            match refresh {
                                Some(more) => (more, true),
                                None => continue,
                            }
                        }
                        Found::Nothing => {
                            page.response(r.id, Err("nothing is kept for it".into()));
                            continue;
                        }
                        Found::Ask(more) => (more, false),
                    };
                    let mut id = r.id;
                    if quietly {
                        silent -= 1;
                        id = silent;
                    }
                    let line = retea::start(id, ask(&r, &asked), tx.clone());
                    open.insert(id, Going { line, request: r, silent: quietly, asked, sent: now(), answer: Response::default(), again: false });
                } else {
                    page.response(r.id, exchange(&r).ok_or_else(|| "no such host".to_string()));
                }
            }
            continue;
        }
        // There is no screen here: the page counts as drawn with the first frame after it has changed and may be shown.
        let quiet = open.is_empty() && loads_open == 0 && lines_open.is_empty();
        if drawn != Some(page.page().version()) && page.may_paint() {
            // (What the callbacks of a frame change is drawn with it.)
            let at = *paint_at.get_or_insert_with(|| if now() % 16.0 < 5.0 { now() } else { (now() / 16.0).floor() * 16.0 + 17.0 });
            let due = |ms: Option<f64>| ms.is_none_or(|ms| now() + ms > at);
            if quiet && now() < at && due(page.next_timer()) {
                AHEAD.fetch_add((at - now()).ceil() as u64, Ordering::Relaxed);
            }
            if now() >= at {
                page.before_paint();
                page.painted(true);
                if pointer {
                    let _ = page.run_script("window.test_driver_internal?.looks?.();", "");
                }
                (drawn, paint_at) = (Some(page.page().version()), None);
                continue;
            }
        }
        let next = page.next_timer();
        // While something is on its way, time goes by as it does.
        let wait = if next.is_some_and(|ms| ms <= 0.0) { Duration::ZERO } else { Duration::from_secs_f64(next.unwrap_or(1000.0).clamp(0.0, 1000.0) / 1000.0) };
        let event = if quiet { rx.try_recv().ok() } else { rx.recv_timeout(wait).ok() };
        match event {
            Some(Event::Start(id, status, text, headers)) => {
                if let Some(o) = open.get_mut(&id) {
                    if o.request.cookies {
                        keep_cookies(&o.request.url, &headers, o.request.from);
                    }
                    o.again = status == 304 && o.asked.iter().any(|h| h.0.starts_with("If-"));
                    o.answer = Response { status, status_text: text.clone(), headers: headers.clone(), body: Vec::new() };
                    if status == 204 {
                        // Nothing more comes: it is remembered before the page asks again.
                        with_cache(|c| c.came(&o.request, &o.asked, &o.answer, o.sent, now()));
                    }
                    if !o.again && !o.silent {
                        page.response_start(id, status, &text, &headers);
                    }
                }
                continue;
            }
            Some(Event::Data(id, b)) => {
                if let Some(o) = open.get_mut(&id) {
                    if o.answer.body.len() < 16 << 20 {
                        o.answer.body.extend(&b);
                    }
                    if !o.again && !o.silent {
                        page.response_data(id, b);
                    }
                }
                continue;
            }
            Some(Event::End(id, how)) => {
                if let Some(o) = open.remove(&id) {
                    let mut old = None;
                    if how.is_ok() && o.answer.body.len() < 16 << 20 {
                        old = with_cache(|c| c.came(&o.request, &o.asked, &o.answer, o.sent, now()));
                    }
                    match old {
                        _ if o.silent => {}
                        _ if !o.again => page.response_end(id, how),
                        Some(a) => page.response(id, Ok(a)),
                        None => page.response(id, how.map(|()| o.answer)),
                    }
                }
                continue;
            }
            Some(Event::SocketHead(url, headers)) => {
                keep_cookies(&url, &headers, froms.get(&url).copied().unwrap_or_default());
                continue;
            }
            Some(Event::Socket(id, e)) => {
                if matches!(e, cyber_pagina::SocketEvent::Close { .. }) {
                    if let Some(l) = lines_open.remove(&id) {
                        l.0.cut();
                    }
                }
                page.socket(id, e);
                continue;
            }
            Some(Event::Loaded(id, r)) => {
                loads_open -= 1;
                page.loaded(id, r);
                continue;
            }
            None => {}
        }
        match next {
            None if quiet => return println!("the page has nothing more to do"),
            None => {}
            Some(ms) if quiet => {
                AHEAD.fetch_add(ms.ceil() as u64, Ordering::Relaxed);
                page.run_timer();
            }
            Some(ms) if ms <= 1000.0 => {
                page.run_timer();
            }
            Some(_) => {}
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
    // (`ALL=1`: every failed test in the list, not only the first ones.)
    let most = if std::env::var_os("ALL").is_some() { usize::MAX } else { 600 };
    let mut why = if status == 0.0 { String::new() } else { format!("harness {status}: {message} ") };
    for t in tests {
        let J::List(t) = t else { continue };
        let ok = t.get(1).map_or(1.0, J::num) == 0.0;
        passed += ok as usize;
        let (name, msg) = (t.first().map_or("", J::text), t.get(2).map_or("", J::text));
        if !ok && why.len() < most {
            why.push_str(&format!("[{name}: {msg}] "));
        }
        if verbose {
            println!("{} {name} {msg}", if ok { "ok  " } else { "FAIL" });
        }
    }
    let ok = status == 0.0 && passed == tests.len() && !tests.is_empty();
    let why: String = why.replace(['\n', '\t'], " ").chars().take(most.saturating_add(100)).collect();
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
