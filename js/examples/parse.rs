//! Parser checks.
//! `cargo run --release --example parse -- [--module] <file> ...` prints the syntax errors of files;
//! `cargo run --release --example parse -- --t262 <test262 folder>` parses every counted test262 file in its modes
//! and lists the valid files the parser rejects (false SyntaxErrors) and the parse-negative files it accepts.
use cyber_js::{Engine, Host, JsError, Limits};
struct H;
impl Host for H {}

fn check(src: &str, module: bool) -> Result<(), JsError> {
    let r = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn({
            let src = src.to_string();
            move || Engine::new(H, Limits::default()).check_syntax(&src, module)
        })
        .unwrap()
        .join();
    r.unwrap_or(Err(JsError::Unsupported("panic".into())))
}

fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(d).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "js") && !p.to_string_lossy().contains("_FIXTURE") { out.push(p) }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::panic::set_hook(Box::new(|_| {}));
    if args.first().map(|s| s.as_str()) == Some("--t262") {
        let root = std::path::PathBuf::from(&args[1]);
        let mut files = Vec::new();
        for d in ["language", "built-ins", "annexB"] { walk(&root.join("test").join(d), &mut files); }
        files.sort();
        let (mut false_err, mut false_ok, mut panics, mut neg) = (0, 0, 0, 0);
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap_or_default();
            let flags = src.find("flags:").map(|i| &src[i..i + src[i..].find('\n').unwrap_or(0)]).unwrap_or("");
            let module = flags.contains("module");
            let negative_parse = src.contains("phase: parse");
            let modes: Vec<bool> = if module || flags.contains("raw") || flags.contains("noStrict") { vec![false] } else if flags.contains("onlyStrict") { vec![true] } else { vec![false, true] };
            let rel = f.strip_prefix(&root).unwrap().display();
            for strict in modes {
                let s = if strict { format!("\"use strict\";\n{src}") } else { src.clone() };
                let r = check(&s, module);
                match (&r, negative_parse) {
                    (Err(JsError::Unsupported(m)), _) if m == "panic" => { panics += 1; println!("PANIC {rel}"); }
                    (Err(JsError::Syntax(m)), false) => { false_err += 1; println!("FALSE-ERR {rel} [{}] {m}", if strict {"strict"} else {"sloppy"}); }
                    (Ok(()), true) => { false_ok += 1; println!("FALSE-OK {rel} [{}]", if strict {"strict"} else {"sloppy"}); }
                    (Err(JsError::Syntax(_)), true) => { neg += 1; }
                    _ => {}
                }
            }
        }
        println!("files {} false-errors {false_err} false-accepts {false_ok} panics {panics} negatives-ok {neg}", files.len());
        return;
    }
    let mut module = false;
    for a in args {
        if a == "--module" { module = true; continue; }
        let src = std::fs::read_to_string(&a).unwrap_or_default();
        match check(&src, module) {
            Ok(()) => println!("OK   {a}"),
            Err(err) => println!("ERR  {a}: {err:?}"),
        }
    }
}
