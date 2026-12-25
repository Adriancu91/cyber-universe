use cyber_telecomanda_schimb::*;
use std::collections::BTreeMap;

/// A folder and a clipboard in memory, as the OS would give them. It also watches what is asked of it.
#[derive(Default)]
struct Os {
    clip: String,
    files: BTreeMap<String, Vec<u8>>,
    part: Option<(u32, Vec<u8>)>,
    open: Option<Vec<u8>>,
    full: bool,
    broken: bool,
    limit: Option<u32>,
}
impl Store for Os {
    fn clipboard(&mut self) -> String {
        self.clip.clone()
    }
    fn set_clipboard(&mut self, text: String) {
        self.clip = text;
    }
    fn clipboard_limit(&self) -> u32 {
        self.limit.unwrap_or(MAX_TEXT)
    }
    fn list(&mut self) -> Vec<(String, u64)> {
        self.files.iter().map(|(n, b)| (n.clone(), b.len() as u64)).collect()
    }
    fn exists(&mut self, name: &str) -> bool {
        assert!(good_name(name), "{name:?}");
        self.files.contains_key(name)
    }
    fn open(&mut self, name: &str) -> Option<u64> {
        assert!(good_name(name) && self.open.is_none(), "{name:?}");
        self.open = Some(self.files.get(name)?.clone());
        self.open.as_ref().map(|b| b.len() as u64)
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        buf.copy_from_slice(&self.open.as_ref().unwrap()[at as usize..][..buf.len()]);
        !self.broken
    }
    fn close(&mut self) {
        assert!(self.open.take().is_some());
    }
    fn create(&mut self, size: u32) -> bool {
        assert!(self.part.is_none() && size <= MAX_FILE);
        if !self.full {
            self.part = Some((size, vec![]));
        }
        !self.full
    }
    fn write(&mut self, bytes: &[u8]) -> bool {
        let p = self.part.as_mut().unwrap();
        p.1.extend_from_slice(bytes);
        assert!(p.1.len() <= p.0 as usize);
        !self.broken
    }
    fn keep(&mut self, name: &str) -> bool {
        let (size, bytes) = self.part.take().unwrap();
        assert!(good_name(name) && bytes.len() == size as usize);
        assert!(self.files.insert(name.into(), bytes).is_none(), "scris peste {name:?}");
        true
    }
    fn discard(&mut self) {
        assert!(self.part.take().is_some());
    }
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3)
        .flat_map(|c| {
            let v = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
            (0..4).map(move |i| if i > c.len() { '=' } else { A[(v >> (18 - 6 * i)) as usize & 63] as char })
        })
        .collect()
}
fn run(x: &mut Exchange, os: &mut Os, line: &str) -> Vec<String> {
    let mut out = vec![];
    x.row(line, os, &mut out).unwrap_or_else(|e| panic!("{line}: {e:?}"));
    out.into_iter().map(|m| String::from_utf8(m).unwrap()).collect()
}
/// Sends `bytes` as the page does; the last answer.
fn put(x: &mut Exchange, os: &mut Os, id: u32, name: Option<&str>, bytes: &[u8]) -> String {
    let what = name.map_or(format!("text {}", bytes.len()), |n| format!("fisier {} {n}", bytes.len()));
    run(x, os, &format!("pune {id} {what}"));
    for (i, p) in bytes.chunks(PIECE_IN).enumerate() {
        run(x, os, &format!("b {id} {} {}", i * PIECE_IN, base64(p)));
    }
    run(x, os, &format!("capat {id} {:016x}", sum(SUM, bytes))).pop().unwrap_or_default()
}
/// Takes a text or a file as the page does.
fn get(x: &mut Exchange, os: &mut Os, id: u32, what: &str) -> Vec<u8> {
    let head = run(x, os, &format!("ia {id} {what}")).pop().unwrap();
    let size: usize = head.strip_prefix(&format!("INC {id} ")).unwrap_or_else(|| panic!("{head}")).parse().unwrap();
    let mut all = vec![];
    loop {
        let Some(m) = x.next(os) else {
            assert!(!x.ready());
            run(x, os, &format!("pana {id} {}", all.len() + 10_000));
            continue;
        };
        if let Some(b) = m.strip_prefix(b"BUC ") {
            assert_eq!((&b[..4], &b[4..8]), (&id.to_le_bytes()[..], &(all.len() as u32).to_le_bytes()[..]));
            all.extend_from_slice(&b[8..]);
        } else {
            assert_eq!(String::from_utf8(m).unwrap(), format!("SUM {id} {:016x}", sum(SUM, &all)));
            assert_eq!(all.len(), size);
            return all;
        }
    }
}

