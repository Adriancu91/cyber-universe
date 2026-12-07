//! #98: the web-platform-tests (WPT) reftests run with our engine on the host, for the browser's measured progress
//! bar (`tools/navigator-progres.py`). Every test page and its reference are drawn into 800 x 600 pixels (the WPT
//! reftest size) and compared: `rel=match` must give the same picture (within the test's `fuzzy` allowance),
//! `rel=mismatch` a different one; with several `match` links one of them is enough (WPT's "Multiple References"
//! rule), every `mismatch` must differ. Honest counting, nothing inflated:
//! - a testharness.js test (it needs JavaScript, which we do not have yet) counts as failed, and so do the `.any.js` /
//!   `.window.js` / `.worker.js` ones;
//! - a reftest whose two pictures are both a single flat colour counts as failed (nothing drawn on either side proves
//!   nothing);
//! - a test that makes the engine panic counts as failed;
//! - a test (or reference) with an element we do not draw at all yet (SVG, MathML, canvas, video, iframe, object,
//!   embed) counts as failed: both pictures would lack it and could match by accident.
//! Pictures (`<img>`) are decoded with the OS's own decoders (PNG, JPEG, GIF, WebP, through tools/imagini-host).
//! Manual tests and crash tests are not tests of rendering and are left out of the total.
//!
//! `cargo run --release --example wpt -- <wpt folder> <results file> <dir> [<dir> ...]` (the results file: one line
//! per test, `path<TAB>TRECE` or `path<TAB>why it failed`)
//! prints one line per dir: `WPT <dir> <passed> <total> <reftests passed> <reftests> <js tests>`.

use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::html::{Options, parse};
use cyber_web::dom::{Document, Ns, NodeId};
use cyber_web::paint::{Images, Target, build, draw};
use cyber_web::style::{style_document, style_elements};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const W: usize = 800;
const H: usize = 600;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Ref,
    Js,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = PathBuf::from(&args[0]);
    let failures = Arc::new(Mutex::new(std::fs::File::create(&args[1]).unwrap()));
    std::panic::set_hook(Box::new(|_| {}));
    // Load the fonts before any style: `ex` and `ch` come from them.
    fonts();
    for dir in &args[2..] {
        let mut files = Vec::new();
        collect(&root.join(dir), &mut files);
        files.sort();
        let tests: Vec<(PathBuf, Kind)> = files.into_iter().filter_map(|p| classify(&p).map(|k| (p, k))).collect();
        let next = Arc::new(AtomicUsize::new(0));
        let results = Arc::new(Mutex::new(vec![None; tests.len()]));
        let tests = Arc::new(tests);
        let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(12);
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                let (next, results, tests, root, failures) = (next.clone(), results.clone(), tests.clone(), root.clone(), failures.clone());
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn(move || {
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some((path, kind)) = tests.get(i) else { break };
                            let verdict = if *kind == Kind::Js {
                                Err(String::from("are nevoie de JavaScript"))
                            } else {
                                std::panic::catch_unwind(|| reftest(&root, path)).unwrap_or_else(|_| Err(String::from("panica in motor")))
                            };
                            let rel = path.strip_prefix(&root).unwrap_or(path);
                            match &verdict {
                                Err(why) => writeln!(failures.lock().unwrap(), "{}\t{}", rel.display(), why).unwrap(),
                                Ok(()) => writeln!(failures.lock().unwrap(), "{}\tTRECE", rel.display()).unwrap(),
                            }
                            results.lock().unwrap()[i] = Some(verdict.is_ok());
                        }
                    })
                    .unwrap()
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let results = results.lock().unwrap();
        let refs = tests.iter().filter(|t| t.1 == Kind::Ref).count();
        let passed = results.iter().filter(|r| **r == Some(true)).count();
        println!("WPT {} {} {} {} {} {}", dir, passed, tests.len(), passed, refs, tests.len() - refs);
    }
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    if dir.is_file() {
        out.push(dir.to_path_buf());
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), "support" | "reference" | "resources" | "tools" | "crashtests" | "manual") {
                collect(&p, out);
            }
        } else {
            out.push(p);
        }
    }
}

