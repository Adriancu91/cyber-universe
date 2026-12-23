//! The protocol: the forms given by the specification, then broken requests.
use cyber_json::{Value, parse};
use cyber_punte::{mcp::*, *};

struct Small {
    wrote: Vec<(String, Vec<u8>)>,
    calls: std::cell::Cell<u32>,
    now: u64,
    power: Vec<Power>,
}
impl Host for Small {
    fn now_s(&self) -> u64 { self.now }
    fn busy(&self) -> bool { self.calls.set(self.calls.get() + 1); false }
    fn is_secret(&self, _: &str) -> bool { false }
    fn status(&self) -> String { "os-786, liber".into() }
    fn card(&self) -> String { "placa video: LIPSESTE".into() }
    fn kind(&self, p: &str) -> Option<Kind> {
        match p {
            "/disk/punte" | "/disk/raport" => Some(Kind::Dir),
            "/usb/VERSIUNE" | "/disk/raport/a.bin" => Some(Kind::File),
            _ => self.wrote.iter().any(|w| w.0 == p).then_some(Kind::File),
        }
    }
    fn size(&self, p: &str) -> Result<u64, String> { Ok(self.bytes(p).len() as u64) }
    fn list(&self, _: &str) -> Result<Vec<(String, Kind)>, String> { Ok((0..501).map(|i| (format!("f{i:03}"), Kind::File)).collect()) }
    fn read(&self, p: &str, at: u64, buf: &mut [u8]) -> Result<usize, String> {
        let d = self.bytes(p);
        let n = buf.len().min(d.len() - (at as usize).min(d.len()));
        buf[..n].copy_from_slice(&d[at as usize..][..n]);
        Ok(n)
    }
    fn free(&self, _: &str) -> Result<u64, String> { Ok(u64::MAX) }
    fn create(&mut self, p: &str) -> Result<(), String> { self.wrote.push((p.into(), vec![])); Ok(()) }
    fn append(&mut self, _: &str, _: u64, d: &[u8]) -> Result<(), String> { self.wrote.last_mut().unwrap().1.extend(d); Ok(()) }
    fn rename(&mut self, _: &str, to: &str) -> Result<(), String> { self.wrote.last_mut().unwrap().0 = to.into(); Ok(()) }
    fn remove_unfinished(&mut self, _: &str) -> Result<(), String> { self.wrote.pop(); Ok(()) }
    fn check_row(&self, r: &str, _list: &str) -> Result<(), String> { if r == "paznic" { Ok(()) } else { Err("nu".into()) } }
    fn power(&mut self, what: Power) -> Result<String, String> { self.power.push(what); Ok("repornesc".into()) }
    fn start_list(&mut self, _: &str, sha: &str) -> Result<String, String> { Ok(format!("pornita {}", &sha[..8])) }
    fn queue(&mut self, on: bool) -> Result<String, String> { Ok(if on { "merge".into() } else { "oprita".into() }) }
    fn emergency(&mut self, now: bool, _: &str) -> Result<String, String> { Ok(if now { "acum".into() } else { "sigur".into() }) }
    fn update(&mut self, v: &str) -> Result<String, String> { Ok(format!("actualizez la {v}")) }
    fn start_copy(&mut self, job: CopyJob) -> Result<String, String> { job.run(self).map(|_| "copia a inceput".into()).map_err(|e| e.text()) }
}
impl Small {
    fn bytes(&self, p: &str) -> Vec<u8> {
        match p {
            "/usb/VERSIUNE" => "commit ț\n\"}".into(),
            "/disk/raport/a.bin" => vec![0xff, 0, 1],
            _ => self.wrote.iter().find(|w| w.0 == p).map(|w| w.1.clone()).unwrap_or_default(),
        }
    }
}

fn small() -> Small { Small { wrote: vec![], calls: 0.into(), now: 0, power: vec![] } }
const JSON: (&str, &str) = ("Content-Type", "application/json; charset=utf-8");

