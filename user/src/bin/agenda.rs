//! Agenda and contacts (P6-TUF-60, coada #58 of the TUF lab = O2): events (date, optional hour, text) and contacts
//! (name, phone, e-mail, note), kept only encrypted on the stick (`/usb/agenda/agenda.cus`, else on /disk).
//! The key is 32 random bytes kept only in the vault (#26) as the secret `/usb/agenda.cheie`: made the first time the
//! agenda opens with the vault open, never written as a plain file. With the vault closed the agenda stays locked.
//! File: "CYBAGND1" | nonce (12) | ChaCha20-Poly1305 of the text, the first 20 bytes as associated data | tag (16);
//! a new random nonce at every save. The text: one line per item, fields split by tabs:
//! `E <date> <hour or empty> <text>` and `C <name> <phone> <e-mail> <note>`.
//! Window: Tab or a click switches Agenda / Contacte; typing filters the list; Up / Down choose; Ctrl+N = new,
//! Enter = change the chosen one, Delete twice = remove it, Esc = clear the filter / close. In the form Tab / Down /
//! Up move between the fields, Enter saves, Esc gives up.
//! Terminal: `agenda azi`, `agenda lista`, `agenda adauga <AAAA-LL-ZZ> [HH:MM] <text>`, `agenda contacte [cuvant]`,
//! `agenda contact-nou <nume>, <telefon>, <e-mail>, <nota>`. The window prints only counts (nothing private) to the log.
//! Inspiration (ideas only): the calendar and address book of desktop and phone systems. Our own code.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_crypto::aead;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, rights, seif, write};

cyber_user::entry!(main);
cyber_user::heap!(2 * 1024 * 1024);

const MAGIC: &[u8; 8] = b"CYBAGND1";
const HEADER: usize = 20;
const TAG: usize = 16;
/// The largest agenda file read (bytes).
const MAX_FILE: usize = 1024 * 1024;

const W: usize = 720;
const H: usize = 520;
const LIST_Y: usize = 84;
const ROW: usize = 20;
const ROWS: usize = 18;
const BAR_Y: usize = H - 52;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_70_7C_88;
const PICK: u32 = 0x00_CF_E3_F7;
const TODAY: u32 = 0x00_0A_5C_A8;
const TAB_ON: u32 = 0x00_20_70_C0;
const TAB_OFF: u32 = 0x00_B8_C4_D0;
const BUTTON: u32 = 0x00_20_70_C0;
const ASK: u32 = 0x00_B8_74_10;
const WHITE: u32 = 0x00_FF_FF_FF;
const FIELD: u32 = 0x00_FF_FF_FF;
const FIELD_ON: u32 = 0x00_FF_F4_D6;

/// Bottom buttons: (x, w, label, key).
const BUTTONS: [(usize, usize, &str, char); 3] = [(16, 110, "Nou (Ctrl+N)", '\u{E}'), (136, 130, "Modifica (Enter)", '\n'), (276, 110, "Sterge (Del)", KEY_DELETE)];

// ---- dates ----

type Date = (u16, u8, u8);

fn days_in_month(y: u16, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

fn parse_date(s: &str) -> Option<Date> {
    let mut it = s.trim().split('-');
    let y = it.next()?.parse::<u16>().ok()?;
    let m = it.next()?.parse::<u8>().ok()?;
    let d = it.next()?.parse::<u8>().ok()?;
    (it.next().is_none() && (1970..=9999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m)).then_some((y, m, d))
}

fn parse_hour(s: &str) -> Option<(u8, u8)> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

fn date_text(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.0, d.1, d.2)
}