/// Which kind of test a file is (None: not a test of rendering: references, support files, manual and crash tests).
fn classify(p: &Path) -> Option<Kind> {
    let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".any.js") || name.ends_with(".window.js") || name.ends_with(".worker.js") {
        return Some(Kind::Js);
    }
    let ext = p.extension()?.to_string_lossy().to_ascii_lowercase();
    if !matches!(ext.as_str(), "html" | "htm" | "xht" | "xhtml") {
        return None;
    }
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name);
    if stem.ends_with("-ref") || stem.ends_with("-notref") || stem.contains("-ref-") || stem.starts_with("ref-") || stem.ends_with("-manual") || stem.ends_with("-crash") {
        return None;
    }
    let text = std::fs::read(p).ok()?;
    let text = String::from_utf8_lossy(&text).to_ascii_lowercase();
    if text.contains("testharness.js") {
        Some(Kind::Js)
    } else if !links(&text, &["match", "mismatch"]).is_empty() {
        Some(Kind::Ref)
    } else {
        None
    }
}

/// The `<link>` tags of `text` whose `rel` has one of `rels`: (rel, href) pairs in order (href as written).
fn links(text: &str, rels: &[&str]) -> Vec<(String, String)> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<link") {
        let start = at + i;
        let end = lower[start..].find('>').map(|e| start + e).unwrap_or(lower.len());
        let (tag, orig) = (&lower[start..end], &text[start..end]);
        if let (Some(rel), Some(href)) = (attr(tag, "rel"), attr(tag, "href")) {
            for r in tag[rel.0..rel.1].split_whitespace() {
                if rels.contains(&r) {
                    out.push((String::from(r), String::from(&orig[href.0..href.1])));
                }
            }
        }
        at = end;
    }
    out
}

/// Where the value of attribute `name` is in a lower-case tag (byte range).
fn attr(tag: &str, name: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    while let Some(i) = tag[at..].find(name) {
        let p = at + i;
        let before = tag[..p].chars().last();
        let after = &tag[p + name.len()..];
        let rest = after.trim_start();
        if before.is_some_and(|c| c.is_whitespace()) && rest.starts_with('=') {
            let v = rest[1..].trim_start();
            let vstart = tag.len() - v.len();
            return Some(match v.chars().next() {
                Some(q @ ('"' | '\'')) => (vstart + 1, vstart + 1 + v[1..].find(q).unwrap_or(v.len() - 1)),
                _ => (vstart, vstart + v.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(v.len())),
            });
        }
        at = p + name.len();
    }
    None
}

fn resolve(root: &Path, base: &Path, href: &str) -> PathBuf {
    let href = href.split(['?', '#']).next().unwrap_or("");
    if let Some(abs) = href.strip_prefix('/') { root.join(abs) } else { base.parent().unwrap_or(base).join(href) }
}

/// Adds the stylesheet `css` of `file`: first the sheets it @imports (when their media match, four levels deep at
/// most), then the sheet itself, its url() addresses made relative to its own file.
fn add_sheet(root: &Path, file: &Path, css: &str, dev: &Device, out: &mut Vec<Sheet>, depth: usize) {
    let mut sheet = Sheet::parse(css, Origin::Author);
    sheet.resolve_urls(&|u| if u.contains(':') { String::from(u) } else { format!("file://{}", resolve(root, file, u).display()) });
    for (imp, media) in &sheet.imports {
        if depth >= 4 || !cyber_web::css::media::eval(media, dev) {
            continue;
        }
        let f = resolve(root, file, imp);
        if let Ok(c) = std::fs::read(&f) {
            add_sheet(root, &f, &String::from_utf8_lossy(&c), dev, out, depth + 1);
        }
    }
    out.push(sheet);
}

