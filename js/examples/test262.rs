//! The test262 runner: the engine's measured progress (navigator/CLAUDE.md §5).
//!
//! `cargo run --release --example test262 -- <test262 folder> [<path prefix> ...]`
//!
//! Counts every `.js` file under `test/language`, `test/built-ins` and `test/annexB`, except `_FIXTURE` helper
//! files (with path prefixes, only the tests under them: used to try one batch). Every test runs in each mode its
//! header asks for (default: non-strict and strict; `onlyStrict`, `noStrict`, `raw`, `module`), with `assert.js`,
//! `sta.js`, `doneprintHandle.js` (for `async`) and its `includes`. It passes only if it passes in all its modes.
//! Failed = wrong result, unsupported feature, budget exceeded, engine crash or timeout. Nothing is skipped.
//!
//! Robustness: the tests run in worker processes (this same program with `--worker`); a worker that crashes or
//! hangs is killed and restarted, and only that test counts as failed.
//!
//! Output: one summary line per folder on stdout, the failed tests per folder in
//! `/tmp/test262-rezultate/picate-<folder>.txt` (path, status, reason) and the most common reasons in
//! `/tmp/test262-rezultate/motive.txt`.

use cyber_js::{Engine, Host, JsError, Limits};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DIRS: [&str; 3] = ["language", "built-ins", "annexB"];
const TIMEOUT: Duration = Duration::from_secs(20);
const OUT_DIR_DEFAULT: &str = "/tmp/test262-rezultate";

