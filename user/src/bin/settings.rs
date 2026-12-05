//! Settings (P6-TUF-13, coada #11 of the TUF lab = idei #14): panels on the left, a search box on top. The real
//! settings are the time zone of the clock and the keyboard layout, saved on the stick (/usb/config/settings.toml),
//! else in /disk/config/settings.toml (P6-61); the desktop reads the time zone, the layout is applied at start-up.
//! The other rows lead to the tool that does the job (network, update, the bin, logs...), so a search for "wifi",
//! "cos" or "versiune" finds the place even when it is another program.
//! Typing searches (every word must match a row's name, panel, hint or key words); Enter goes to the first hit's panel;
//! Up/Down change the panel; Escape clears the search, or closes the window when there is none.
//! P6-TUF-27 step 6: the panel "Aplicatii si drepturi": every installed app with what it asks for, what is allowed
//! (Retrage takes one right back; Permite tot gives back what it asks for) and the newest refusals since boot.
//! `settings drepturi` opens straight at it (the desktop's refusal notice does that).
//! Inspiration (ideas only): the searchable, panel-based settings windows of desktop systems.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../catalog.rs"]
#[allow(dead_code)]
mod catalog;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::settings;
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(128 * 1024);

const W: usize = 720;
const H: usize = 440;
/// The search box across the top.
const BOX_H: usize = 44;
/// The panel list on the left.
const LEFT_W: usize = 190;
const PANEL_Y: usize = 52;
const PANEL_H: usize = 34;
/// The rows on the right: label and hint at RX, the value before CTRL_X, the buttons after it.
pub const RX: usize = LEFT_W + 12;
pub const ROW_Y: usize = 52 + 28;
pub const ROW_H: usize = 50;
pub const CTRL_X: usize = W - 200;
/// Button rectangles relative to a row's top: (x, dy, w, h).
pub const MINUS: (usize, usize, usize, usize) = (CTRL_X + 80, 6, 40, 26);
pub const PLUS: (usize, usize, usize, usize) = (CTRL_X + 144, 6, 40, 26);
pub const WIDE: (usize, usize, usize, usize) = (CTRL_X + 80, 6, 104, 26);
pub const SAVE: (usize, usize, usize, usize) = (W - 150, H - 46, 134, 30);
const ROWS_MAX: usize = (H - 52 - ROW_Y) / ROW_H;

const BG: u32 = 0x00_F4_F6_F8;
const SIDE: u32 = 0x00_E2_E7_EC;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const PICK: u32 = 0x00_C8_DC_F0;
const WHITE: u32 = 0x00_FF_FF_FF;
/// P6-TUF-40: a button waiting for its second press ("Sigur? Da").
const ASK: u32 = 0x00_B8_7A_00;

const PANELS: [&str; 10] = ["Ceas si limba", "Retea", "Sistem", "Fisiere", "Jurnale", "Programe", "Actualizari", "Aplicatii si drepturi", "Pornire", "Aspect"];
/// P6-TUF-48: the panel of the theme and the text size.
const LOOK_PANEL: usize = 9;
/// P6-TUF-56: the idle minutes the "Blocare automata" button goes through (0 = never), and how they are saved.
const LOCK_STEPS: [u64; 6] = [0, 5, 10, 15, 30, 60];
const LOCK_TEXT: [&str; 6] = ["0", "5", "10", "15", "30", "60"];
/// P6-TUF-27: the panel drawn from the installed modules instead of `ENTRIES`.
const RIGHTS_PANEL: usize = 7;
/// P6-TUF-40: the panel of what starts with the OS (`settings::SERVICES`), one line each.
const START_PANEL: usize = 8;
/// Its lines: the first at ROW_Y, then every LINE_H; the button at the right end of a line.
pub const LINE_H: usize = 20;
pub const LINE_BTN: (usize, usize) = (W - 16 - 110, 110);
const RED: u32 = 0x00_C0_30_30;

/// What a button of the rights panel does.
#[derive(Clone, PartialEq)]
enum Act {
    Revoke(String, String),
    ApproveAll(String),
}