fn send(h: &mut Small, headers: &[(&str, &str)], body: &str) -> Response {
    answer(&mut Bridge::new(), h, "os-786", &Request { method: "POST", headers, body: body.as_bytes() })
}
fn old(h: &mut Small, body: &str) -> Response { send(h, &[JSON, ("mcp-protocol-version", LEGACY)], body) }
/// A request by the 2026 rules; `fields` are the params besides `_meta`.
fn new_body(method: &str, fields: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":"a","method":"{method}","params":{{"_meta":{{"io.modelcontextprotocol/protocolVersion":"{MODERN}","io.modelcontextprotocol/clientCapabilities":{{}}}}{fields}}}}}"#)
}
fn result(r: &Response) -> Value {
    assert_eq!(r.status, 200, "{r:?}");
    let v = parse(&r.body).unwrap();
    assert!(v.get("error").is_none(), "{r:?}");
    v.get("result").unwrap().clone()
}
fn code(r: &Response) -> (u16, i64) {
    (r.status, parse(&r.body).unwrap().get("error").unwrap().get("code").unwrap().as_i64().unwrap())
}
fn text<'a>(v: &'a Value, i: usize) -> &'a str { v.get("content").unwrap().at(i).unwrap().get("text").unwrap().as_str().unwrap() }
fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).unwrap().as_str().unwrap() }