/// Draws a page into 800 x 600 pixels, with its <style> elements and the stylesheets it links (and their @import).
fn render(root: &Path, path: &Path) -> Result<Vec<u32>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("nu pot citi {}: {}", path.display(), e))?;
    let mut html = String::from_utf8_lossy(&bytes).into_owned();
    // XHTML files are XML: a CDATA section is plain text there (style sheets are often wrapped in one). We parse
    // them as HTML, so the section's markers are taken out first, as an XML parser would.
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if ext == "xht" || ext == "xhtml" {
        html = html.replace("<![CDATA[", "").replace("]]>", "");
    }
    let dev = Device { width: W as f32, height: H as f32, print: false };
    let doc = parse(&html, Options { xml: ext == "xht" || ext == "xhtml", ..Options::default() });
    let pics = pictures(root, path, &doc)?;
    let mut sheets = Vec::new();
    for (_, href) in links(&html, &["stylesheet"]) {
        let file = resolve(root, path, &href);
        if let Ok(css) = std::fs::read(&file) {
            add_sheet(root, &file, &String::from_utf8_lossy(&css), &dev, &mut sheets, 0);
        }
    }
    for css in style_elements(&doc, &dev) {
        add_sheet(root, path, &css, &dev, &mut sheets, 0);
    }
    let st = style_document(&doc, &sheets, dev);
    let mut pics = pics;
    // Background pictures, by the address the style gives.
    let mut stack = vec![Document::ROOT];
    while let Some(n) = stack.pop() {
        stack.extend(doc.children(n).iter());
        let mut urls: Vec<_> = st.get(n).map(|s| s.background_layers().into_iter().filter_map(|l| l.url).collect()).unwrap_or_default();
        // Images in ::before / ::after content.
        for s in [st.before(n), st.after(n)].into_iter().flatten() {
            for it in s.content.iter().flat_map(|c| c.iter()) {
                if let cyber_web::css::props::ContentItem::Url(u) = it {
                    urls.push(std::rc::Rc::from(u.as_str()));
                }
            }
        }
        for u in urls {
            if pics.1.contains_key(&*u) || pics.2.contains_key(&*u) {
                continue;
            }
            let Some(data) = fetch(root, path, &u) else { continue };
            if cyber_web::svg::is_svg(&data) {
                if let Some(v) = cyber_web::svg::Svg::from_bytes(&data) {
                    pics.2.insert(String::from(&*u), v);
                }
            } else if let Some(p) = decode(&data) {
                pics.1.insert(String::from(&*u), p);
            }
        }
    }
    let fonts = fonts();
    let lay = cyber_web::layout::layout(&doc, &st, fonts, &pics, W as f32, H as f32);
    let list = build(&lay);
    let mut px = vec![0x00FF_FFFFu32; W * H];
    draw(&list, &mut Target { pixels: &mut px, width: W, height: H, stride: W, scroll_x: 0.0, scroll_y: 0.0 }, fonts, &pics);
    Ok(px)
}

/// A resource the page names: a `data:` URL's bytes, or a file of the test suite.
fn fetch(root: &Path, path: &Path, url: &str) -> Option<Vec<u8>> {
    if let Some((_, bytes)) = cyber_web::dataurl::parse(url) {
        return Some(bytes);
    }
    let file = match url.strip_prefix("file://") {
        Some(f) => PathBuf::from(f),
        None => resolve(root, path, url),
    };
    std::fs::read(file).ok()
}

/// The decoded `<img>` pictures of a page, by element.
struct Pics(
    std::collections::HashMap<NodeId, (Vec<u32>, usize, usize)>,
    std::collections::HashMap<String, (Vec<u32>, usize, usize)>,
    std::collections::HashMap<String, cyber_web::svg::Svg>,
);

/// A PNG, JPEG, GIF or WebP picture's pixels.
fn decode(data: &[u8]) -> Option<(Vec<u32>, usize, usize)> {
    use imagini_host::{gif, jpeg, png, webp};
    if cyber_web::svg::is_svg(data) {
        // Drawn at its default size (an <img>).
        let svg = cyber_web::svg::Svg::from_bytes(data)?;
        let (w, h) = svg.default_size();
        let (w, h) = ((w + 0.5) as usize, (h + 0.5) as usize);
        return (w > 0 && h > 0).then(|| (svg.render(w, h), w, h));
    }
    if data.starts_with(b"\x89PNG") {
        // Keep the transparency: the top byte is 255 - alpha, the color straight (un-composited from white).
        let (p, alpha) = png::decode_alpha(data).ok()?;
        let mut px = p.pixels;
        if !alpha.is_empty() {
            for (v, &a) in px.iter_mut().zip(alpha.iter()) {
                let un = |c: u32| if a == 0 { 0 } else { ((c as i32 - (255 - a as i32)).max(0) * 255 / a as i32).min(255) as u32 };
                *v = (255 - a as u32) << 24 | un(*v >> 16 & 0xFF) << 16 | un(*v >> 8 & 0xFF) << 8 | un(*v & 0xFF);
            }
        }
        return Some((px, p.width, p.height));
    }
    if gif::is_gif(data) {
        // Transparent pixels keep their transparency (the top byte is 255 - alpha).
        let (p, alpha) = gif::decode_alpha(data).ok()?;
        let mut px = p.pixels;
        for (v, &a) in px.iter_mut().zip(alpha.iter()) {
            *v |= (255 - a as u32) << 24;
        }
        return Some((px, p.width, p.height));
    }
    let pic = if data.starts_with(&[0xFF, 0xD8]) {
        jpeg::decode(data)
    } else if webp::is_webp(data) {
        webp::decode(data)
    } else {
        return None;
    };
    pic.ok().map(|p| (p.pixels, p.width, p.height))
}