/// Days since 1970-01-01 (the usual civil-calendar arithmetic).
fn days_from(d: Date) -> i64 {
    let (y, m) = if d.1 <= 2 { (d.0 as i64 - 1, d.1 as i64 + 9) } else { (d.0 as i64, d.1 as i64 - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d.2 as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn date_from(days: i64) -> Date {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as u16;
    (y, m, d)
}

/// Today in the time zone of the settings (the clock keeps UTC).
fn today() -> Option<Date> {
    let t = cyber_user::time()?;
    let mut buf = [0u8; 512];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf)) as i64;
    let days = days_from((t.year, t.month, t.day));
    Some(date_from(days + (t.hour as i64 + zone).div_euclid(24)))
}

// ---- the items ----

#[derive(Clone)]
struct Item {
    /// Event: date, hour, text. Contact: name, phone, e-mail, note.
    fields: [String; 4],
    contact: bool,
}

impl Item {
    fn date(&self) -> Option<Date> {
        parse_date(&self.fields[0])
    }

    fn key(&self) -> String {
        if self.contact {
            self.fields[0].to_lowercase()
        } else {
            // All-day events (no hour) first in their day.
            format!("{} {}", self.fields[0], if self.fields[1].is_empty() { "00:00-" } else { &self.fields[1] })
        }
    }

    fn line(&self) -> String {
        let f = &self.fields;
        if self.contact {
            let mut s = f[0].clone();
            for (i, x) in f[1..].iter().enumerate() {
                if !x.is_empty() {
                    s.push_str(if i == 0 { "   tel. " } else { "   " });
                    s.push_str(x);
                }
            }
            s
        } else {
            format!("{} {:5}  {}", f[0], f[1], f[2])
        }
    }

    fn matches(&self, words: &[String]) -> bool {
        let all = self.fields.join(" ").to_lowercase();
        words.iter().all(|w| all.contains(w.as_str()))
    }
}

fn clean(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn to_text(items: &[Item]) -> String {
    let mut out = String::new();
    for it in items {
        out.push(if it.contact { 'C' } else { 'E' });
        let n = if it.contact { 4 } else { 3 };
        for f in &it.fields[..n] {
            out.push('\t');
            out.push_str(&clean(f));
        }
        out.push('\n');
    }
    out
}

fn from_text(text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let contact = match parts.next() {
            Some("C") => true,
            Some("E") => false,
            _ => continue,
        };
        let mut fields: [String; 4] = Default::default();
        for (f, p) in fields.iter_mut().zip(parts) {
            *f = p.to_string();
        }
        items.push(Item { fields, contact });
    }
    items
}

fn sort(items: &mut [Item]) {
    items.sort_by(|a, b| (a.contact, a.key()).cmp(&(b.contact, b.key())));
}

// ---- the encrypted file ----

struct Store {
    key: [u8; 32],
    path: String,
}

fn root() -> &'static str {
    if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" }
}

