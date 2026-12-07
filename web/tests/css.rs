//! The css-parsing-tests suite (tests/css-parsing-tests, Simon Sapin, CC0): the parser's results turned into the
//! suite's JSON form and compared with the expected ones (numbers compared by value).

use cyber_json::Value;
use cyber_web::css::parser::{self, AtRule, Cv, Declaration, Item, ParseError, QualifiedRule};
use cyber_web::css::tokenizer::{Number, Token};

fn s(x: &str) -> Value {
    Value::String(x.into())
}
fn arr(v: Vec<Value>) -> Value {
    Value::Array(v)
}
fn num(n: f64) -> Value {
    Value::Number(format!("{}", n))
}
fn err(kind: &str) -> Value {
    arr(vec![s("error"), s(kind)])
}
fn numv(kind: &str, n: &Number) -> Vec<Value> {
    vec![s(kind), s(&n.repr), num(n.value), s(if n.int { "integer" } else { "number" })]
}

fn token(t: &Token) -> Value {
    match t {
        Token::Ident(x) => arr(vec![s("ident"), s(x)]),
        Token::Function(x) => arr(vec![s("function"), s(x)]),
        Token::AtKeyword(x) => arr(vec![s("at-keyword"), s(x)]),
        Token::Hash(x, id) => arr(vec![s("hash"), s(x), s(if *id { "id" } else { "unrestricted" })]),
        Token::Str(x) => arr(vec![s("string"), s(x)]),
        Token::BadString => err("bad-string"),
        Token::Url(x) => arr(vec![s("url"), s(x)]),
        Token::BadUrl => err("bad-url"),
        Token::Delim(c) => s(&c.to_string()),
        Token::Number(n) => arr(numv("number", n)),
        Token::Percentage(n) => arr(numv("percentage", n)),
        Token::Dimension(n, u) => {
            let mut v = numv("dimension", n);
            v.push(s(u));
            arr(v)
        }
        Token::UnicodeRange(a, b) => arr(vec![s("unicode-range"), num(*a as f64), num(*b as f64)]),
        Token::IncludeMatch => s("~="),
        Token::DashMatch => s("|="),
        Token::PrefixMatch => s("^="),
        Token::SuffixMatch => s("$="),
        Token::SubstringMatch => s("*="),
        Token::Column => s("||"),
        Token::Whitespace => s(" "),
        Token::Cdo => s("<!--"),
        Token::Cdc => s("-->"),
        Token::Colon => s(":"),
        Token::Semicolon => s(";"),
        Token::Comma => s(","),
        Token::CloseSquare => err("]"),
        Token::CloseParen => err(")"),
        Token::CloseCurly => err("}"),
        Token::OpenSquare | Token::OpenParen | Token::OpenCurly => unreachable!(),
        Token::EofError(k) => err(k),
    }
}

fn cv(c: &Cv) -> Value {
    match c {
        Cv::Token(t) => token(t),
        Cv::Function(n, inner) => {
            let mut v = vec![s("function"), s(n)];
            v.extend(inner.iter().map(cv));
            arr(v)
        }
        Cv::Block(b, inner) => {
            let mut v = vec![s(match b {
                '{' => "{}",
                '[' => "[]",
                _ => "()",
            })];
            v.extend(inner.iter().map(cv));
            arr(v)
        }
    }
}
fn cvs(v: &[Cv]) -> Value {
    arr(v.iter().map(cv).collect())
}

fn at(r: &AtRule) -> Value {
    arr(vec![s("at-rule"), s(&r.name), cvs(&r.prelude), r.block.as_ref().map_or(Value::Null, |b| cvs(b))])
}
fn qr(r: &QualifiedRule) -> Value {
    arr(vec![s("qualified rule"), cvs(&r.prelude), cvs(&r.block)])
}
fn decl(d: &Declaration) -> Value {
    arr(vec![s("declaration"), s(&d.name), cvs(&d.value), Value::Bool(d.important)])
}
fn item(i: &Item) -> Value {
    match i {
        Item::At(r) => at(r),
        Item::Qualified(r) => qr(r),
        Item::Decl(d) => decl(d),
        Item::Error => err("invalid"),
    }
}
fn items(v: &[Item]) -> Value {
    arr(v.iter().map(item).collect())
}
fn perr(e: ParseError) -> Value {
    err(match e {
        ParseError::Empty => "empty",
        ParseError::Invalid => "invalid",
        ParseError::ExtraInput => "extra-input",
    })
}

/// Equality with numbers compared by value.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap());
            (x - y).abs() <= 1e-6 * x.abs().max(1.0)
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        _ => a == b,
    }
}

fn show(v: &Value) -> String {
    let mut o = String::new();
    v.write_to(&mut o);
    o
}

fn run(file: &str, f: impl Fn(&str) -> Value) {
    let text = std::fs::read_to_string(format!("tests/css-parsing-tests/{}", file)).unwrap();
    let all = cyber_json::parse(&text).unwrap();
    let list = all.as_array().unwrap();
    let (mut pass, mut fail) = (0, 0);
    for pair in list.chunks(2) {
        let input = pair[0].as_str().unwrap();
        let got = f(input);
        if same(&got, &pair[1]) {
            pass += 1;
        } else {
            fail += 1;
            if fail <= 5 {
                eprintln!("{}: {:?}\n  astept {}\n  am     {}", file, input, show(&pair[1]), show(&got));
            }
        }
    }
    eprintln!("{}: {} trec, {} nu", file, pass, fail);
    assert_eq!(fail, 0, "{}", file);
}

#[test]
fn component_value_list() {
    run("component_value_list.json", |i| cvs(&parser::parse_component_values_with(i, true)));
}

#[test]
fn one_component_value() {
    run("one_component_value.json", |i| match parser::parse_component_value_with(i, true) {
        Ok(c) => cv(&c),
        Err(e) => perr(e),
    });
}

#[test]
fn declaration_list() {
    run("declaration_list.json", |i| items(&parser::parse_declaration_list(i)));
}

#[test]
fn one_declaration() {
    run("one_declaration.json", |i| match parser::parse_declaration(i) {
        Ok(d) => decl(&d),
        Err(e) => perr(e),
    });
}

#[test]
fn rule_list() {
    run("rule_list.json", |i| items(&parser::parse_rule_list(i)));
}

#[test]
fn stylesheet() {
    run("stylesheet.json", |i| items(&parser::parse_stylesheet(i)));
}

#[test]
fn one_rule() {
    run("one_rule.json", |i| match parser::parse_rule(i) {
        Ok(r) => item(&r),
        Err(e) => perr(e),
    });
}

#[test]
fn blocks_contents() {
    run("blocks_contents.json", |i| items(&parser::parse_block_contents(i)));
}
