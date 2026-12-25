use cyber_telecomanda_intrari::*;

fn run(i: &mut Input, line: &str) -> Vec<Event> {
    let mut out = vec![];
    i.row(line, &mut out).unwrap_or_else(|e| panic!("{line}: {e:?}"));
    out
}
fn key(code: &str, down: bool, again: bool, modifiers: u8) -> Event {
    Event::Key { code: code.into(), down, again, modifiers }
}

#[test]
fn the_click_in_the_document() {
    let mut i = Input::new(1920, 1080);
    assert_eq!(run(&mut i, "m 7 300 200 1"), [Event::Move { x: 300, y: 200 }, Event::Button { button: LEFT, down: true }]);
    assert_eq!(run(&mut i, "m 8 300 200 0"), [Event::Button { button: LEFT, down: false }]);
    assert_eq!(i.last(), 8);
}

#[test]
fn a_drag_ends_where_it_was_let_go_and_stays_on_the_screen() {
    let mut i = Input::new(800, 600);
    run(&mut i, "m 1 10 10 1");
    assert_eq!(run(&mut i, "m 2 50 60 1"), [Event::Move { x: 50, y: 60 }]);
    // The place first, then the button.
    assert_eq!(run(&mut i, "m 3 5000 70 0"), [Event::Move { x: 799, y: 70 }, Event::Button { button: LEFT, down: false }]);
    // Two buttons in one row.
    assert_eq!(run(&mut i, "m 4 799 70 6").len(), 2);
}

#[test]
fn keys_repeat_and_are_let_go_once() {
    let mut i = Input::new(800, 600);
    assert_eq!(run(&mut i, "k 1 1 ShiftLeft 1"), [key("ShiftLeft", true, false, SHIFT)]);
    assert_eq!(run(&mut i, "k 2 1 KeyA 1"), [key("KeyA", true, false, SHIFT)]);
    assert_eq!(run(&mut i, "k 3 1 KeyA 1"), [key("KeyA", true, true, SHIFT)]);
    run(&mut i, "m 4 0 0 1");
    assert_eq!(run(&mut i, "sus 5"), [Event::Button { button: LEFT, down: false }, key("KeyA", false, false, 0), key("ShiftLeft", false, false, 0)]);
    assert!(i.keys().is_empty() && i.buttons() == 0);
    assert_eq!(run(&mut i, "k 6 0 KeyA 0"), []);
}

#[test]
fn the_wheel_and_the_text() {
    let mut i = Input::new(800, 600);
    assert_eq!(run(&mut i, "r 1 5 6 0 -240"), [Event::Move { x: 5, y: 6 }, Event::Wheel { dx: 0, dy: -240 }]);
    assert_eq!(run(&mut i, "t 2 ăâîșț  două spații"), [Event::Text("ăâîșț  două spații".into())]);
    assert_eq!(run(&mut i, &format!("t 3 {}", "ț".repeat(200))).len(), 1);
}

#[test]
fn a_bad_row_changes_nothing() {
    let mut i = Input::new(800, 600);
    run(&mut i, "m 5 10 10 1");
    run(&mut i, "k 6 1 KeyA 0");
    let long = format!("t 9 {}", "a".repeat(201));
    let code = format!("k 9 1 {} 0", "A".repeat(25));
    for (line, why) in [
        ("", Error::Kind), ("m", Error::Kind), ("x 9 1", Error::Kind), ("control", Error::Kind), ("m ", Error::Form),
        ("m 9", Error::Form), ("m 9 1 1", Error::Form), ("m 9 1 1 8", Error::Form), ("m 9 1 1 0 0", Error::Form),
        ("m 9 -1 1 0", Error::Form), ("m 9 +1 1 0", Error::Form), ("m 9 1  1 0", Error::Form), ("m 9 70000 1 0", Error::Form),
        ("m 5 1 1 0", Error::Order), ("m 0 1 1 0", Error::Order), ("m 4294967296 1 1 0", Error::Form),
        ("r 9 1 1 0", Error::Form), ("r 9 1 1 0 40000", Error::Form), ("k 9 2 KeyA 0", Error::Form), ("k 9 1 KeyA", Error::Form),
        ("k 9 1 KeyA 32", Error::Form), ("k 9 1  0", Error::Form), ("k 9 1 Key-A 0", Error::Form), (&code, Error::Form),
        ("t 9", Error::Form), ("t 9 ", Error::Form), ("t 9 a\u{1b}b", Error::Form), (&long, Error::Form), ("sus 9 1", Error::Form),
    ] {
        let mut out = vec![];
        assert_eq!(i.row(line, &mut out), Err(why), "{line}");
        assert!(out.is_empty() && i.last() == 6 && i.buttons() == LEFT && i.keys() == ["KeyA"], "{line}");
    }
}