#[test]
fn the_examples_in_the_document() {
    let (mut x, mut os) = (Exchange::new(), Os::default());
    assert_eq!(run(&mut x, &mut os, "pune 1 fisier 5 notă.txt"), ["PRI 1 0"]);
    assert_eq!(run(&mut x, &mut os, "b 1 0 c2FsdXQ="), ["PRI 1 5"]);
    assert_eq!(run(&mut x, &mut os, "capat 1 bb1c3a0d8ee1950e"), ["GTA 1 notă.txt"]);
    assert_eq!(os.files["notă.txt"], b"salut");
    assert_eq!(run(&mut x, &mut os, "lista"), ["LIS 5 notă.txt\n"]);
    assert_eq!(run(&mut x, &mut os, "ia 2 fisier notă.txt"), ["INC 2 5"]);
    assert!(x.next(&mut os).is_none());
    assert_eq!(run(&mut x, &mut os, "pana 2 5"), [""; 0]);
    assert_eq!(x.next(&mut os).unwrap(), b"BUC \x02\0\0\0\0\0\0\0salut");
    assert_eq!(x.next(&mut os).unwrap(), b"SUM 2 bb1c3a0d8ee1950e");
    assert!(!x.ready() && os.open.is_none());
}

#[test]
fn text_and_files_come_and_go_whole() {
    let (mut x, mut os) = (Exchange::new(), Os::default());
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    for size in [0, 1, 2, 3, 2999, 3000, 3001, 4080, 4081, 1_000_003] {
        let bytes: Vec<u8> = (0..size).map(|i: usize| (i * i / 7 + i / 251) as u8).collect();
        let name = format!("fișier {size}.bin");
        assert_eq!(put(&mut x, &mut os, next(), Some(&name), &bytes), format!("GTA {} {name}", x.last()));
        assert_eq!(os.files[&name], bytes);
        assert!(get(&mut x, &mut os, next(), &format!("fisier {name}")) == bytes);
        assert!(os.part.is_none() && os.open.is_none());
    }
    for text in ["", "a", "un rând\nalt rând\tși 🚀 ăâîșț", &"țară\n".repeat(30_000)] {
        assert_eq!(put(&mut x, &mut os, next(), None, text.as_bytes()), format!("GTA {}", x.last()));
        assert_eq!(os.clip, text);
        assert_eq!(get(&mut x, &mut os, next(), "text"), text.as_bytes());
    }
}

#[test]
fn nothing_is_written_over_another_file() {
    let (mut x, mut os) = (Exchange::new(), Os::default());
    let long = format!("{}.tar", "ț".repeat(58));
    let mut id = 0;
    for (name, want) in [("a.txt", "a.txt"), ("a.txt", "a (2).txt"), ("a.txt", "a (3).txt"), ("fara", "fara"), ("fara", "fara (2)"), (&long, &long)] {
        id += 1;
        assert_eq!(put(&mut x, &mut os, id, Some(name), name.as_bytes()), format!("GTA {id} {want}"));
    }
    let last = put(&mut x, &mut os, id + 1, Some(&long), b"doi");
    assert!(last.ends_with("ț (2).tar") && os.files.len() == 7 && os.files.keys().all(|n| good_name(n)));
}

#[test]
fn only_plain_names() {
    let (mut x, mut os) = (Exchange::new(), Os::default());
    let long = "a".repeat(121);
    for (i, name) in ["", ".", "..", "../a", "a/b", "a\\b", "c:a", ".ascuns", " a", "a ", "a.", "a\tb", "a\0", "a\u{7f}", "a*", "a?", "a|b", "<a>", "\"", &long].iter().enumerate() {
        let id = 2 * i as u32;
        assert!(!good_name(name), "{name:?}");
        assert_eq!(run(&mut x, &mut os, &format!("pune {} fisier 3 {name}", id + 1)), [format!("NUA {} nume nepermis", id + 1)]);
        assert_eq!(run(&mut x, &mut os, &format!("ia {} fisier {name}", id + 2)), [format!("NUA {} nume nepermis", id + 2)]);
    }
    for name in ["a", "Raport final (2).odt", "ăâîșț 🚀.txt", "a..b", "a - b_c,d;e=f'g&h", &long[1..]] {
        assert!(good_name(name), "{name:?}");
    }
}