#[test]
fn the_2025_opening() {
    let mut h = small();
    for asked in [LEGACY, "2025-06-18", "2099-01-01"] {
        let r = send(&mut h, &[JSON], &format!(r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"{asked}","capabilities":{{}},"clientInfo":{{"name":"c","version":"1"}}}}}}"#));
        let v = result(&r);
        assert_eq!(s(&v, "protocolVersion"), LEGACY);
        assert!(v.get("capabilities").unwrap().get("tools").is_some() && v.get("resultType").is_none());
        assert_eq!(s(v.get("serverInfo").unwrap(), "version"), "os-786");
        assert_eq!(parse(&r.body).unwrap().get("id").unwrap().as_i64(), Some(1));
    }
    assert_eq!(old(&mut h, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), Response { status: 202, body: "".into(), journal: None });
    assert_eq!(old(&mut h, r#"{"jsonrpc":"2.0","id":"123","method":"ping"}"#).body, r#"{"jsonrpc":"2.0","id":"123","result":{}}"#);
    assert_eq!(result(&old(&mut h, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)).get("tools").unwrap().as_array().unwrap().len(), 14);
    assert_eq!(code(&old(&mut h, r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#)), (200, -32601));
    assert_eq!(code(&send(&mut h, &[JSON, ("MCP-Protocol-Version", "1900-01-01")], r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#)), (400, -32022));
}

#[test]
fn the_2026_requests() {
    let mut h = small();
    let head = |m| [JSON, ("MCP-Protocol-Version", MODERN), ("Mcp-Method", m)];
    let v = result(&send(&mut h, &head("server/discover"), &new_body("server/discover", "")));
    assert_eq!((s(&v, "resultType"), s(&v, "cacheScope")), ("complete", "private"));
    assert_eq!(v.get("supportedVersions").unwrap().at(0).unwrap().as_str(), Some(MODERN));
    assert!(v.get("ttlMs").unwrap().as_i64().unwrap() >= 0);
    let v = result(&send(&mut h, &head("tools/list"), &new_body("tools/list", "")));
    assert!(v.get("ttlMs").is_some() && s(&v, "resultType") == "complete");
    let call = new_body("tools/call", r#","name":"stare","arguments":{}"#);
    let named = |n| [JSON, ("MCP-Protocol-Version", MODERN), ("mcp-method", "tools/call"), ("MCP-NAME", n)];
    for name in ["stare", "=?base64?c3RhcmU=?="] {
        let v = result(&send(&mut h, &named(name), &call));
        assert_eq!((text(&v, 0), s(&v, "resultType")), ("os-786, liber", "complete"));
        assert!(v.get("ttlMs").is_none());
    }
    let ran = h.calls.get();
    // Each rule broken on its own; nothing runs.
    for bad in ["scrie", "Stare", "=?base64?!!?=", ""] {
        assert_eq!(code(&send(&mut h, &named(bad), &call)), (400, -32020), "{bad}");
    }
    let full = named("stare");
    for skip in 1..4 {
        let some: Vec<_> = full.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, x)| *x).collect();
        assert_eq!(code(&send(&mut h, &some, &call)), (400, -32020), "without {:?}", full[skip]);
    }
    let twice = [&full[..], &[("Mcp-Name", "scrie")]].concat();
    assert_eq!(code(&send(&mut h, &twice, &call)), (400, -32020));
    assert_eq!(code(&send(&mut h, &full, &call.replace("clientCapabilities", "x"))), (400, -32602));
    assert_eq!(code(&send(&mut h, &full, &call.replace("protocolVersion", "x"))), (400, -32602));
    assert_eq!(code(&send(&mut h, &full, &call.replace(MODERN, LEGACY))), (400, -32020));
    let r = send(&mut h, &[JSON, ("MCP-Protocol-Version", "1900-01-01"), full[2], full[3]], &call.replace(MODERN, "1900-01-01"));
    assert_eq!(code(&r), (400, -32022));
    assert!(r.body.contains(r#""data":{"supported":["2026-07-28","2025-11-25"],"requested":"1900-01-01"}"#), "{}", r.body);
    for gone in ["ping", "resources/list"] {
        assert_eq!(code(&send(&mut h, &head(gone), &new_body(gone, ""))), (404, -32601));
    }
    assert_eq!(h.calls.get(), ran);
}

/// Found by the laboratory's trial (21 Dec): an old client that also sends the 2026 headers is still an old client.
#[test]
fn the_2025_requests_with_the_2026_headers() {
    let mut h = small();
    let head = |m| [JSON, ("MCP-Protocol-Version", LEGACY), ("Mcp-Method", m)];
    let v = result(&send(&mut h, &head("tools/list"), r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#));
    assert!(v.get("tools").is_some() && v.get("resultType").is_none() && v.get("ttlMs").is_none());
    assert_eq!(send(&mut h, &head("ping"), r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#).status, 200);
    let stare = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stare"}}"#;
    let call = head("tools/call");
    let with = |name| [&call[..], &[("Mcp-Name", name)]].concat();
    for good in [call.to_vec(), with("stare")] {
        let v = result(&send(&mut h, &good, stare));
        assert_eq!((text(&v, 0), v.get("resultType").is_none()), ("os-786, liber", true));
    }
    let ran = h.calls.get();
    // A header that says something else than the body: nothing runs.
    for bad in [head("tools/list").to_vec(), with("citeste"), with(""), [with("stare"), vec![("mcp-name", "scrie")]].concat(), [&call[..], &[("mcp-method", "ping")]].concat()] {
        assert_eq!(code(&send(&mut h, &bad, stare)), (400, -32020), "{bad:?}");
    }
    // No version anywhere, or the new one without its `_meta`: refused as before.
    assert_eq!(code(&send(&mut h, &[JSON, call[2]], stare)), (400, -32020));
    assert_eq!(code(&send(&mut h, &[JSON, ("MCP-Protocol-Version", MODERN), call[2]], stare)), (400, -32602));
    assert_eq!(h.calls.get(), ran);
}

fn call(h: &mut Small, tool: &str, args: &str) -> (Value, Option<String>) {
    let r = old(h, &format!(r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"{tool}","arguments":{args}}}}}"#));
    (result(&r), r.journal)
}
fn failed(v: &Value) -> bool { v.get("isError").unwrap().as_bool().unwrap() }

#[test]
fn every_tool_through_the_protocol() {
    let mut h = small();
    let (v, j) = call(&mut h, "citeste", r#"{"cale":"/usb/VERSIUNE"}"#);
    assert_eq!((text(&v, 0), text(&v, 1)), (r#"{"octeti":12,"marime":12,"urmatorul":null,"fel":"text"}"#, "commit ț\n\"}"));
    assert_eq!(j.unwrap(), "citeste \u{b7} /usb/VERSIUNE \u{b7} gata, 12 octeti");
    let (v, _) = call(&mut h, "citeste", r#"{"cale":"/disk/raport/a.bin","de_la":0,"lungime":3}"#);
    assert!(text(&v, 0).contains("base64") && text(&v, 1) == "/wAB");
    let (v, _) = call(&mut h, "listeaza", r#"{"cale":"/disk/raport"}"#);
    let l = parse(text(&v, 0)).unwrap();
    assert_eq!((l.get("total").unwrap().as_i64(), l.get("urmatorul").unwrap().as_i64()), (Some(501), Some(500)));
    let (v, _) = call(&mut h, "listeaza", r#"{"cale":"/disk/raport","de_la":500}"#);
    assert!(parse(text(&v, 0)).unwrap().get("urmatorul").unwrap().is_null());
    let (v, j) = call(&mut h, "scrie", r#"{"cale":"/disk/punte/l.txt","text":"abc"}"#);
    assert!(text(&v, 0).contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad") && !failed(&v));
    assert!(!j.unwrap().contains("abc"));
    let (v, _) = call(&mut h, "scrie", r#"{"cale":"/disk/punte/l.txt","text":"altceva"}"#);
    assert!(failed(&v) && text(&v, 0).contains("exista deja"));
    let (v, _) = call(&mut h, "copiaza", r#"{"din":"/usb/VERSIUNE","in":"/disk/punte/v"}"#);
    assert!(!failed(&v) && text(&v, 0).contains("\"in_lucru\":\"copia a inceput\"") && text(&v, 0).contains("\"octeti\":12"), "{}", text(&v, 0));
    assert_eq!(h.bytes("/disk/punte/v"), h.bytes("/usb/VERSIUNE"));
    let (v, _) = call(&mut h, "lista-verifica", r#"{"text":"paznic\nsterge"}"#);
    assert!(text(&v, 0).contains("PRIMIT   paznic") && text(&v, 0).contains("REFUZAT  sterge"));
    let (v, j) = call(&mut h, "citeste", r#"{"cale":"/usb/github.token"}"#);
    assert!(failed(&v) && text(&v, 0) == "nu exista" && j.unwrap().contains("REFUZAT"));
    let ran = h.calls.get();
    for (tool, args) in [
        ("citeste", "{}"), ("citeste", "null"), ("citeste", r#"{"cale":5}"#), ("citeste", r#"{"cale":"/usb/VERSIUNE","de_la":-1}"#), ("citeste", r#"{"cale":"/usb/VERSIUNE","de_la":1.5}"#),
        ("citeste", r#"{"cale":"/usb/VERSIUNE","de_la":99999999999999999999}"#), ("stare", r#"{"x":1}"#), ("scrie", r#"{"cale":"/disk/punte/a"}"#), ("scrie", r#"{"cale":"/disk/punte/a","cale":"/disk/punte/b","text":""}"#),
    ] {
        let (v, j) = call(&mut h, tool, args);
        assert!(failed(&v) && text(&v, 0).starts_with("cerere gresita") && j.is_some(), "{tool} {args}");
    }
    let r = old(&mut h, r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"sterge","arguments":{}}}"#);
    assert_eq!(code(&r), (200, -32602));
    assert_eq!(h.calls.get(), ran);
}

#[test]
fn the_shown_table_is_the_checked_one() {
    let mut h = small();
    let v = result(&old(&mut h, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#));
    for t in v.get("tools").unwrap().as_array().unwrap() {
        let schema = t.get("inputSchema").unwrap();
        assert_eq!((s(schema, "type"), schema.get("additionalProperties").unwrap().as_bool()), ("object", Some(false)));
        let Some(Value::Object(props)) = schema.get("properties") else { panic!() };
        let args: Vec<String> = props.iter().map(|(k, p)| format!(r#""{k}":{}"#, if s(p, "type") == "integer" { "0" } else { r#""x""# })).collect();
        let (v, _) = call(&mut h, s(t, "name"), &format!("{{{}}}", args.join(",")));
        assert!(!text(&v, 0).contains("argument"), "{}", s(t, "name"));
        let power = ["reporneste", "opreste-calculatorul", "lista-porneste", "opreste-urgent", "actualizeaza"].contains(&s(t, "name"));
        let writes = power || ["scrie", "copiaza", "coada-opreste", "coada-porneste"].contains(&s(t, "name"));
        assert_eq!(t.get("annotations").unwrap().get("readOnlyHint").unwrap().as_bool(), Some(!writes));
        assert_eq!(t.get("annotations").unwrap().get("destructiveHint").unwrap().as_bool(), Some(power), "{}", s(t, "name"));
    }
}

#[test]
fn what_is_not_one_request_is_refused() {
    let mut h = small();
    let ok = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stare"}}"#;
    for m in ["GET", "DELETE", "PUT", "post"] {
        assert_eq!(answer(&mut Bridge::new(), &mut h, "v", &Request { method: m, headers: &[JSON], body: ok.as_bytes() }).status, 405);
    }
    assert_eq!(send(&mut h, &[JSON, ("Origin", "https://claude.ai")], ok).status, 200);
    for o in ["https://claude.ai.rau.ro", "http://claude.ai", "null", ""] {
        assert_eq!(send(&mut h, &[JSON, ("ORIGIN", o)], ok).status, 403, "{o}");
    }
    assert_eq!(send(&mut h, &[JSON, ("Origin", "https://claude.ai"), ("Origin", "https://rau.ro")], ok).status, 403);
    assert_eq!(send(&mut h, &[], ok).status, 415);
    assert_eq!(send(&mut h, &[("content-type", "text/plain")], ok).status, 415);
    assert_eq!(send(&mut h, &[JSON], &" ".repeat(BODY_MAX + 1)).status, 413);
    let ran = h.calls.get();
    for (bad, want) in [
        ("", -32700), ("{", -32700), (&*"[".repeat(5000), -32700), (&*format!("[{ok}]"), -32600), ("{}", -32600), ("5", -32600),
        (r#"{"jsonrpc":"2.0","id":1,"result":{}}"#, -32600), (&*ok.replace("2.0", "1.0"), -32600), (&*ok.replace("\"id\":1", "\"id\":null"), -32600),
        (&*ok.replace("\"id\":1", "\"id\":[1]"), -32600), (&*ok.replace("\"id\":1", "\"id\":1.5"), -32600),
    ] {
        assert_eq!(code(&send(&mut h, &[JSON], bad)), (400, want), "{:.80}", bad);
    }
    assert_eq!(answer(&mut Bridge::new(), &mut h, "v", &Request { method: "POST", headers: &[JSON], body: &[0xff] }).status, 400);
    // A tool called as a notification is not run.
    assert_eq!(send(&mut h, &[JSON], &ok.replace("\"id\":1,", "")).status, 202);
    assert_eq!(h.calls.get(), ran);
}

#[test]
fn the_largest_text_fits_and_the_limit_is_reported() {
    let mut h = small();
    let wide = "\\u021b".repeat(WRITE_MAX / 2); // ț, two bytes each
    let (v, _) = call(&mut h, "scrie", &format!(r#"{{"cale":"/disk/punte/mare","text":"{wide}"}}"#));
    assert!(!failed(&v), "{}", text(&v, 0));
    assert_eq!(h.wrote[0].1.len(), WRITE_MAX);
    let mut b = Bridge::new();
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stare"}}"#;
    let mut go = |h: &mut Small| result(&answer(&mut b, h, "v", &Request { method: "POST", headers: &[JSON], body: body.as_bytes() }));
    for _ in 0..PER_MINUTE { assert!(!failed(&go(&mut h))); }
    assert!(failed(&go(&mut h)));
}

/// One good request with bytes changed, cut and doubled, 100 000 times: always an answer, never a write.
#[test]
fn damaged_requests_never_write() {
    let good = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"citeste","arguments":{"cale":"/usb/VERSIUNE","de_la":0,"lungime":9}}}"#;
    let (mut h, mut b, mut x) = (small(), Bridge::new(), 88172645463325252u64);
    let mut rnd = |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 11) as usize % n };
    let mut fine = 0;
    for i in 0..100_000 {
        h.now = i * 60;
        let mut d = good.as_bytes().to_vec();
        for _ in 0..1 + rnd(3) {
            let at = rnd(d.len());
            match rnd(4) { 0 => d[at] = rnd(256) as u8, 1 => { d.remove(at); } 2 => d.insert(at, b"\"{}[],:0\\"[rnd(9)]), _ => { let e = at + rnd(d.len() - at); d.extend_from_within(at..e); } }
        }
        let r = answer(&mut b, &mut h, "v", &Request { method: "POST", headers: &[JSON], body: &d });
        assert!([200, 202, 400].contains(&r.status));
        if r.status != 202 { parse(&r.body).unwrap(); }
        fine += (r.status == 200) as u32;
    }
    assert!(h.wrote.is_empty() && fine > 5_000, "{fine}");
}

/// P6-578: `reporneste` and `opreste-calculatorul`: the arguments decide what is asked, a wrong one asks nothing.
#[test]
fn restart_and_switch_off_through_the_protocol() {
    let mut h = small();
    for (args, want) in [
        ("{}", Power::Os),
        (r#"{"unde":"os"}"#, Power::Os),
        (r#"{"unde":"windows"}"#, Power::Windows { minutes: 60 }),
        (r#"{"unde":"windows","minute":30}"#, Power::Windows { minutes: 30 }),
    ] {
        let (v, journal) = call(&mut h, "reporneste", args);
        assert!(!failed(&v) && text(&v, 0) == "repornesc", "{args}");
        assert_eq!(h.power.pop(), Some(want), "{args}");
        assert!(journal.unwrap().starts_with("reporneste \u{b7} "));
    }
    let (v, journal) = call(&mut h, "opreste-calculatorul", "{}");
    assert!(!failed(&v) && h.power.pop() == Some(Power::Off));
    assert_eq!(journal.unwrap(), "opreste-calculatorul \u{b7} - \u{b7} gata, pregatit");
    for (tool, args, why) in [
        ("reporneste", r#"{"unde":"bios"}"#, "unde: os sau windows"),
        ("reporneste", r#"{"unde":"Windows"}"#, "unde: os sau windows"),
        ("reporneste", r#"{"minute":30}"#, "minute merge doar cu unde=windows"),
        ("reporneste", r#"{"unde":"windows","minute":5}"#, "minute: intre 10 si 960"),
        ("reporneste", r#"{"unde":"windows","minute":961}"#, "minute: intre 10 si 960"),
        ("reporneste", r#"{"unde":"windows","minute":-1}"#, "un numar trebuie sa fie intreg si pozitiv"),
        ("reporneste", r#"{"cand":"acum"}"#, "argument necunoscut"),
        ("opreste-calculatorul", r#"{"unde":"os"}"#, "argument necunoscut"),
    ] {
        let (v, journal) = call(&mut h, tool, args);
        assert!(failed(&v) && text(&v, 0).ends_with(why), "{args}: {}", text(&v, 0));
        assert!(journal.unwrap().contains("REFUZAT"));
    }
    assert!(h.power.is_empty(), "a wrong request asked for something");
}

/// P6-583 (C-206 p. 5): `placa` takes no argument and gives the host's text as it is.
#[test]
fn the_card_tool() {
    let mut h = small();
    let (v, journal) = call(&mut h, "placa", "{}");
    assert!(!failed(&v));
    assert_eq!(text(&v, 0), "placa video: LIPSESTE");
    assert_eq!(journal.as_deref(), Some("placa \u{b7} - \u{b7} gata"));
    let (v, _) = call(&mut h, "placa", r#"{"x":1}"#);
    assert!(failed(&v));
}