#[test]
fn no_more_than_sixteen_keys() {
    let mut i = Input::new(800, 600);
    for n in 1..=16 {
        run(&mut i, &format!("k {n} 1 F{n} 0"));
    }
    assert_eq!(i.row("k 17 1 F17 0", &mut vec![]), Err(Error::Full));
    run(&mut i, "k 18 1 F3 0");
    run(&mut i, "k 19 0 F3 0");
    run(&mut i, "k 20 1 F17 0");
}

#[test]
fn the_us_keyboard_has_95_characters() {
    let codes = (b'A'..=b'Z').map(|c| format!("Key{}", c as char)).chain((0..10).map(|d| format!("Digit{d}"))).chain(
        ["Space", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Backquote", "Comma", "Period", "Slash"]
            .map(String::from),
    );
    let mut all: Vec<char> = codes.flat_map(|c| [us_character(&c, false).unwrap(), us_character(&c, true).unwrap()]).collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all, (' '..='~').collect::<Vec<_>>());
    for c in ["Key", "Keyab", "Keya", "Digit", "DigitA", "Enter", "Digit12", "Keyț"] {
        assert_eq!(us_character(c, false), None);
    }
}

/// M12: a million rows, good ones with bytes changed, cut or added. After each: the held things are exactly what the
/// events said, and one `release` lets go of them all.
#[test]
fn a_million_broken_rows() {
    let good = ["m 1 300 200 1", "m 2 300 200 0", "r 3 10 20 0 -120", "k 4 1 ShiftLeft 1", "k 5 0 KeyA 16", "t 6 ăb c", "sus 7", "m 8 1919 1079 7"];
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut below = move |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 16) as usize % n
    };
    let mut i = Input::new(1920, 1080);
    let (mut buttons, mut keys, mut done, mut refused) = (0u8, Vec::<String>::new(), 0, 0);
    for n in 0..1_000_000u32 {
        let mut line: Vec<char> = good[below(good.len())].chars().collect();
        // Mostly the number that is due, so that many rows pass.
        if below(4) > 0 {
            let text: String = line.iter().collect();
            let mut f: Vec<String> = text.split(' ').map(String::from).collect();
            f[1] = (i.last().saturating_add(1)).to_string();
            line = f.join(" ").chars().collect();
        }
        for _ in 0..below(3) {
            let at = below(line.len().max(1)).min(line.len());
            match below(3) {
                0 if at < line.len() => line[at] = [' ', '0', '9', '-', 'k', 'Z', 'ț', '\0'][below(8)],
                1 if at < line.len() => { line.remove(at); }
                _ => line.insert(at, [' ', '1', 'A', '+', '~'][below(5)]),
            }
        }
        // The numbers only grow; start again now and then, as a new session does.
        if n % 1000 == 0 {
            i = Input::new(1920, 1080);
            (buttons, keys) = (0, vec![]);
        }
        let before = (i.last(), buttons, keys.clone());
        let mut out = vec![];
        let result = i.row(&line.iter().collect::<String>(), &mut out);
        for e in &out {
            match e {
                Event::Move { x, y } => assert!(*x < 1920 && *y < 1080),
                Event::Button { button, down } => {
                    assert_eq!(buttons & button != 0, !down);
                    buttons ^= button;
                }
                Event::Key { code, down: true, again, .. } => {
                    assert_eq!(keys.contains(code), *again);
                    if !again { keys.push(code.clone()) }
                }
                Event::Key { code, .. } => keys.retain(|k| k != code),
                Event::Text(t) => assert!(!t.is_empty() && !t.chars().any(char::is_control)),
                Event::Wheel { .. } => {}
            }
        }
        match result {
            Ok(()) => { done += 1; assert!(i.last() > before.0); }
            Err(_) => { refused += 1; assert_eq!((i.last(), buttons, keys.clone()), before); }
        }
        assert_eq!((i.buttons(), i.keys()), (buttons, &keys[..]));
    }
    println!("randuri facute {done}, refuzate {refused}");
    assert!(done > 100_000 && refused > 100_000);
    i.release(&mut vec![]);
    assert!(i.buttons() == 0 && i.keys().is_empty());
}
