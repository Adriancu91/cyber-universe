//! The html5lib-tests tokenizer suite (tests/html5lib/tokenizer/*.test, MIT): every test in every initial state it
//! names, the tokens compared with the expected ones (parse errors are not compared: only their effect is).
//! Neighbouring character tokens are merged on both sides (their raw text joined).

use cyber_json::Value;
use cyber_web::html::tokenizer::{State, Token, Tokenizer};

/// `\uXXXX` escapes of the "doubleEscaped" tests; None when a lone surrogate is left (Rust strings cannot hold one).
fn unescape(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    let mut units: Vec<u16> = Vec::new();
    while let Some(c) = it.next() {
        if c == '\\' && it.peek() == Some(&'u') {
            it.next();
            let h: String = (0..4).filter_map(|_| it.next()).collect();
            units.push(u16::from_str_radix(&h, 16).ok()?);
            continue;
        }
        if !units.is_empty() {
            out.push_str(&String::from_utf16(&units).ok()?);
            units.clear();
        }
        out.push(c);
    }
    if !units.is_empty() {
        out.push_str(&String::from_utf16(&units).ok()?);
    }
    Some(out)
}

fn state_of(name: &str) -> State {
    match name {
        "Data state" => State::Data,
        "PLAINTEXT state" => State::PlainText,
        "RCDATA state" => State::RcData,
        "RAWTEXT state" => State::RawText,
        "Script data state" => State::ScriptData,
        "CDATA section state" => State::CdataSection,
        _ => panic!("stare necunoscuta: {}", name),
    }
}

/// The tokens in the html5lib JSON form, with neighbouring characters merged.
fn run(input: &str, state: State, last: Option<&str>) -> Vec<String> {
    let mut t = Tokenizer::new(input);
    t.state = state;
    if let Some(l) = last {
        t.last_start_tag = l.to_string();
    }
    if state == State::CdataSection {
        t.allow_cdata = true;
    }
    let mut out: Vec<String> = Vec::new();
    let mut chars = String::new();
    loop {
        let tok = t.next_token();
        if let Token::Chars(s) = &tok {
            chars.push_str(s);
            continue;
        }
        if !chars.is_empty() {
            out.push(format!("Character {}", chars));
            chars.clear();
        }
        match tok {
            Token::Eof => break,
            Token::StartTag(tag) => {
                let mut a: Vec<String> = tag.attrs.iter().map(|a| format!("{:?}={:?}", a.name, a.value)).collect();
                a.sort();
                out.push(format!("StartTag {:?} [{}]{}", tag.name, a.join(" "), if tag.self_closing { " /" } else { "" }));
            }
            Token::EndTag(tag) => out.push(format!("EndTag {:?}", tag.name)),
            Token::Comment(c) => out.push(format!("Comment {:?}", c)),
            Token::Doctype(d) => out.push(format!("DOCTYPE {:?} {:?} {:?} {}", d.name, d.public_id, d.system_id, !d.force_quirks)),
            Token::Chars(_) => unreachable!(),
        }
    }
    out
}

fn expected(v: &Value, double: bool) -> Option<Vec<String>> {
    let s = |x: &Value| -> Option<String> {
        let t = x.as_str()?;
        if double { unescape(t) } else { Some(t.to_string()) }
    };
    let opt = |x: &Value| -> Option<Option<String>> { if x.is_null() { Some(None) } else { s(x).map(Some) } };
    let mut out: Vec<String> = Vec::new();
    for tok in v.as_array()? {
        let a = tok.as_array()?;
        let line = match a[0].as_str()? {
            "Character" => format!("Character {}", s(&a[1])?),
            "StartTag" => {
                let mut attrs: Vec<String> = match &a[2] {
                    Value::Object(kv) => kv.iter().map(|(k, v)| Some(format!("{:?}={:?}", if double { unescape(k)? } else { k.clone() }, s(v)?))).collect::<Option<Vec<_>>>()?,
                    _ => Vec::new(),
                };
                attrs.sort();
                let sc = a.get(3).and_then(|x| x.as_bool()).unwrap_or(false);
                format!("StartTag {:?} [{}]{}", s(&a[1])?, attrs.join(" "), if sc { " /" } else { "" })
            }
            "EndTag" => format!("EndTag {:?}", s(&a[1])?),
            "Comment" => format!("Comment {:?}", s(&a[1])?),
            "DOCTYPE" => format!("DOCTYPE {:?} {:?} {:?} {}", opt(&a[1])?, opt(&a[2])?, opt(&a[3])?, a[4].as_bool()?),
            other => panic!("token necunoscut {}", other),
        };
        out.push(line);
    }
    // Merge neighbouring character tokens, as the tokenizer's output is merged.
    let mut merged: Vec<String> = Vec::new();
    let mut chars: Option<String> = None;
    for l in out {
        if let Some(rest) = l.strip_prefix("Character ") {
            chars = Some(chars.unwrap_or_default() + rest);
            continue;
        }
        if let Some(c) = chars.take() {
            merged.push(format!("Character {}", c));
        }
        merged.push(l);
    }
    if let Some(c) = chars.take() {
        merged.push(format!("Character {}", c));
    }
    Some(merged)
}