impl cyber_web::layout::Resources for Pics {
    fn image_size(&self, node: NodeId) -> Option<(f32, f32)> {
        self.0.get(&node).map(|p| (p.1 as f32, p.2 as f32))
    }
    fn url_size(&self, url: &str) -> Option<(f32, f32)> {
        self.1.get(url).map(|p| (p.1 as f32, p.2 as f32))
    }
}

impl Images for Pics {
    fn picture(&self, node: NodeId) -> Option<(&[u32], usize, usize)> {
        self.0.get(&node).map(|p| (&p.0[..], p.1, p.2))
    }
    fn url_picture(&self, url: &str) -> Option<(&[u32], usize, usize)> {
        self.1.get(url).map(|p| (&p.0[..], p.1, p.2))
    }
    fn url_vector(&self, url: &str) -> Option<&cyber_web::svg::Svg> {
        self.2.get(url)
    }
}

/// Loads the page's pictures; refuses a page with an element we cannot draw at all.
fn pictures(root: &Path, path: &Path, doc: &Document) -> Result<Pics, String> {
    let mut out = std::collections::HashMap::new();
    let mut stack = vec![Document::ROOT];
    while let Some(n) = stack.pop() {
        stack.extend(doc.children(n).iter().rev());
        let Some(e) = doc.element(n) else { continue };
        if e.ns == Ns::MathMl {
            return Err(String::from("element nedesenat inca: mathml"));
        }
        if e.ns != Ns::Html {
            // SVG is drawn from the tree (by layout and paint), its own pictures and fonts aside.
            continue;
        }
        match e.name.as_str() {
            // Without scripts a canvas stays blank, and an iframe with no address shows about:blank: both are
            // drawn as their boxes alone.
            "canvas" => {}
            "iframe" if e.attr("src").is_none_or(|v| v.trim().is_empty() || v.trim() == "about:blank") && e.attr("srcdoc").is_none() => {}
            // An object or embed of an image is drawn as that image; an object we cannot show shows its content.
            "object" | "embed" => {
                let src = if e.name == "object" { e.attr("data") } else { e.attr("src") };
                match src.and_then(|u| fetch(root, path, u)).and_then(|d| decode(&d)) {
                    Some(p) => {
                        out.insert(n, p);
                    }
                    None if e.name == "object" => {}
                    None => return Err(format!("element nedesenat inca: {}", e.name)),
                }
            }
            "video" | "iframe" | "audio" => return Err(format!("element nedesenat inca: {}", e.name)),
            "img" => {
                let Some(src) = cyber_web::html::image_url(doc, n) else { continue };
                let Some(data) = fetch(root, path, src) else { continue };
                if let Some(p) = decode(&data) {
                    out.insert(n, p);
                }
            }
            _ => {}
        }
    }
    Ok(Pics(out, std::collections::HashMap::new(), std::collections::HashMap::new()))
}

/// The `fuzzy` allowance of a test: (max difference per channel, number of differing pixels).
fn fuzzy(lower: &str) -> (i32, usize) {
    let mut best = (0, 0);
    let mut at = 0;
    while let Some(i) = lower[at..].find("<meta") {
        let start = at + i;
        let end = lower[start..].find('>').map(|e| start + e).unwrap_or(lower.len());
        let tag = &lower[start..end];
        if attr(tag, "name").is_some_and(|r| &tag[r.0..r.1] == "fuzzy") {
            if let Some(r) = attr(tag, "content") {
                let c = tag[r.0..r.1].rsplit(':').next().unwrap_or("");
                let nums: Vec<usize> = c.split(';').map(|part| part.rsplit('=').next().unwrap_or("").rsplit('-').next().unwrap_or("").trim().parse().unwrap_or(0)).collect();
                if nums.len() == 2 {
                    best = (nums[0] as i32, nums[1]);
                }
            }
        }
        at = end;
    }
    best
}