#[test]
fn what_goes_wrong_leaves_nothing_behind() {
    let (mut x, mut os) = (Exchange::new(), Os::default());
    os.files.insert("a".into(), vec![7; 9000]);
    run(&mut x, &mut os, "pune 1 fisier 6 b");
    assert_eq!(run(&mut x, &mut os, "pune 2 fisier 6 c"), ["NUA 2 altceva e pe drum spre OS"]);
    run(&mut x, &mut os, "b 1 0 AAAA");
    assert_eq!(run(&mut x, &mut os, "capat 1 0000000000000000"), ["NUA 1 nu a ajuns intreg"]);
    assert!(os.part.is_none());
    // Pieces of something that ended are passed over.
    assert_eq!(run(&mut x, &mut os, "b 1 3 AAAA"), [""; 0]);
    run(&mut x, &mut os, "pune 3 fisier 6 b");
    assert_eq!(run(&mut x, &mut os, "b 3 3 AAAA"), ["NUA 3 bucata nu e la locul ei"]);
    run(&mut x, &mut os, "pune 4 fisier 2 b");
    assert_eq!(run(&mut x, &mut os, "b 4 0 AAAA"), ["NUA 4 bucata nu e la locul ei"]);
    run(&mut x, &mut os, "pune 5 fisier 3 b");
    run(&mut x, &mut os, "b 5 0 AAAA");
    assert_eq!(run(&mut x, &mut os, "capat 5 0000000000000000"), ["NUA 5 nu a ajuns intreg"]);
    run(&mut x, &mut os, "pune 6 fisier 3 b");
    run(&mut x, &mut os, "lasa 6");
    assert!(os.part.is_none());
    os.full = true;
    assert_eq!(run(&mut x, &mut os, "pune 7 fisier 3 b"), ["NUA 7 nu e loc pe disc"]);
    os.full = false;
    assert_eq!(run(&mut x, &mut os, &format!("pune 8 fisier {} b", MAX_FILE + 1)), ["NUA 8 prea mare, cel mult 67108864"]);
    assert_eq!(run(&mut x, &mut os, &format!("pune 9 text {}", MAX_TEXT + 1)), ["NUA 9 prea mare, cel mult 262144"]);
    assert_eq!(run(&mut x, &mut os, "ia 10 fisier nu"), ["NUA 10 nu exista"]);
    // Not text, or with characters no clipboard should have.
    os.clip = "vechi".into();
    for (i, b) in [&b"\xff\xfe"[..], b"a\x1b[0m", b"a\0"].iter().enumerate() {
        let id = 11 + i as u32;
        assert_eq!(put(&mut x, &mut os, id, None, b), format!("NUA {id} nu e text"));
    }
    assert_eq!(os.clip, "vechi");
    // The disk gives up on the way.
    run(&mut x, &mut os, "pune 20 fisier 3 b");
    run(&mut x, &mut os, "ia 21 fisier a");
    assert_eq!(run(&mut x, &mut os, "ia 22 fisier a"), ["NUA 22 altceva e pe drum spre pagina"]);
    // A text does not wait behind a file, in either direction.
    os.clip = "vechi".into();
    assert_eq!(get(&mut x, &mut os, 23, "text"), b"vechi");
    assert_eq!(put(&mut x, &mut os, 24, None, b"nou"), "GTA 24");
    assert!(os.part.is_some() && os.open.is_some());
    run(&mut x, &mut os, "pana 21 9000");
    os.broken = true;
    assert_eq!(run(&mut x, &mut os, "b 20 0 AAAA"), ["NUA 20 nu am putut scrie fisierul"]);
    assert_eq!(x.next(&mut os).unwrap(), b"NUA 21 nu am putut citi fisierul");
    os.broken = false;
    // The control ends with both on their way.
    run(&mut x, &mut os, "pune 30 fisier 3 b");
    run(&mut x, &mut os, "ia 31 fisier a");
    run(&mut x, &mut os, "pune 32 text 3");
    run(&mut x, &mut os, "ia 33 text");
    x.release(&mut os);
    assert!(os.part.is_none() && os.open.is_none() && !x.ready() && os.files.len() == 1);
}

#[test]
fn a_bad_row_changes_nothing() {
    let (mut x, mut os) = (Exchange::new(), Os::default());
    run(&mut x, &mut os, "pune 5 fisier 3 b");
    let big = format!("b 5 0 {}", base64(&[0; 3001]));
    for (line, why) in [
        ("", Error::Kind), ("m 1", Error::Kind), ("lista 1", Error::Kind), ("ia", Error::Form), ("ia 6", Error::Form), ("ia 6 dosar", Error::Form),
        ("ia 6 text a", Error::Form), ("ia 6 fisier", Error::Form), ("ia 5 text", Error::Form), ("ia +6 text", Error::Form), ("ia -1 text", Error::Form),
        ("pune 6 text", Error::Form), ("pune 6 text 3 a", Error::Form), ("pune 6 fisier 3", Error::Form), ("pune 6 fisier a b", Error::Form),
        ("pana 5", Error::Form), ("pana 5 1 2", Error::Form), ("b 5 0", Error::Form), ("b 5 0 ", Error::Form), ("b 5 0 AAA", Error::Form),
        ("b 5 0 A===", Error::Form), ("b 5 0 AA=A", Error::Form), ("b 5 0 AB==", Error::Form), ("b 5 0 AA A", Error::Form), ("b 5 0 AAA-", Error::Form), (&big, Error::Form),
        ("capat 5", Error::Form), ("capat 5 00", Error::Form), ("capat 5 +000000000000000", Error::Form), ("capat 5 000000000000000A", Error::Form), ("lasa", Error::Form), ("lasa 5 5", Error::Form),
    ] {
        let mut out = vec![];
        assert_eq!(x.row(line, &mut os, &mut out), Err(why), "{line}");
        assert!(out.is_empty() && x.last() == 5, "{line}");
    }
    run(&mut x, &mut os, "b 5 0 AAAA");
    assert_eq!(run(&mut x, &mut os, &format!("capat 5 {:016x}", sum(SUM, &[0; 3]))), ["GTA 5 b"]);
}

