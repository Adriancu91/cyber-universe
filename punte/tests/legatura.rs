//! The link's form: the proofs against values computed elsewhere, the pieces however they are cut, and what must close it.
use cyber_punte::legatura::*;
use cyber_punte::mcp::BODY_MAX;

const KEY: &[u8] = b"o-cheie-de-proba-cu-destule-caractere";

fn all(r: &mut Reader) -> Result<Vec<Said>, &'static str> {
    let mut out = Vec::new();
    while let Some(s) = r.next()? {
        out.push(s);
    }
    Ok(out)
}

#[test]
fn the_proofs_are_plain_hmac_and_differ_by_side_and_nonce() {
    let (r, o) = ([1u8; 32], [2u8; 32]);
    // python3: hmac.new(KEY, b"cyber-punte/1 os\0" + b"\1"*32 + b"\2"*32, "sha256").hexdigest(), and with "releu".
    let line = os_line(KEY, &r, &o);
    assert_eq!(line, format!("OS {} {}\n", "02".repeat(32), "caeba9565924dbe8c065cbf4b09b11ab9726958ffaeade5d3aacc1af5e55e507"));
    let hex: String = relay_proof(KEY, &r, &o).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "4f988cd1b208ec2efcefed3556c83c51bc24a4e8ad18cf9b2256d3f477bc5813");
    assert_ne!(os_proof(KEY, &r, &o), relay_proof(KEY, &r, &o));
    assert_ne!(os_proof(KEY, &r, &o), os_proof(KEY, &o, &r));
    assert_ne!(os_proof(KEY, &r, &o), os_proof(b"alta-cheie-de-proba-cu-destule-carac", &r, &o));
}

#[test]
fn a_key_file() {
    assert_eq!(key(b"  0123456789abcdef0123456789abcdef\r\n"), Some(&b"0123456789abcdef0123456789abcdef"[..]));
    for bad in [&b""[..], b"0123456789abcdef0123456789abcde", b"0123456789abcdef 0123456789abcdef", &[b'a'; 257], "0123456789abcdef0123456789abcdeș".as_bytes()] {
        assert_eq!(key(bad), None);
    }
}

#[test]
fn the_same_pieces_however_the_bytes_are_cut() {
    let nonce = "ab".repeat(32);
    let mut bytes = format!("ASTEPT {nonce}\nRELEU {nonce}\nping\r\nNOU ceva\npong\nCERERE 7 16 5\n").into_bytes();
    bytes.extend_from_slice(b"POST\nAccept: a\n\nb\n\x00\xffCERERE 4294967295 0 0\nping\n");
    let want = vec![
        Said::Wait([0xab; 32]),
        Said::Relay([0xab; 32]),
        Said::Ping,
        Said::Other,
        Said::Pong,
        Said::Request { number: 7, head: b"POST\nAccept: a\n\n".to_vec(), body: b"b\n\x00\xffC".to_vec() },
    ];
    for step in [1, 2, 7, 1000] {
        let mut r = Reader::new();
        r.trust();
        let mut got = Vec::new();
        for piece in bytes[..bytes.len()].chunks(step) {
            r.feed(piece);
            // The body takes the first letter of the next word on purpose, so what follows is read from `ERERE`.
            got.extend(all(&mut r).unwrap());
        }
        assert_eq!(got[..want.len()], want[..], "bucati de {step}");
        assert_eq!(got[want.len()..], [Said::Other, Said::Ping]);
        assert!(!r.partial());
    }
}

#[test]
fn nothing_is_asked_before_the_proofs() {
    let mut r = Reader::new();
    r.feed(b"CERERE 1 0 0\n");
    assert!(r.next().is_err());
}

#[test]
fn what_closes_the_link() {
    let big = format!("CERERE 1 5 {}\n", BODY_MAX + 1);
    let head = format!("CERERE 1 {} 5\n", HEAD_MAX + 1);
    let long = "x".repeat(200);
    for bad in [&big, &head, &long, "CERERE 1 5\n", "CERERE -1 5 5\n", "CERERE +1 5 5\n", "CERERE 1 5 99999999999999999999\n", "ASTEPT\n", "ASTEPT ab\n", &format!("RELEU {}\n", "zz".repeat(32)), &format!("RELEU {}\n", "é".repeat(32))] {
        let mut r = Reader::new();
        r.trust();
        r.feed(bad.as_bytes());
        assert!(all(&mut r).is_err(), "{:?}", &bad[..bad.len().min(40)]);
    }
    let mut r = Reader::new();
    r.trust();
    r.feed(format!("CERERE 1 {HEAD_MAX} {BODY_MAX}\n").as_bytes());
    assert_eq!(r.next(), Ok(None));
    assert!(r.partial());
}

#[test]
fn heads() {
    let (m, h) = super_head("POST\nContent-Type: application/json\nMcp-Name:  stare \n").unwrap();
    assert_eq!((m.as_str(), h.len()), ("POST", 2));
    assert_eq!(h[1], ("Mcp-Name".into(), "stare".into()));
    assert_eq!(super_head("GET\n").unwrap().1.len(), 0);
    let many = format!("POST\n{}", "a: b\n".repeat(101));
    for bad in ["", "\n", "POST", "post\n", "POST /mcp\n", "POST\nfara doua puncte\n", "POST\nA : b\n", "POST\n: b\n", "POST\nA: b\r\n", "POST\n A: b\n", "POST\nA: b\n\n", &many] {
        assert!(super_head(bad).is_none(), "{:?}", &bad[..bad.len().min(40)]);
    }
}

fn super_head(text: &str) -> Option<(String, Vec<(String, String)>)> {
    head(text.as_bytes()).map(|(m, h)| (m.into(), h.into_iter().map(|(n, v)| (n.into(), v.into())).collect()))
}

#[test]
fn an_answer() {
    assert_eq!(answer(3, 202, ""), b"RASPUNS 3 202 0\n");
    assert_eq!(answer(4, 200, "{\"ă\":1}"), "RASPUNS 4 200 8\n{\"ă\":1}".as_bytes());
}

/// 200 000 pieces of noise, half of them made of the link's own words: an answer or an error, never a panic or a request of a wrong size.
#[test]
fn noise() {
    let mut x = 0x9e3779b97f4a7c15u64;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let words = ["CERERE ", "ASTEPT ", "RELEU ", "1 ", "20 ", "0 ", "\n", "ping\n", "CERERE 1 2 3\n", "ab", " "];
    let mut requests = 0;
    for _ in 0..20_000 {
        let mut r = Reader::new();
        r.trust();
        'link: for _ in 0..10 {
            if rnd() % 2 == 0 {
                r.feed(words[(rnd() % words.len() as u64) as usize].as_bytes());
            } else {
                r.feed(&rnd().to_le_bytes()[..(rnd() % 9) as usize]);
            }
            loop {
                match r.next() {
                    Ok(Some(Said::Request { head: h, body, .. })) => {
                        requests += 1;
                        assert!(h.len() <= HEAD_MAX && body.len() <= BODY_MAX);
                        let _ = head(&h);
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => break 'link,
                }
            }
        }
    }
    assert!(requests > 100, "{requests}");
}