/// One line of the rights panel.
struct Item {
    text: String,
    colour: u32,
    scale: usize,
    indent: usize,
    button: Option<(&'static str, Act)>,
}

/// The lines of the rights panel: the apps with their rights, then the newest refusals.
fn rights_items() -> Vec<Item> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let n = cyber_user::modules::rights_table(&mut buf);
    let table = if n > 0 { core::str::from_utf8(&buf[..n as usize]).unwrap_or("") } else { "" };
    let split = |t: &str| -> Vec<String> { t.split(',').filter(|x| !x.is_empty()).map(String::from).collect() };
    for l in table.lines() {
        let mut parts = l.split('\t');
        let name = parts.next().unwrap_or("");
        let (asked, approved) = (split(parts.next().unwrap_or("")), split(parts.next().unwrap_or("")));
        if name.is_empty() {
            continue;
        }
        let all = approved.iter().any(|r| r == "toate");
        let missing = !all && asked.iter().any(|r| r != "fisiere-proprii" && !approved.contains(r));
        out.push(Item {
            text: String::from(name),
            colour: TEXT,
            scale: 2,
            indent: 0,
            button: missing.then(|| ("Permite tot", Act::ApproveAll(String::from(name)))),
        });
        out.push(Item { text: String::from("isi tine datele in dosarul lui (mereu)"), colour: DIM, scale: 1, indent: 16, button: None });
        if all {
            out.push(Item {
                text: String::from("TOT (modul de dinainte de drepturi)"),
                colour: TEXT,
                scale: 1,
                indent: 16,
                button: Some(("Restrange", Act::Revoke(String::from(name), String::from("toate")))),
            });
        }
        for r in asked.iter().filter(|r| r.as_str() != "fisiere-proprii") {
            let on = all || approved.contains(r);
            out.push(Item {
                text: format!("{}: {}", catalog::right_words(r), if on { "permis" } else { "retras" }),
                colour: if on { TEXT } else { DIM },
                scale: 1,
                indent: 16,
                button: (on && !all).then(|| ("Retrage", Act::Revoke(String::from(name), r.clone()))),
            });
        }
    }
    if out.is_empty() {
        out.push(Item { text: String::from("Nicio aplicatie instalata."), colour: DIM, scale: 1, indent: 0, button: None });
    }
    let mut rb = [0u8; 2048];
    let n = cyber_user::modules::refusals(&mut rb);
    let text = if n > 0 { core::str::from_utf8(&rb[..n as usize]).unwrap_or("") } else { "" };
    let mut lines = text.lines();
    let count = lines.next().unwrap_or("0");
    out.push(Item { text: format!("Refuzuri de la pornire: {}", count), colour: BUTTON, scale: 1, indent: 0, button: None });
    let now = cyber_user::mem_info().map_or(0, |m| m.uptime_ms) / 1000;
    for l in lines.take(4) {
        let mut p = l.split('\t');
        let (m, what, at) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0));
        out.push(Item { text: format!("{}: {} (acum {} s)", m, what, now.saturating_sub(at)), colour: RED, scale: 1, indent: 16, button: None });
    }
    out
}

const ROWS_LINES: usize = (H - 52 - ROW_Y) / LINE_H;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Zone,
    Layout,
    /// Starts a program (path, argument or "").
    Open(&'static str, &'static str),
    Clock,
    Restart,
    Crashes,
    /// P6-TUF-31: the power profile (only the choice; no effect on the machine yet).
    Power,
    /// P6-TUF-25 step 3: the release announced by the daily check (its "Sari" skips it).
    Announced,
    /// P6-TUF-25 step 3: security fixes by themselves (`automat`) or only announced (`intreaba`).
    UpdateSecurity,
    /// P6-TUF-25 step 3: other releases announced (`intreaba`) or not even that (`oprit`).
    UpdateOthers,
    /// P6-TUF-27: goes to the panel "Aplicatii si drepturi".
    Rights,
    /// P6-TUF-40: goes to the panel "Pornire".
    Startup,
    /// P6-TUF-48: the colour theme (`tema`: intunecat / luminos) and the text size (`text`: normal / mare).
    Theme,
    TextSize,
    /// P6-TUF-56: lock the screen after this many idle minutes (`blocare_dupa`; 0 = never).
    LockAfter,
}

struct Entry {
    panel: usize,
    label: &'static str,
    hint: &'static str,
    /// Lower case, no diacritics (typed text has none).
    words: &'static str,
    kind: Kind,
}