/// C8: a million rows, good ones with characters changed, cut or added. The checks are in `Os`: no other name than a plain
/// one, never over a file, one file begun at a time and each of them kept or discarded.
#[test]
fn a_million_broken_rows() {
    let good = ["lista", "ia 1 text", "ia 1 fisier a", "pana 1 9000", "pune 1 text 3", "pune 1 fisier 3 a.b", "pune 1 fisier 0 ../a", "b 1 0 AAAA", "capat 1 d94972186a5a6f1c", "lasa 1"];
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut below = move |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 16) as usize % n
    };
    let (mut x, mut os) = (Exchange::new(), Os::default());
    let (mut done, mut kept, mut sent) = (0, 0, 0);
    let end = format!("{:016x}", sum(SUM, &[0; 3]));
    let (mut up, mut down) = (0, 0);
    for n in 0..1_000_000u32 {
        if n % 1000 == 0 {
            x.release(&mut os);
            assert!(os.part.is_none() && os.open.is_none());
            kept += os.files.len().saturating_sub(1);
            (x, os) = (Exchange::new(), Os::default());
            os.files.insert("a".into(), vec![1; 9000]);
        }
        let mut f: Vec<String> = good[below(good.len())].split(' ').map(String::from).collect();
        if f.len() > 1 && below(8) > 0 {
            // The number that is due: a new one to begin, else the one of what is going on in that direction.
            let id = match f[0].as_str() {
                "ia" | "pune" => x.last() + 1,
                "pana" => down,
                _ => up,
            };
            f[1] = id.to_string();
        }
        if f[0] == "capat" {
            f[2] = end.clone();
        }
        let mut line: Vec<char> = f.join(" ").chars().collect();
        for _ in 0..below(5) / 2 {
            let at = below(line.len().max(1)).min(line.len());
            match below(3) {
                0 if at < line.len() => line[at] = [' ', '0', '9', '/', '.', 'Z', 'ț', '\0'][below(8)],
                1 if at < line.len() => { line.remove(at); }
                _ => line.insert(at, [' ', '1', 'A', '\\', '='][below(5)]),
            }
        }
        let before = x.last();
        let mut out = vec![];
        done += usize::from(x.row(&line.iter().collect::<String>(), &mut os, &mut out).is_ok());
        if x.last() != before {
            let (new, what) = (x.last(), if f[0] == "ia" { &mut down } else { &mut up });
            // Begun, not refused.
            if out.first().is_some_and(|m| !m.starts_with(b"NUA")) {
                *what = new;
            }
        }
        for _ in 0..below(3) {
            sent += usize::from(x.next(&mut os).is_some());
        }
    }
    println!("randuri facute {done}, fisiere pastrate {kept}, bucati trimise {sent}");
    assert!(done > 300_000 && kept > 1000 && sent > 30_000);
}

/// An OS whose clipboard takes less than the protocol allows: a text that does not fit is refused whole, before it is sent.
#[test]
fn a_smaller_clipboard() {
    let (mut x, mut os) = (Exchange::new(), Os { limit: Some(65536), ..Os::default() });
    let fits = vec![b'a'; 65536];
    assert_eq!(put(&mut x, &mut os, 1, None, &fits), "GTA 1");
    assert_eq!(os.clip.len(), 65536);
    assert_eq!(run(&mut x, &mut os, "pune 2 text 65537"), ["NUA 2 prea mare, cel mult 65536"]);
    assert_eq!(os.clip.len(), 65536);
    // A file is not a copied text.
    assert_eq!(run(&mut x, &mut os, "pune 3 fisier 65537 a"), ["PRI 3 0"]);
    // A limit above the protocol's changes nothing.
    os.limit = Some(u32::MAX);
    assert_eq!(run(&mut x, &mut os, "pune 4 text 262145"), ["NUA 4 prea mare, cel mult 262144"]);
}