fn read_file(path: &str) -> Result<Vec<u8>, i64> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(size);
    }
    if size as usize > MAX_FILE {
        return Err(cyber_user::E_INVALID);
    }
    let fd = open(path);
    if fd < 0 {
        return Err(fd);
    }
    let mut data = alloc::vec![0u8; size as usize];
    let mut at = 0;
    while at < data.len() {
        let n = read(fd, &mut data[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    close(fd);
    data.truncate(at);
    Ok(data)
}

fn write_file(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
    let r = create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let n = write(fd as u64, data);
    close(fd);
    if n != data.len() as i64 {
        return Err(format!("{}: scriere incompleta", path));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

impl Store {
    /// The key from the vault (made there the first time), or why the agenda stays locked.
    fn unlock() -> Result<Store, String> {
        let root = root();
        let key_path = format!("{}/agenda.cheie", root);
        let path = format!("{}/agenda/agenda.cus", root);
        let _ = rights::ask_secret(&key_path);
        if let Ok(k) = read_file(&key_path) {
            if k.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&k);
                return Ok(Store { key, path });
            }
            return Err(format!("cheia agendei din seif e gresita ({} octeti)", k.len()));
        }
        match seif::status() {
            0 => return Err(String::from("nu exista seif: agenda se cripteaza cu o cheie din seif (fa unul: seif creeaza)")),
            1 => return Err(String::from("seiful e inchis: deschide-l (seif deschide), apoi Enter")),
            _ => {}
        }
        if cyber_user::stat(&path) >= 0 {
            return Err(String::from("agenda exista, dar cheia ei lipseste din seif: nu o pot deschide"));
        }
        let mut key = [0u8; 32];
        if !cyber_user::random(&mut key) {
            return Err(String::from("fara numere aleatoare"));
        }
        let r = seif::put(&key_path, &key);
        if r < 0 {
            return Err(format!("nu pot pune cheia in seif ({})", error_text(r)));
        }
        println!("agenda: cheie noua pusa in seif");
        Ok(Store { key, path })
    }

    fn load(&self) -> Result<Vec<Item>, String> {
        let mut data = match read_file(&self.path) {
            Ok(d) => d,
            Err(cyber_user::E_NOT_FOUND) => return Ok(Vec::new()),
            Err(e) => return Err(format!("{}: {}", self.path, error_text(e))),
        };
        if data.len() < HEADER + TAG || &data[..8] != MAGIC {
            return Err(format!("{}: nu e o agenda", self.path));
        }
        let (head, rest) = data.split_at_mut(HEADER);
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&head[8..]);
        let (body, tag) = rest.split_at_mut(rest.len() - TAG);
        if !aead::open(&self.key, &nonce, head, body, tag) {
            return Err(format!("{}: agenda deteriorata sau alta cheie", self.path));
        }
        let mut items = from_text(&String::from_utf8_lossy(body));
        body.fill(0);
        sort(&mut items);
        Ok(items)
    }

    fn save(&self, items: &[Item]) -> Result<(), String> {
        let dir = self.path.rsplit_once('/').map_or("/", |(d, _)| d);
        if cyber_user::stat(dir) == cyber_user::E_NOT_FOUND {
            let r = create(dir, true);
            if r < 0 {
                return Err(format!("{}: {}", dir, error_text(r)));
            }
        }
        let mut nonce = [0u8; 12];
        if !cyber_user::random(&mut nonce) {
            return Err(String::from("fara numere aleatoare"));
        }
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        let start = out.len();
        out.extend_from_slice(to_text(items).as_bytes());
        let (head, body) = out.split_at_mut(start);
        let tag = aead::seal(&self.key, &nonce, head, body);
        out.extend_from_slice(&tag);
        // A new file first, then it takes the old one's place: a cut in the middle leaves one of the two whole.
        let fresh = format!("{}.nou", self.path);
        write_file(&fresh, &out)?;
        let _ = cyber_user::remove(&self.path);
        let r = cyber_user::rename(&fresh, &self.path);
        if r < 0 {
            return Err(format!("{}: {}", self.path, error_text(r)));
        }
        let _ = cyber_user::sync(&self.path);
        Ok(())
    }
}

fn counts(items: &[Item]) -> (usize, usize) {
    let c = items.iter().filter(|i| i.contact).count();
    (items.len() - c, c)
}

// ---- the terminal ----

fn terminal(cmd: &str, rest: &[&str]) -> i64 {
    let store = match Store::unlock() {
        Ok(s) => s,
        Err(e) => {
            println!("agenda: blocata: {}", e);
            return 1;
        }
    };
    let mut items = match store.load() {
        Ok(i) => i,
        Err(e) => {
            println!("agenda: {}", e);
            return 1;
        }
    };
    let show = |list: &[&Item], empty: &str| {
        if list.is_empty() {
            println!("{}", empty);
        }
        for it in list {
            println!("{}", it.line());
        }
    };
    match cmd {
        "azi" => {
            let Some(t) = today() else {
                println!("agenda: fara ceas");
                return 1;
            };
            println!("agenda: azi {}", date_text(t));
            let list: Vec<&Item> = items.iter().filter(|i| !i.contact && i.date() == Some(t)).collect();
            show(&list, "nimic azi");
        }
        "lista" => {
            let list: Vec<&Item> = items.iter().filter(|i| !i.contact).collect();
            show(&list, "niciun eveniment");
        }
        "contacte" => {
            let words: Vec<String> = rest.iter().map(|w| w.to_lowercase()).collect();
            let list: Vec<&Item> = items.iter().filter(|i| i.contact && i.matches(&words)).collect();
            show(&list, "niciun contact");
        }
        "adauga" => {
            let Some(date) = rest.first().and_then(|d| parse_date(d)) else {
                println!("agenda: data trebuie sa fie AAAA-LL-ZZ, de exemplu 2026-12-24");
                return 1;
            };
            let (hour, words) = match rest.get(1).and_then(|h| parse_hour(h)) {
                Some(h) => (format!("{:02}:{:02}", h.0, h.1), &rest[2..]),
                None => (String::new(), &rest[1..]),
            };
            let text = clean(&words.join(" "));
            if text.is_empty() {
                println!("agenda: lipseste textul");
                return 1;
            }
            println!("agenda: eveniment nou {} {} {}", date_text(date), hour, text);
            items.push(Item { fields: [date_text(date), hour, text, String::new()], contact: false });
        }
        "contact-nou" => {
            let all = rest.join(" ");
            let parts: Vec<String> = all.split(',').map(clean).collect();
            if parts.first().is_none_or(|n| n.is_empty()) {
                println!("agenda: lipseste numele (agenda contact-nou <nume>, <telefon>, <e-mail>, <nota>)");
                return 1;
            }
            let get = |i: usize| parts.get(i).cloned().unwrap_or_default();
            println!("agenda: contact nou {}", get(0));
            items.push(Item { fields: [get(0), get(1), get(2), get(3)], contact: true });
        }
        _ => {
            println!("agenda: comenzi: azi, lista, adauga <data> [ora] <text>, contacte [cuvant], contact-nou <nume>, <telefon>, <e-mail>, <nota>");
            return 1;
        }
    }
    if matches!(cmd, "adauga" | "contact-nou") {
        sort(&mut items);
        if let Err(e) = store.save(&items) {
            println!("agenda: nu am salvat: {}", e);
            return 1;
        }
        let (e, c) = counts(&items);
        println!("agenda: salvata ({} evenimente, {} contacte)", e, c);
    }
    0
}

// ---- the window ----

struct Form {
    /// The index of the item changed, None for a new one.
    editing: Option<usize>,
    fields: [String; 4],
    at: usize,
}

struct App {
    store: Option<Store>,
    locked: String,
    items: Vec<Item>,
    contacts: bool,
    filter: String,
    pick: usize,
    top: usize,
    form: Option<Form>,
    /// Delete pressed once on this item.
    asking: Option<usize>,
    message: String,
    today: Option<Date>,
}

const EVENT_LABELS: [&str; 3] = ["Data (AAAA-LL-ZZ)", "Ora (HH:MM, poate lipsi)", "Ce"];
const CONTACT_LABELS: [&str; 4] = ["Nume", "Telefon", "E-mail", "Nota"];

impl App {
    fn unlock(&mut self) {
        self.today = today();
        match Store::unlock().and_then(|s| s.load().map(|items| (s, items))) {
            Ok((s, items)) => {
                let (e, c) = counts(&items);
                println!("agenda: deschisa ({} evenimente, {} contacte)", e, c);
                self.items = items;
                self.store = Some(s);
                self.locked.clear();
                self.first_upcoming();
            }
            Err(e) => {
                println!("agenda: blocata: {}", e);
                self.locked = e;
            }
        }
    }

    /// The indexes of the items shown: this tab, after the filter.
    fn shown(&self) -> Vec<usize> {
        let words: Vec<String> = self.filter.to_lowercase().split_whitespace().map(String::from).collect();
        (0..self.items.len()).filter(|&i| self.items[i].contact == self.contacts && self.items[i].matches(&words)).collect()
    }

    /// On the agenda tab: the first event from today on.
    fn first_upcoming(&mut self) {
        let shown = self.shown();
        self.pick = match (self.contacts, self.today) {
            (false, Some(t)) => shown.iter().position(|&i| self.items[i].date().is_some_and(|d| d >= t)).unwrap_or(shown.len().saturating_sub(1)),
            _ => 0,
        };
        self.top = self.pick.saturating_sub(ROWS / 2);
    }

    fn save(&mut self, what: &str) {
        sort(&mut self.items);
        let Some(store) = &self.store else { return };
        match store.save(&self.items) {
            Ok(()) => {
                let (e, c) = counts(&self.items);
                println!("agenda: {}; salvata ({} evenimente, {} contacte)", what, e, c);
                self.message = format!("{}; salvat criptat", what);
            }
            Err(e) => {
                println!("agenda: nu am salvat: {}", e);
                self.message = format!("NU am salvat: {}", e);
            }
        }
    }

    fn open_form(&mut self, editing: Option<usize>) {
        let mut fields: [String; 4] = Default::default();
        match editing {
            Some(i) => fields = self.items[i].fields.clone(),
            None if !self.contacts => fields[0] = self.today.map(date_text).unwrap_or_default(),
            None => {}
        }
        self.form = Some(Form { editing, fields, at: if editing.is_none() && !self.contacts { 1 } else { 0 } });
        self.asking = None;
    }

    /// Checks the form and puts it in the list; false when something is wrong (the form stays).
    fn finish_form(&mut self) -> bool {
        let Some(f) = &self.form else { return true };
        let fields: [String; 4] = f.fields.clone().map(|s| clean(&s));
        let item = if self.contacts {
            if fields[0].is_empty() {
                self.message = String::from("lipseste numele");
                return false;
            }
            Item { fields, contact: true }
        } else {
            let Some(date) = parse_date(&fields[0]) else {
                self.message = String::from("data trebuie sa fie AAAA-LL-ZZ (de exemplu 2026-12-24)");
                return false;
            };
            let hour = if fields[1].is_empty() {
                String::new()
            } else {
                match parse_hour(&fields[1]) {
                    Some(h) => format!("{:02}:{:02}", h.0, h.1),
                    None => {
                        self.message = String::from("ora trebuie sa fie HH:MM (sau goala)");
                        return false;
                    }
                }
            };
            if fields[2].is_empty() {
                self.message = String::from("lipseste textul");
                return false;
            }
            Item { fields: [date_text(date), hour, fields[2].clone(), String::new()], contact: false }
        };
        let editing = f.editing;
        let what = match editing {
            Some(i) => {
                self.items[i] = item;
                if self.contacts { "contact schimbat" } else { "eveniment schimbat" }
            }
            None => {
                self.items.push(item);
                if self.contacts { "contact nou" } else { "eveniment nou" }
            }
        };
        self.form = None;
        self.save(what);
        true
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        if self.store.is_none() {
            match k {
                '\u{1b}' => return false,
                '\n' => self.unlock(),
                _ => {}
            }
            return true;
        }
        if let Some(f) = &mut self.form {
            let n = if self.contacts { 4 } else { 3 };
            match k {
                '\u{1b}' => {
                    self.form = None;
                    self.message = String::from("renuntat");
                }
                '\t' | KEY_DOWN => f.at = (f.at + 1) % n,
                KEY_UP => f.at = (f.at + n - 1) % n,
                '\n' => {
                    let _ = self.finish_form();
                }
                '\u{8}' => {
                    f.fields[f.at].pop();
                }
                c if !c.is_control() && (c as u32) < 0xF700 => {
                    if f.fields[f.at].chars().count() < 120 {
                        f.fields[f.at].push(c);
                    }
                }
                _ => {}
            }
            return true;
        }
        let shown = self.shown();
        if k != KEY_DELETE {
            self.asking = None;
        }
        match k {
            '\u{1b}' => {
                if self.filter.is_empty() {
                    return false;
                }
                self.filter.clear();
                self.first_upcoming();
            }
            '\t' => {
                self.contacts = !self.contacts;
                self.filter.clear();
                self.first_upcoming();
            }
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(shown.len().saturating_sub(1)),
            '\u{E}' => self.open_form(None),
            '\n' => {
                if let Some(&i) = shown.get(self.pick) {
                    self.open_form(Some(i));
                }
            }
            KEY_DELETE => {
                if let Some(&i) = shown.get(self.pick) {
                    if self.asking == Some(i) {
                        self.items.remove(i);
                        self.asking = None;
                        self.save(if self.contacts { "contact sters" } else { "eveniment sters" });
                        self.pick = self.pick.min(self.shown().len().saturating_sub(1));
                    } else {
                        self.asking = Some(i);
                        self.message = format!("Sigur? Del inca o data sterge: {}", self.items[i].fields[if self.contacts { 0 } else { 2 }]);
                    }
                }
            }
            '\u{8}' => {
                self.filter.pop();
                self.pick = 0;
            }
            c if !c.is_control() && (c as u32) < 0xF700 => {
                self.filter.push(c);
                self.pick = 0;
            }
            _ => {}
        }
        if self.pick < self.top {
            self.top = self.pick;
        } else if self.pick >= self.top + ROWS {
            self.top = self.pick + 1 - ROWS;
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if self.store.is_none() {
            self.unlock();
            return true;
        }
        if y < 40 && self.form.is_none() {
            let want_contacts = x >= 140 && x < 270;
            if (x < 270) && want_contacts != self.contacts {
                return self.key('\t');
            }
            return true;
        }
        if y >= BAR_Y && self.form.is_none() {
            if let Some(&(_, _, _, k)) = BUTTONS.iter().find(|(bx, bw, _, _)| (*bx..bx + bw).contains(&x)) {
                return self.key(k);
            }
            return true;
        }
        if let Some(f) = &mut self.form {
            let n = if self.contacts { 4 } else { 3 };
            for i in 0..n {
                if (110 + i * 56..110 + i * 56 + 40).contains(&y) {
                    f.at = i;
                }
            }
            return true;
        }
        if y >= LIST_Y && y < LIST_Y + ROWS * ROW {
            let row = self.top + (y - LIST_Y) / ROW;
            if row < self.shown().len() {
                self.asking = None;
                self.pick = row;
            }
        }
        true
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        for (i, (x, label)) in [(10usize, "Agenda"), (140, "Contacte")].into_iter().enumerate() {
            let on = (i == 1) == self.contacts;
            c.fill(x, 8, 124, 28, if on { TAB_ON } else { TAB_OFF });
            c.text(x + (124 - label.len() * 12) / 2, 14, label, WHITE, 2);
        }
        if let Some(t) = self.today {
            c.text(W - 170, 18, &format!("Azi: {}", date_text(t)), TEXT, 1);
        }
        if self.store.is_none() {
            c.text(20, 80, "Agenda e criptata si blocata.", TEXT, 2);
            c.text(20, 120, &self.locked, ASK, 1);
            c.text(20, 150, "Enter sau un clic = incearca din nou, Esc = inchide.", DIM, 1);
            win.present_all(c);
            return;
        }
        if let Some(f) = &self.form {
            let labels: &[&str] = if self.contacts { &CONTACT_LABELS } else { &EVENT_LABELS };
            let title = match (f.editing, self.contacts) {
                (None, false) => "Eveniment nou",
                (None, true) => "Contact nou",
                (Some(_), false) => "Schimba evenimentul",
                (Some(_), true) => "Schimba contactul",
            };
            c.text(20, 60, title, TEXT, 2);
            for (i, label) in labels.iter().enumerate() {
                let y = 110 + i * 56;
                c.text(20, y, label, DIM, 1);
                c.fill(20, y + 12, W - 40, 26, if i == f.at { FIELD_ON } else { FIELD });
                let mut shown = f.fields[i].clone();
                if i == f.at {
                    shown.push('_');
                }
                c.text(26, y + 18, &shown, TEXT, 1);
            }
            c.text(20, BAR_Y + 4, "Tab / sageti = alt camp, Enter = salveaza, Esc = renunta", DIM, 1);
            c.text(20, BAR_Y + 22, &self.message, ASK, 1);
            win.present_all(c);
            return;
        }
        let shown = self.shown();
        let what = if self.contacts { "contacte" } else { "evenimente" };
        let head = if self.filter.is_empty() {
            format!("{} {} (scrie ca sa cauti)", shown.len(), what)
        } else {
            format!("Caut: {}_   ({} {})", self.filter, shown.len(), what)
        };
        c.text(16, 52, &head, TEXT, 1);
        if shown.is_empty() {
            c.text(16, LIST_Y + 8, if self.contacts { "Niciun contact. Ctrl+N adauga unul." } else { "Niciun eveniment. Ctrl+N adauga unul." }, DIM, 1);
        }
        for (row, &i) in shown.iter().enumerate().skip(self.top).take(ROWS) {
            let y = LIST_Y + (row - self.top) * ROW;
            if row == self.pick {
                c.fill(8, y, W - 16, ROW, if self.asking == Some(i) { 0x00_F5_D9_A8 } else { PICK });
            }
            let it = &self.items[i];
            let color = match (it.contact, it.date(), self.today) {
                (false, Some(d), Some(t)) if d == t => TODAY,
                (false, Some(d), Some(t)) if d < t => DIM,
                _ => TEXT,
            };
            let mut line = it.line();
            line.truncate(line.char_indices().nth(110).map_or(line.len(), |(b, _)| b));
            c.text(16, y + 6, &line, color, 1);
        }
        for (bx, bw, label, _) in BUTTONS {
            c.fill(bx, BAR_Y, bw, 24, BUTTON);
            c.text(bx + (bw - label.len() * 6) / 2, BAR_Y + 8, label, WHITE, 1);
        }
        c.text(400, BAR_Y + 8, "Tab = Agenda / Contacte, Esc = inchide", DIM, 1);
        c.text(16, BAR_Y + 34, &self.message, if self.asking.is_some() { ASK } else { DIM }, 1);
        win.present_all(c);
    }
}

static mut PIXELS: [u32; W * H] = [0; W * H];

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if let Some(&cmd) = args.first() {
        return terminal(cmd, &args[1..]);
    }
    let win = match Window::open("Agenda", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("agenda: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App {
        store: None,
        locked: String::new(),
        items: Vec::new(),
        contacts: false,
        filter: String::new(),
        pick: 0,
        top: 0,
        form: None,
        asking: None,
        message: String::new(),
        today: None,
    };
    app.unlock();
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => app.key(k),
            Event::Ctrl('n') => app.key('\u{E}'),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => app.click(x, y),
            _ => true,
        };
        if !go_on {
            break;
        }
        app.draw(&mut c, &win);
    }
    println!("agenda: inchisa");
    0
}