const ENTRIES: [Entry; 27] = [
    Entry { panel: 0, label: "Fus orar", hint: "ora ceasului = UTC + fusul (desktopul o arata)", words: "ora timp utc zona ceas vara iarna", kind: Kind::Zone },
    Entry { panel: 0, label: "Tastatura", hint: "aranjamentul; se aplica la urmatoarea pornire", words: "aranjament limba romana engleza taste diacritice", kind: Kind::Layout },
    Entry { panel: 0, label: "Ora acum", hint: "ceasul calculatorului cu fusul ales", words: "ora ceas timp data", kind: Kind::Clock },
    Entry { panel: 1, label: "Retea", hint: "adresa, DHCP, placa de retea, Wi-Fi", words: "internet ip wifi dhcp conexiune cablu", kind: Kind::Open("/bin/network", "") },
    Entry { panel: 1, label: "Navigator web", hint: "pagini de internet", words: "internet pagini browser site", kind: Kind::Open("/bin/navigator", "") },
    Entry { panel: 2, label: "Actualizeaza OS", hint: "ia versiunea noua pe stick (intr-un terminal)", words: "update versiune noua actualizare stick", kind: Kind::Open("/bin/terminal", "run actualizeaza") },
    Entry { panel: 2, label: "Repornire necesara", hint: "dupa o actualizare, pana la repornire", words: "versiune noua restart repornire", kind: Kind::Restart },
    Entry { panel: 2, label: "Despre sistem", hint: "hardware, versiunea, revenirea la cea veche", words: "hardware versiune veche anterioara revenire procesor memorie calculator", kind: Kind::Open("/bin/despre", "") },
    Entry { panel: 2, label: "Profil de putere", hint: "economic / echilibrat / performanta; doar alegerea, efectul vine mai tarziu", words: "putere energie baterie economie performanta caldura ventilator zgomot profil", kind: Kind::Power },
    Entry { panel: 2, label: "Monitor", hint: "procese, procesor, memorie; oprirea unui program", words: "procese cpu procesor memorie grafice task manager opreste", kind: Kind::Open("/bin/monitor", "") },
    Entry { panel: 3, label: "Fisiere", hint: "stickul, discul, dosarele", words: "dosare stick disc usb documente explorer", kind: Kind::Open("/bin/files", "") },
    Entry { panel: 3, label: "Cosul de gunoi", hint: "ce ai sters de pe stick; se poate repune", words: "cos gunoi sterse recuperare repune golire", kind: Kind::Open("/bin/files", "/usb/.cos") },
    Entry { panel: 3, label: "Harta discului", hint: "unde s-a dus spatiul de pe stick sau disc", words: "spatiu liber plin ocupat marime dosare stocare", kind: Kind::Open("/bin/harta", "") },
    Entry { panel: 4, label: "Jurnale", hint: "jurnalul sistemului si rapoartele", words: "log erori rapoarte evenimente", kind: Kind::Open("/bin/jurnale", "") },
    Entry { panel: 4, label: "Programe cazute", hint: "de la pornire; raportul e in Jurnale", words: "cadere caderi crash erori raport", kind: Kind::Crashes },
    Entry { panel: 5, label: "Module", hint: "pachete instalate, pornite, oprite", words: "pachete instalare extensii module", kind: Kind::Open("/bin/modules", "") },
    Entry { panel: 6, label: "Versiune noua", hint: "anuntata de verificarea zilnica; Sari = nu o mai anunta", words: "update actualizare versiune noua disponibila sari peste", kind: Kind::Announced },
    Entry { panel: 6, label: "Reparatii de securitate", hint: "semnate: se instaleaza singure, niciodata cand placa e ocupata", words: "update actualizare securitate automat reparatii", kind: Kind::UpdateSecurity },
    Entry { panel: 6, label: "Versiuni mari si mici", hint: "doar anuntate; se instaleaza numai cu acordul tau", words: "update actualizare versiune mare mica anunt", kind: Kind::UpdateOthers },
    Entry { panel: 6, label: "Instaleaza acum", hint: "ia ultima versiune pe stick (intr-un terminal)", words: "update actualizare instaleaza acum versiune noua", kind: Kind::Open("/bin/terminal", "run actualizeaza") },
    Entry { panel: RIGHTS_PANEL, label: "Aplicatii si drepturi", hint: "ce are voie fiecare aplicatie; retragere; refuzuri", words: "drepturi permisiuni aplicatii retrage refuz refuzuri confidentialitate acces", kind: Kind::Rights },
    Entry { panel: START_PANEL, label: "Pornire", hint: "ce porneste cu OS-ul: pornit / oprit", words: "pornire servicii start automat boot oprit desktop consola hub seif", kind: Kind::Startup },
    Entry { panel: LOOK_PANEL, label: "Tema", hint: "culorile desktopului, ale lansatorului si ale ramelor", words: "tema culori culoare intunecat luminos intunecata luminoasa negru alb dark light aspect fundal", kind: Kind::Theme },
    Entry { panel: LOOK_PANEL, label: "Marimea textului", hint: "litere mai mari pe bara, in meniul Start si in lansator", words: "text litere mari marime font scris citire ochi aspect", kind: Kind::TextSize },
    Entry { panel: 2, label: "Blocare automata", hint: "ecranul se blocheaza dupa atatea minute fara folosire (parola seifului)", words: "blocare blocheaza ecran parola inactivitate pauza siguranta seif minute", kind: Kind::LockAfter },
    // P6-TUF-74: the profile (name, picture, colour) has its own window.
    Entry { panel: LOOK_PANEL, label: "Profil", hint: "numele, poza si culoarea ta", words: "profil nume poza avatar utilizator cont culoare salut", kind: Kind::Open("/bin/profil", "") },
    Entry { panel: 5, label: "Lansator", hint: "cauta un program si porneste-l", words: "cautare programe aplicatii pornire start", kind: Kind::Open("/bin/lansator", "") },
];