/// Where the lists go: `T262_OUT` if set, else /tmp/test262-rezultate.
fn out_dir() -> String {
    std::env::var("T262_OUT").unwrap_or_else(|_| OUT_DIR_DEFAULT.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s.as_str()) == Some("--worker") {
        // A big stack for the parser's recursion (its depth is limited by the engine).
        let root = PathBuf::from(&args[1]);
        let t = std::thread::Builder::new().stack_size(512 << 20).spawn(move || worker(&root));
        if let Ok(t) = t {
            let _ = t.join();
        }
        return;
    }
    let Some(root) = args.first().map(PathBuf::from) else {
        eprintln!("usage: test262 <test262 folder> [<path prefix> ...]");
        std::process::exit(2);
    };
    let filters: Vec<String> = args[1..].iter().map(|f| f.trim_end_matches('/').to_string()).collect();
    let mut tests = Vec::new();
    for d in DIRS {
        collect(&root, &root.join("test").join(d), &mut tests);
    }
    tests.sort();
    if !filters.is_empty() {
        tests.retain(|t| filters.iter().any(|f| t.starts_with(f.as_str())));
    }
    let tests = Arc::new(tests);
    let results: Arc<Mutex<Vec<Option<(String, String)>>>> = Arc::new(Mutex::new(vec![None; tests.len()]));
    let next = Arc::new(AtomicUsize::new(0));
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(16);
    let exe = std::env::current_exe().expect("own path");
    let started = std::time::Instant::now();
    let handles: Vec<_> = (0..workers)
        .map(|_| {
            let (tests, results, next, root, exe) = (tests.clone(), results.clone(), next.clone(), root.clone(), exe.clone());
            std::thread::spawn(move || supervise(&exe, &root, &tests, &results, &next))
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
    let results = results.lock().unwrap();
    report(&tests, &results, started.elapsed());
}

/// Collects test paths (relative to the test262 root, with `/`).
fn collect(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(root, &p, out);
        } else if p.extension().is_some_and(|x| x == "js") && !p.to_string_lossy().contains("_FIXTURE") {
            out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
}

fn spawn(exe: &Path, root: &Path) -> Worker {
    let mut child = Command::new(exe)
        .arg("--worker")
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start worker");
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    Worker { child, stdin, lines: rx }
}

fn supervise(exe: &Path, root: &Path, tests: &[String], results: &Mutex<Vec<Option<(String, String)>>>, next: &AtomicUsize) {
    let mut w = spawn(exe, root);
    loop {
        let i = next.fetch_add(1, Ordering::SeqCst);
        if i >= tests.len() {
            break;
        }
        let sent = writeln!(w.stdin, "{}", tests[i]).and_then(|_| w.stdin.flush()).is_ok();
        let outcome = if !sent {
            Err("cădere (worker oprit)".to_string())
        } else {
            match w.lines.recv_timeout(TIMEOUT) {
                Ok(line) => Ok(line),
                Err(mpsc::RecvTimeoutError::Timeout) => Err("timp depășit".to_string()),
                Err(mpsc::RecvTimeoutError::Disconnected) => Err("cădere (proces oprit)".to_string()),
            }
        };
        let r = match outcome {
            Ok(line) => {
                let (st, why) = line.split_once('\t').unwrap_or((line.as_str(), ""));
                (st.to_string(), why.to_string())
            }
            Err(why) => {
                let _ = w.child.kill();
                let _ = w.child.wait();
                w = spawn(exe, root);
                ("crash".to_string(), why)
            }
        };
        results.lock().unwrap()[i] = Some(r);
    }
    let _ = w.child.kill();
    let _ = w.child.wait();
}

fn report(tests: &[String], results: &[Option<(String, String)>], took: Duration) {
    let out = out_dir();
    let _ = std::fs::create_dir_all(&out);
    let mut total = (0usize, 0usize);
    let mut reasons: HashMap<String, usize> = HashMap::new();
    let mut status_count: HashMap<String, usize> = HashMap::new();
    for d in DIRS {
        let prefix = format!("test/{d}/");
        let mut passed = 0;
        let mut count = 0;
        let mut failed = String::new();
        for (t, r) in tests.iter().zip(results) {
            if !t.starts_with(&prefix) {
                continue;
            }
            count += 1;
            let (st, why) = r.clone().unwrap_or(("crash".into(), "fără rezultat".into()));
            *status_count.entry(st.clone()).or_default() += 1;
            if st == "pass" {
                passed += 1;
            } else {
                failed.push_str(&format!("{t}\t{st}\t{why}\n"));
                let key: String = format!("{st}: {why}").chars().take(100).collect();
                *reasons.entry(key).or_default() += 1;
            }
        }
        if count == 0 {
            continue;
        }
        let _ = std::fs::write(format!("{out}/picate-{d}.txt"), failed);
        println!("TEST262 {d:<10} {passed:>6} / {count:<6} {:>5.1} %", pct(passed, count));
        total.0 += passed;
        total.1 += count;
    }
    println!("TEST262 {:<10} {:>6} / {:<6} {:>5.1} %", "total", total.0, total.1, pct(total.0, total.1));
    let mut sc: Vec<_> = status_count.into_iter().collect();
    sc.sort();
    println!("stări: {}", sc.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "));
    println!("durata: {:.0} s", took.as_secs_f64());
    let mut rs: Vec<_> = reasons.into_iter().collect();
    rs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let text: String = rs.iter().take(300).map(|(k, v)| format!("{v:>6}  {k}\n")).collect();
    let _ = std::fs::write(format!("{out}/motive.txt"), text);
}

fn pct(a: usize, b: usize) -> f64 {
    if b == 0 { 0.0 } else { (a as f64) * 100.0 / (b as f64) }
}

// ---------------------------------------------------------------- worker side

fn worker(root: &Path) {
    std::panic::set_hook(Box::new(|_| {}));
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let mut harness: HashMap<String, String> = HashMap::new();
    for line in stdin.lock().lines() {
        let Ok(rel) = line else { break };
        let rel = rel.trim().to_string();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_test(root, &rel, &mut harness)));
        let (st, why) = match r {
            Ok(x) => x,
            Err(_) => ("crash".to_string(), "panică în motor".to_string()),
        };
        let why: String = why.replace(['\n', '\r', '\t'], " ").chars().take(300).collect();
        if writeln!(out, "{st}\t{why}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

#[derive(Default)]
struct Meta {
    flags: Vec<String>,
    includes: Vec<String>,
    negative_phase: Option<String>,
    negative_type: Option<String>,
}

/// Reads the YAML header between `/*---` and `---*/` (only the keys the runner needs).
fn parse_meta(src: &str) -> Meta {
    let mut m = Meta::default();
    let Some(start) = src.find("/*---") else { return m };
    let Some(len) = src[start..].find("---*/") else { return m };
    let yaml = &src[start + 5..start + len];
    let mut key = String::new();
    for line in yaml.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if !indented {
            if let Some((k, v)) = trimmed.split_once(':') {
                key = k.trim().to_string();
                let v = v.trim();
                if v.starts_with('[') {
                    let items = v.trim_start_matches('[').trim_end_matches(']');
                    let list: Vec<String> = items.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                    match key.as_str() {
                        "flags" => m.flags = list,
                        "includes" => m.includes = list,
                        _ => {}
                    }
                }
            }
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            match key.as_str() {
                "flags" => m.flags.push(item.trim().to_string()),
                "includes" => m.includes.push(item.trim().to_string()),
                _ => {}
            }
        } else if key == "negative" {
            if let Some((k, v)) = trimmed.split_once(':') {
                match k.trim() {
                    "phase" => m.negative_phase = Some(v.trim().to_string()),
                    "type" => m.negative_type = Some(v.trim().to_string()),
                    _ => {}
                }
            }
        }
    }
    m
}

struct TestHost {
    printed: String,
    dir: PathBuf,
}

impl Host for TestHost {
    fn now_ms(&mut self) -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0).floor()
    }
    fn print(&mut self, text: &str) {
        self.printed.push_str(text);
        self.printed.push('\n');
    }
    fn load_module(&mut self, specifier: &str, referrer: &str) -> Option<(String, String)> {
        let base = Path::new(referrer).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| self.dir.clone());
        // One name per file: `./x.js` from two places is the same module.
        let path = std::fs::canonicalize(base.join(specifier)).ok()?;
        let src = std::fs::read_to_string(&path).ok()?;
        Some((path.to_string_lossy().into_owned(), src))
    }
}