#[test]
fn html5lib_tokenizer() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/html5lib/tokenizer");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "test")).collect();
    files.sort();
    let (mut pass, mut fail, mut skipped) = (0, 0, 0);
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        // Lone surrogates (\uD800-\uDFFF not in a pair) cannot be in a Rust string: such tests are skipped.
        let text = lone_surrogates_to_marker(&text);
        let doc = cyber_json::parse(&text).unwrap_or_else(|e| panic!("{}: {:?}", f.display(), e));
        // "xmlViolationTests" check the coercion to XML-compatible text, which an HTML browser does not do.
        let tests = doc.get("tests").and_then(|t| t.as_array()).unwrap_or(&[]);
        for t in tests {
            let double = t.get("doubleEscaped").and_then(|x| x.as_bool()).unwrap_or(false);
            let raw = t.get("input").and_then(|x| x.as_str()).unwrap();
            let input = if double { unescape(raw) } else { Some(raw.to_string()) };
            let exp = expected(t.get("output").unwrap(), double);
            let (Some(input), Some(exp)) = (input, exp) else {
                skipped += 1;
                continue;
            };
            if input.contains('\u{E000}') || exp.iter().any(|l| l.contains("\\u{e000}")) {
                skipped += 1;
                continue;
            }
            let states: Vec<String> = match t.get("initialStates").and_then(|x| x.as_array()) {
                Some(a) => a.iter().map(|x| x.as_str().unwrap().to_string()).collect(),
                None => vec!["Data state".to_string()],
            };
            let last = t.get("lastStartTag").and_then(|x| x.as_str());
            for st in states {
                let got = run(&input, state_of(&st), last);
                if got == exp {
                    pass += 1;
                } else {
                    fail += 1;
                    if fail <= 25 {
                        eprintln!("PICA {} [{}] {:?}\n  vrut: {:?}\n  avut: {:?}", f.file_name().unwrap().to_string_lossy(), st, input, exp, got);
                    }
                }
            }
        }
    }
    eprintln!("tokenizator html5lib: {} trec, {} pica, {} sarite (surogate singure)", pass, fail, skipped);
    assert!(fail == 0, "{} teste ale tokenizatorului pica", fail);
}

fn lone_surrogates_to_marker(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let hex = |i: usize| -> Option<u32> {
        if i + 6 <= b.len() && b[i] == '\\' && b[i + 1] == 'u' {
            u32::from_str_radix(&b[i + 2..i + 6].iter().collect::<String>(), 16).ok()
        } else {
            None
        }
    };
    while i < b.len() {
        // An escaped backslash is copied as it is (so "\\uD800" in a doubleEscaped string stays text).
        if b[i] == '\\' && i + 1 < b.len() && b[i + 1] == '\\' {
            out.push_str("\\\\");
            i += 2;
            continue;
        }
        if let Some(h) = hex(i) {
            if (0xD800..0xDC00).contains(&h) && hex(i + 6).is_some_and(|l| (0xDC00..0xE000).contains(&l)) {
                out.extend(&b[i..i + 12]);
                i += 12;
                continue;
            }
            if (0xD800..0xE000).contains(&h) {
                out.push_str("\\uE000");
                i += 6;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}