static mut PIXELS: [u32; W * H] = [0; W * H];

fn inside(b: (usize, usize, usize, usize), top: usize, x: usize, y: usize) -> bool {
    (b.0..b.0 + b.2).contains(&x) && (top + b.1..top + b.1 + b.3).contains(&y)
}

/// How well `word` (lower case) matches the entry; 0 = not at all.
fn score(e: &Entry, word: &str) -> u32 {
    let label = e.label.chars().map(cyber_user::text::fold_char).collect::<String>();
    let panel = PANELS[e.panel].chars().map(cyber_user::text::fold_char).collect::<String>();
    if label.split(' ').any(|t| t.starts_with(word)) {
        80
    } else if e.words.split(' ').any(|t| t.starts_with(word)) {
        60
    } else if panel.split(' ').any(|t| t.starts_with(word)) {
        40
    } else if label.contains(word) || e.words.contains(word) || e.hint.chars().map(cyber_user::text::fold_char).collect::<String>().contains(word) {
        20
    } else {
        0
    }
}

struct Settings {
    zone: i32,
    ro: bool,
    power: usize,
    /// P6-TUF-25 step 3: `actualizari_securitate = automat` and `actualizari_mari = intreaba` (the defaults).
    security_auto: bool,
    announce_others: bool,
    /// P6-TUF-48: the light theme and the big text.
    light: bool,
    big: bool,
    /// P6-TUF-56: index into `LOCK_STEPS`.
    lock: usize,
    saved: (i32, bool, usize, bool, bool, bool, bool, usize),
    panel: usize,
    query: String,
    hits: Vec<usize>,
    status: String,
    /// P6-TUF-40: the service whose button was pressed once ("Sigur?"); a second press changes it.
    confirm: Option<usize>,
}

impl Settings {
    /// The settings file with this window's values; P6-TUF-31: every other line of the file is kept.
    fn text(&self) -> String {
        let mut old = [0u8; 2048];
        let current = settings::read(&mut old);
        let base = if current.is_empty() { "# Setarile Cyber Universe (aplicatia Setari)\n" } else { current };
        let zone = format!("{}{}", if self.zone < 0 { "-" } else { "+" }, self.zone.unsigned_abs());
        let (mut a, mut b) = ([0u8; 2048], [0u8; 2048]);
        let steps = [
            ("fus_orar", zone.as_str()),
            ("tastatura", if self.ro { "ro" } else { "us" }),
            ("putere", settings::POWER[self.power].0),
            ("actualizari_securitate", if self.security_auto { "automat" } else { "intreaba" }),
            ("actualizari_mari", if self.announce_others { "intreaba" } else { "oprit" }),
            ("tema", if self.light { "luminos" } else { "intunecat" }),
            ("text", if self.big { "mare" } else { "normal" }),
            ("blocare_dupa", LOCK_TEXT[self.lock]),
        ];
        let mut text = String::from(base);
        for (key, value) in steps {
            let n = settings::with(&text, key, value, &mut a).unwrap_or(0);
            b[..n].copy_from_slice(&a[..n]);
            text = String::from(core::str::from_utf8(&b[..n]).unwrap_or(""));
        }
        text
    }