fn flag(m: &Meta, f: &str) -> bool {
    m.flags.iter().any(|x| x == f)
}

fn harness_file<'a>(root: &Path, cache: &'a mut HashMap<String, String>, name: &str) -> Option<&'a str> {
    if !cache.contains_key(name) {
        let s = std::fs::read_to_string(root.join("harness").join(name)).ok()?;
        cache.insert(name.to_string(), s);
    }
    cache.get(name).map(|s| s.as_str())
}

fn err_text(e: &JsError) -> (String, String) {
    match e {
        JsError::Unsupported(w) => ("unsupported".into(), w.clone()),
        JsError::StepBudget => ("budget".into(), "buget de pași depășit".into()),
        JsError::CallDepth => ("budget".into(), "adâncimea apelurilor depășită".into()),
        JsError::OutOfMemory => ("budget".into(), "memorie depășită".into()),
        JsError::Syntax(m) => ("fail".into(), format!("SyntaxError (parsare): {m}")),
        JsError::Thrown { name, message } => ("fail".into(), format!("{name}: {message}")),
    }
}

fn run_test(root: &Path, rel: &str, cache: &mut HashMap<String, String>) -> (String, String) {
    let path = root.join(rel);
    let Ok(src) = std::fs::read_to_string(&path) else {
        return ("fail".into(), "fișier ilizibil".into());
    };
    let meta = parse_meta(&src);
    let module = flag(&meta, "module");
    let raw = flag(&meta, "raw");
    let modes: Vec<bool> = if module || raw || flag(&meta, "noStrict") {
        vec![false]
    } else if flag(&meta, "onlyStrict") {
        vec![true]
    } else {
        vec![false, true]
    };
    for strict in modes {
        let r = run_mode(root, &path, &src, &meta, strict, module, raw, cache);
        if r.0 != "pass" {
            let mode = if module { "modul" } else if strict { "strict" } else { "nestrict" };
            return (r.0, format!("[{mode}] {}", r.1));
        }
    }
    ("pass".into(), String::new())
}