fn reftest(root: &Path, path: &Path) -> Result<(), String> {
    let text = String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).into_owned();
    let lower = text.to_ascii_lowercase();
    let refs = links(&text, &["match", "mismatch"]);
    let test = render(root, path)?;
    let flat = |p: &[u32]| p.iter().all(|&v| v == p[0]);
    let (max_diff, max_count) = fuzzy(&lower);
    // Several `match` references are alternatives (the test passes when it matches any of them, as WPT's manifest
    // reads them); every `mismatch` must differ.
    let mut miss: Option<String> = None;
    let mut matched = false;
    for (rel, href) in refs {
        let reference = cached(root, &resolve(root, path, &href))?;
        if flat(&test) && flat(&reference) {
            return Err(String::from("ambele imagini sunt goale"));
        }
        // WPT_DUMP=dir: the test's and the reference's pictures as PPM files, to look at.
        if let Ok(d) = std::env::var("WPT_DUMP") {
            let ppm = |px: &[u32], name: &str| {
                let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
                for v in px {
                    out.extend([(v >> 16) as u8, (v >> 8) as u8, *v as u8]);
                }
                let _ = std::fs::write(Path::new(&d).join(name), out);
            };
            ppm(&test, "test.ppm");
            ppm(&reference, "ref.ppm");
        }
        let (mut worst, mut count) = (0i32, 0usize);
        for (a, b) in test.iter().zip(reference.iter()) {
            if a != b {
                count += 1;
                for sh in [16, 8, 0] {
                    worst = worst.max(((a >> sh & 0xFF) as i32 - (b >> sh & 0xFF) as i32).abs());
                }
            }
        }
        let same = count == 0 || (worst <= max_diff && count <= max_count);
        match (rel.as_str(), same) {
            ("match", false) => {
                miss.get_or_insert(format!("difera de {} ({} pixeli, pana la {})", href, count, worst));
            }
            ("match", true) => matched = true,
            ("mismatch", true) => return Err(format!("la fel ca {} (trebuia sa difere)", href)),
            _ => {}
        }
    }
    match miss {
        Some(m) if !matched => Err(m),
        _ => Ok(()),
    }
}

/// References are shared by many tests: each thread keeps the pictures it drew.
fn cached(root: &Path, path: &Path) -> Result<std::rc::Rc<Vec<u32>>, String> {
    thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<PathBuf, std::rc::Rc<Vec<u32>>>> = Default::default();
    }
    if let Some(p) = CACHE.with(|c| c.borrow().get(path).cloned()) {
        return Ok(p);
    }
    let p = std::rc::Rc::new(render(root, path)?);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 300 {
            c.clear();
        }
        c.insert(path.to_path_buf(), p.clone());
    });
    Ok(p)
}

fn fonts() -> &'static cyber_web::font::FontSet {
    thread_local! {
        static FONTS: &'static cyber_web::font::FontSet = Box::leak(Box::new(load_fonts()));
    }
    FONTS.with(|f| *f)
}

fn load_fonts() -> cyber_web::font::FontSet {
    use cyber_web::font::{FontSet, Generic::*, Slot::*};
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../boot/initrd/fonts/");
    let mut s = FontSet::new();
    for (f, g, slot) in [
        ("Go-Regular.ttf", &[Sans, Serif][..], Regular),
        ("Go-Bold.ttf", &[Sans, Serif][..], Bold),
        ("Go-Italic.ttf", &[Sans, Serif][..], Italic),
        ("Go-Bold-Italic.ttf", &[Sans, Serif][..], BoldItalic),
        ("Go-Mono.ttf", &[Mono][..], Regular),
        ("Go-Mono-Bold.ttf", &[Mono][..], Bold),
    ] {
        let d: &'static [u8] = Box::leak(std::fs::read(format!("{dir}{f}")).unwrap().into_boxed_slice());
        s.add(d, g, slot).unwrap();
    }
    // The test font Ahem, from the WPT checkout (it is not part of the browser).
    if let Some(root) = std::env::args().nth(1)
        && let Ok(d) = std::fs::read(format!("{root}/fonts/Ahem.ttf"))
    {
        let d: &'static [u8] = Box::leak(d.into_boxed_slice());
        for slot in [Regular, Bold, Italic, BoldItalic] {
            s.add(d, &[Ahem], slot).unwrap();
        }
    }
    s
}