    fn save(&mut self) {
        let text = self.text();
        match settings::save(text.as_bytes()) {
            Ok(path) => {
                self.status = format!("salvat in {}", path);
                // P6-TUF-48: the window frames change at once; the desktop and the launcher read the file.
                if self.light != self.saved.5 || self.big != self.saved.6 {
                    cyber_user::set_ui_theme(self.light);
                    println!("settings: tema {}, text {}", if self.light { "luminoasa" } else { "intunecata" }, if self.big { "mare" } else { "normal" });
                }
                if self.lock != self.saved.7 {
                    cyber_user::lock::set_idle_minutes(LOCK_STEPS[self.lock]);
                    println!("settings: blocare automata: {}", if self.lock == 0 { "oprita".to_string() } else { format!("dupa {} min", LOCK_STEPS[self.lock]) });
                }
                self.saved = self.values();
                println!(
                    "settings: salvat fus_orar {}{}, tastatura {}, putere {}{} in {}",
                    if self.zone < 0 { "-" } else { "+" },
                    self.zone.abs(),
                    if self.ro { "ro" } else { "us" },
                    settings::POWER[self.power].0,
                    if (self.security_auto, self.announce_others) == (true, true) {
                        String::new()
                    } else {
                        format!(
                            ", actualizari securitate {} mari {}",
                            if self.security_auto { "automat" } else { "intreaba" },
                            if self.announce_others { "intreaba" } else { "oprit" }
                        )
                    },
                    path
                );
            }
            Err(-5) => self.status = "salvare incompleta".to_string(),
            Err(e) => self.status = format!("nu pot salva: {}", error_text(e)),
        }
    }

    fn values(&self) -> (i32, bool, usize, bool, bool, bool, bool, usize) {
        (self.zone, self.ro, self.power, self.security_auto, self.announce_others, self.light, self.big, self.lock)
    }

    /// The rows on the right: the panel's, or the search hits.
    fn rows(&self) -> Vec<usize> {
        if self.query.is_empty() { (0..ENTRIES.len()).filter(|&i| ENTRIES[i].panel == self.panel).collect() } else { self.hits.clone() }
    }