#[allow(clippy::too_many_arguments)]
fn run_mode(
    root: &Path,
    path: &Path,
    src: &str,
    meta: &Meta,
    strict: bool,
    module: bool,
    raw: bool,
    cache: &mut HashMap<String, String>,
) -> (String, String) {
    let limits = Limits { max_steps: 50_000_000, max_memory_bytes: 256 << 20, ..Limits::default() };
    let host = TestHost { printed: String::new(), dir: path.parent().unwrap_or(root).to_path_buf() };
    let mut engine = Engine::new(host, limits);
    engine.enable_test262_host();
    let source = if strict { format!("\"use strict\";\n{src}") } else { src.to_string() };
    let name = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().into_owned();

    // Parse-time negative tests: the source must be rejected before anything runs.
    if meta.negative_phase.as_deref() == Some("parse") {
        return match engine.check_syntax(&source, module) {
            Err(JsError::Syntax(_)) if meta.negative_type.as_deref() == Some("SyntaxError") => ("pass".into(), String::new()),
            Err(JsError::Unsupported(w)) => ("unsupported".into(), w),
            Err(e) => {
                let (st, why) = err_text(&e);
                (st, format!("aștepta {:?} la parsare, a primit {why}", meta.negative_type))
            }
            Ok(()) => ("fail".into(), format!("aștepta {:?} la parsare, sursa a fost acceptată", meta.negative_type)),
        };
    }

    // Resolution-time negative tests: loading and linking must fail before anything runs (the harness
    // cannot change module resolution).
    if meta.negative_phase.as_deref() == Some("resolution") && module {
        return match engine.eval_module(&source, &name) {
            Err(JsError::Thrown { name, .. }) if Some(name.as_str()) == meta.negative_type.as_deref() => ("pass".into(), String::new()),
            Err(JsError::Unsupported(w)) => ("unsupported".into(), w),
            Err(e) => {
                let (st, why) = err_text(&e);
                (st, format!("aștepta {:?} la rezolvare, a primit {why}", meta.negative_type))
            }
            Ok(()) => ("fail".into(), format!("aștepta {:?} la rezolvare, modulul s-a legat", meta.negative_type)),
        };
    }

    if !raw {
        let mut files: Vec<String> = vec!["assert.js".into(), "sta.js".into()];
        if flag(meta, "async") {
            files.push("doneprintHandle.js".into());
        }
        files.extend(meta.includes.iter().cloned());
        for f in files {
            let Some(text) = harness_file(root, cache, &f) else {
                return ("fail".into(), format!("lipsește harness/{f}"));
            };
            let text = text.to_string();
            if let Err(e) = engine.eval_script(&text, &f) {
                let (st, why) = err_text(&e);
                let st = if st == "fail" { "fail".to_string() } else { st };
                return (st, format!("harness/{f}: {why}"));
            }
        }
    }

    let r = if module { engine.eval_module(&source, &name) } else { engine.eval_script(&source, &name) };
    let r = r.and_then(|_| engine.run_jobs());

    if let Some(phase) = &meta.negative_phase {
        let want = meta.negative_type.clone().unwrap_or_default();
        return match r {
            Err(JsError::Thrown { name, .. }) if name == want => ("pass".into(), String::new()),
            Err(JsError::Syntax(_)) if want == "SyntaxError" && phase == "resolution" => ("pass".into(), String::new()),
            Err(e) => {
                let (st, why) = err_text(&e);
                (st, format!("aștepta {want} ({phase}), a primit {why}"))
            }
            Ok(()) => ("fail".into(), format!("aștepta {want} ({phase}), nu s-a aruncat nimic")),
        };
    }
    if let Err(e) = r {
        return err_text(&e);
    }
    if flag(meta, "async") {
        let printed = &engine.host().printed;
        if printed.contains("Test262:AsyncTestFailure") {
            let line = printed.lines().find(|l| l.contains("AsyncTestFailure")).unwrap_or("");
            return ("fail".into(), line.to_string());
        }
        if !printed.contains("Test262:AsyncTestComplete") {
            return ("fail".into(), "testul async nu s-a încheiat".into());
        }
    }
    ("pass".into(), String::new())
}