    fn search(&mut self) {
        let q = self.query.chars().map(cyber_user::text::fold_char).collect::<String>();
        let words: Vec<&str> = q.split(' ').filter(|w| !w.is_empty()).collect();
        let mut scored: Vec<(u32, usize)> = Vec::new();
        for (i, e) in ENTRIES.iter().enumerate() {
            let s: Vec<u32> = words.iter().map(|w| score(e, w)).collect();
            if !words.is_empty() && s.iter().all(|&v| v > 0) {
                scored.push((s.iter().sum(), i));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.hits = scored.into_iter().map(|(_, i)| i).collect();
        if self.query.is_empty() {
            return;
        }
        match self.hits.first() {
            Some(&i) => println!(
                "settings: cautare \"{}\": {} rezultate, primul {} ({})",
                self.query,
                self.hits.len(),
                ENTRIES[i].label,
                PANELS[ENTRIES[i].panel]
            ),
            None => println!("settings: cautare \"{}\": nimic", self.query),
        }
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' if self.query.is_empty() => return false,
            '\u{1b}' => {
                self.query.clear();
                self.search();
            }
            '\u{8}' => {
                self.query.pop();
                self.search();
            }
            '\n' => {
                if let Some(&i) = self.hits.first() {
                    self.panel = ENTRIES[i].panel;
                    println!("settings: la panoul {}", PANELS[self.panel]);
                    self.query.clear();
                    self.search();
                }
            }
            KEY_UP if self.query.is_empty() => self.panel = self.panel.saturating_sub(1),
            KEY_DOWN if self.query.is_empty() => self.panel = (self.panel + 1).min(PANELS.len() - 1),
            c if cyber_user::text::typed(c) && self.query.len() < 30 => {
                self.query.push(c);
                self.search();
            }
            _ => {}
        }
        true
    }

    /// P6-TUF-40: a press on a service's button: the first asks "Sigur?", the second (on the same one) saves it.
    fn click_service(&mut self, x: usize, y: usize) {
        let i = (y >= ROW_Y).then(|| (y - ROW_Y) / LINE_H).filter(|&i| i < settings::SERVICES.len());
        let on_button = (LINE_BTN.0..LINE_BTN.0 + LINE_BTN.1).contains(&x);
        let Some(i) = i.filter(|&i| on_button && settings::SERVICES[i].2) else {
            self.confirm = None;
            return;
        };
        let (name, _, _) = settings::SERVICES[i];
        let mut old = [0u8; 2048];
        let current = String::from(settings::read(&mut old));
        let on = settings::service_on(&current, name);
        if self.confirm != Some(i) {
            self.confirm = Some(i);
            self.status = format!("Sigur? Apasa inca o data ca sa {} {}", if on { "opresti" } else { "pornesti" }, name);
            return;
        }
        self.confirm = None;
        let base = if current.is_empty() { "# Setarile Cyber Universe (aplicatia Setari)\n" } else { current.as_str() };
        let mut out = [0u8; 2048];
        let key = format!("pornire_{}", name);
        let Some(n) = settings::with(base, &key, if on { "oprit" } else { "pornit" }, &mut out) else {
            self.status = String::from("setarile sunt prea lungi");
            return;
        };
        self.status = match settings::save(&out[..n]) {
            Ok(path) => format!("{}: {} de la urmatoarea pornire ({})", name, if on { "oprit" } else { "porneste" }, path),
            Err(e) => format!("nu pot salva: {}", error_text(e)),
        };
        println!("settings: pornire: {}", self.status);
    }

    fn click(&mut self, x: usize, y: usize) {
        if x < LEFT_W && y >= PANEL_Y {
            let i = (y - PANEL_Y) / PANEL_H;
            if i < PANELS.len() {
                self.panel = i;
                self.query.clear();
                self.search();
            }
            return;
        }
        if inside(SAVE, 0, x, y) {
            self.save();
            return;
        }
        if self.panel == START_PANEL && self.query.is_empty() {
            self.click_service(x, y);
            return;
        }
        if self.panel == RIGHTS_PANEL && self.query.is_empty() {
            let items = rights_items();
            let Some(i) = (y >= ROW_Y).then(|| (y - ROW_Y) / LINE_H).filter(|&i| i < items.len().min(ROWS_LINES)) else { return };
            let Some((_, act)) = items[i].button.clone() else { return };
            if !(LINE_BTN.0..LINE_BTN.0 + LINE_BTN.1).contains(&x) {
                return;
            }
            self.status = match act {
                Act::Revoke(name, right) => {
                    let r = cyber_user::modules::revoke(&name, Some(&right));
                    if r < 0 { format!("nu pot retrage: {}", error_text(r)) } else { format!("{}: retras {} (de la urmatoarea pornire a aplicatiei)", name, right) }
                }
                Act::ApproveAll(name) => {
                    let r = cyber_user::modules::approve(&name);
                    if r < 0 { format!("nu pot permite: {}", error_text(r)) } else { format!("{}: permis tot ce cere", name) }
                }
            };
            println!("settings: drepturi: {}", self.status);
            return;
        }
        for (row, &i) in self.rows().iter().take(ROWS_MAX).enumerate() {
            let top = ROW_Y + row * ROW_H;
            match ENTRIES[i].kind {
                Kind::Zone if inside(MINUS, top, x, y) => self.zone = (self.zone - 1).max(-12),
                Kind::Zone if inside(PLUS, top, x, y) => self.zone = (self.zone + 1).min(14),
                Kind::Layout if inside(WIDE, top, x, y) => self.ro = !self.ro,
                Kind::Power if inside(WIDE, top, x, y) => self.power = (self.power + 1) % settings::POWER.len(),
                Kind::UpdateSecurity if inside(WIDE, top, x, y) => self.security_auto = !self.security_auto,
                Kind::UpdateOthers if inside(WIDE, top, x, y) => self.announce_others = !self.announce_others,
                Kind::Theme if inside(WIDE, top, x, y) => self.light = !self.light,
                Kind::TextSize if inside(WIDE, top, x, y) => self.big = !self.big,
                Kind::LockAfter if inside(WIDE, top, x, y) => self.lock = (self.lock + 1) % LOCK_STEPS.len(),
                Kind::Announced if inside(WIDE, top, x, y) => {
                    let mut buf = [0u8; 512];
                    let tag = settings::announced(&mut buf).map(|(t, _, _)| String::from(t));
                    self.status = match tag {
                        None => String::from("nicio versiune anuntata"),
                        Some(t) => match settings::skip_announced(&t) {
                            Ok(p) => format!("{} sarita (scris in {})", t, p),
                            Err(e) => format!("nu pot sari {}: {}", t, error_text(e)),
                        },
                    };
                    println!("settings: {}", self.status);
                    return;
                }
                Kind::Startup if inside(WIDE, top, x, y) => {
                    self.panel = START_PANEL;
                    self.query.clear();
                    self.search();
                    return;
                }
                Kind::Rights if inside(WIDE, top, x, y) => {
                    self.panel = RIGHTS_PANEL;
                    self.query.clear();
                    self.search();
                    return;
                }
                Kind::Open(path, arg) if inside(WIDE, top, x, y) => {
                    let r = if arg.is_empty() { cyber_user::spawn(path) } else { cyber_user::spawn_with(path, arg) };
                    self.status = if r < 0 { format!("{}: {}", path, error_text(r)) } else { format!("pornit {}", path) };
                    println!("settings: {}", self.status);
                }
                _ => continue,
            }
            if self.values() != self.saved {
                self.status = "schimbat; apasa Salveaza".to_string();
            }
            return;
        }
    }

    /// The value shown before a row's buttons.
    fn value(&self, kind: Kind) -> String {
        match kind {
            Kind::Zone => format!("UTC{}{}", if self.zone < 0 { "-" } else { "+" }, self.zone.unsigned_abs()),
            Kind::Layout => String::from(if self.ro { "romana" } else { "engleza" }),
            Kind::Power => String::from(settings::POWER[self.power].1),
            Kind::UpdateSecurity => String::from(if self.security_auto { "singure" } else { "intreaba" }),
            Kind::UpdateOthers => String::from(if self.announce_others { "anuntate" } else { "oprit" }),
            Kind::Theme => String::from(if self.light { "luminoasa" } else { "intunecata" }),
            Kind::TextSize => String::from(if self.big { "mare" } else { "normal" }),
            Kind::LockAfter => if self.lock == 0 { String::from("oprit") } else { format!("{} min", LOCK_STEPS[self.lock]) },
            Kind::Announced => {
                let mut buf = [0u8; 512];
                match settings::announced(&mut buf) {
                    Some((tag, kind, _)) => format!("{} ({})", tag, kind),
                    None => String::from("nu"),
                }
            }
            Kind::Clock => match cyber_user::time() {
                Some(t) => format!("{:02}:{:02}", (t.hour as i32 + self.zone).rem_euclid(24), t.minute),
                None => String::from("--:--"),
            },
            Kind::Restart => {
                let mut buf = [0u8; 160];
                match cyber_user::restart_needed(&mut buf) {
                    Some((_, new)) => format!("da: {}", new),
                    None => String::from("nu"),
                }
            }
            Kind::Crashes => {
                let mut buf = [0u8; 1024];
                cyber_user::last_crash(&mut buf).0.to_string()
            }
            Kind::Open(..) | Kind::Rights | Kind::Startup => String::new(),
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.fill(8, 6, W - 16, BOX_H - 12, WHITE);
        c.text(16, 13, &format!("Cauta in setari: {}_", self.query), TEXT, 2);
        c.fill(0, BOX_H, LEFT_W, H - BOX_H, SIDE);
        for (i, name) in PANELS.iter().enumerate() {
            let y = PANEL_Y + i * PANEL_H;
            if i == self.panel && self.query.is_empty() {
                c.fill(4, y, LEFT_W - 8, PANEL_H - 4, PICK);
            }
            c.text(12, y + 7, name, TEXT, if name.len() * 12 <= LEFT_W - 20 { 2 } else { 1 });
        }
        let title = if self.query.is_empty() {
            String::from(PANELS[self.panel])
        } else if self.hits.is_empty() {
            format!("Nimic pentru \"{}\"", self.query)
        } else {
            format!("{} rezultate (Enter = la panoul primului)", self.hits.len())
        };
        c.text(RX, 54, &title, BUTTON, 2);
        if self.panel == RIGHTS_PANEL && self.query.is_empty() {
            for (row, it) in rights_items().iter().take(ROWS_LINES).enumerate() {
                let top = ROW_Y + row * LINE_H;
                c.text(RX + it.indent, top + if it.scale == 2 { 1 } else { 5 }, &it.text, it.colour, it.scale);
                if let Some((label, _)) = &it.button {
                    c.fill(LINE_BTN.0, top + 1, LINE_BTN.1, LINE_H - 3, BUTTON);
                    c.text(LINE_BTN.0 + (LINE_BTN.1 - label.len() * 6) / 2, top + 5, label, WHITE, 1);
                }
            }
        }
        if self.panel == START_PANEL && self.query.is_empty() {
            let mut old = [0u8; 2048];
            let text = settings::read(&mut old);
            for (row, &(name, label, changeable)) in settings::SERVICES.iter().enumerate() {
                let top = ROW_Y + row * LINE_H;
                let on = settings::service_on(text, name);
                let state = if !changeable { "mereu" } else if on { "pornit" } else { "OPRIT" };
                c.text(RX, top + 5, &format!("{}: {}", label, state), if on { TEXT } else { DIM }, 1);
                if changeable {
                    let b = if self.confirm == Some(row) { "Sigur? Da" } else if on { "Opreste" } else { "Porneste" };
                    c.fill(LINE_BTN.0, top + 1, LINE_BTN.1, LINE_H - 3, if self.confirm == Some(row) { ASK } else { BUTTON });
                    c.text(LINE_BTN.0 + (LINE_BTN.1 - b.len() * 6) / 2, top + 5, b, WHITE, 1);
                }
            }
            let note_y = ROW_Y + settings::SERVICES.len() * LINE_H + 10;
            c.text(RX, note_y, "Se aplica la urmatoarea pornire. Siguranta (testele, revenirea) nu se opreste.", DIM, 1);
        }
        let rows = if (self.panel == RIGHTS_PANEL || self.panel == START_PANEL) && self.query.is_empty() { Vec::new() } else { self.rows() };
        for (row, &i) in rows.iter().take(ROWS_MAX).enumerate() {
            let e = &ENTRIES[i];
            let top = ROW_Y + row * ROW_H;
            c.text(RX, top + 4, e.label, TEXT, 2);
            let hint = if self.query.is_empty() { String::from(e.hint) } else { format!("{} - {}", PANELS[e.panel], e.hint) };
            c.text(RX, top + 26, &hint, DIM, 1);
            let value = self.value(e.kind);
            if !value.is_empty() {
                c.text(CTRL_X + 72 - value.len() * 12, top + 10, &value, TEXT, 2);
            }
            let buttons: &[((usize, usize, usize, usize), &str)] = match e.kind {
                Kind::Zone => &[(MINUS, "-"), (PLUS, "+")],
                Kind::Layout | Kind::Power | Kind::UpdateSecurity | Kind::UpdateOthers | Kind::Theme | Kind::TextSize | Kind::LockAfter => &[(WIDE, "schimba")],
                Kind::Announced => &[(WIDE, "Sari")],
                Kind::Open(..) | Kind::Rights | Kind::Startup => &[(WIDE, "Deschide")],
                _ => &[],
            };
            for &(b, label) in buttons {
                c.fill(b.0, top + b.1, b.2, b.3, BUTTON);
                c.text(b.0 + (b.2 - label.len() * 12) / 2, top + b.1 + 5, label, WHITE, 2);
            }
        }
        c.fill(SAVE.0, SAVE.1, SAVE.2, SAVE.3, BUTTON);
        c.text(SAVE.0 + (SAVE.2 - 8 * 12) / 2, SAVE.1 + 7, "Salveaza", WHITE, 2);
        c.text(RX, H - 16, &self.status, DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let mut buf = [0u8; 2048];
    let text = settings::read(&mut buf);
    let (zone, ro) = (settings::time_zone(text), settings::value(text, "tastatura") == Some("ro"));
    let (light, big) = cyber_user::tema::choice(text);
    let mut s = Settings {
        zone,
        ro,
        power: settings::power(text),
        security_auto: settings::value(text, "actualizari_securitate") != Some("intreaba"),
        announce_others: settings::value(text, "actualizari_mari") != Some("oprit"),
        light,
        big,
        saved: (0, false, 0, false, false, false, false, 0),
        lock: LOCK_STEPS.iter().position(|&m| Some(m) == settings::value(text, "blocare_dupa").and_then(|v| v.parse().ok())).unwrap_or(0),
        panel: 0,
        query: String::new(),
        hits: Vec::new(),
        status: "scrie ca sa cauti; Esc = iesire".to_string(),
        confirm: None,
    };
    s.saved = s.values();
    let win = match Window::open("Setari", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("settings: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    if cyber_user::args().nth(1) == Some("drepturi") {
        s.panel = RIGHTS_PANEL;
        println!("settings: la panoul {}", PANELS[RIGHTS_PANEL]);
    } else if cyber_user::args().nth(1) == Some("aspect") {
        s.panel = LOOK_PANEL;
        println!("settings: la panoul {}", PANELS[LOOK_PANEL]);
    } else if cyber_user::args().nth(1) == Some("pornire") {
        s.panel = START_PANEL;
        println!("settings: la panoul {}", PANELS[START_PANEL]);
    } else if let Some(start) = cyber_user::args().nth(1) {
        for ch in start.chars() {
            s.key(ch);
        }
    }
    s.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key(k) => {
                if !s.key(k) {
                    break;
                }
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => s.click(x, y),
            _ => {}
        }
        s.draw(&mut c, &win);
    }
    0
}
