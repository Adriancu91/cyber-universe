//! Scheduled tasks (P6-TUF-64, coada #62 of the TUF lab = O2): the window over `<config>/planificate.txt`, the list the
//! kernel runs at fixed times (`kernel/src/planificate.rs`; the rules are shared: `user/src/planificare.rs`).
//! Each line: name, when (zilnic HH:MM | <zi> HH:MM | la N ore), what (copii | amintire <text> | porneste <program>),
//! on / off, the next run and the last result.
//! Keys: Up / Down choose; Ctrl+N = a new task (a form: Tab / arrows move, Enter checks it); Space = on / off;
//! Delete = remove. Every change asks "Sigur?" first: Enter = yes, Esc = no. Esc closes.
//! Inspiration (ideas only): the task scheduler of desktop systems. Our own code.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../planificare.rs"]
mod reguli;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, write};
use reguli::{Task, action_text, date_text, line_of, next, parse, parse_action, parse_when, when_text};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const W: usize = 760;
const H: usize = 480;
const LIST_Y: usize = 76;
const ROW: usize = 22;
const ROWS: usize = 14;
const BAR_Y: usize = H - 56;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_70_7C_88;
const PICK: u32 = 0x00_CF_E3_F7;
const OFF: u32 = 0x00_98_A0_A8;
const ERR: u32 = 0x00_B0_20_20;
const BUTTON: u32 = 0x00_20_70_C0;
const ASK: u32 = 0x00_B8_74_10;
const ASK_BG: u32 = 0x00_F5_D9_A8;
const WHITE: u32 = 0x00_FF_FF_FF;
const FIELD: u32 = 0x00_FF_FF_FF;
const FIELD_ON: u32 = 0x00_FF_F4_D6;

/// Bottom buttons: (x, w, label, key).
const BUTTONS: [(usize, usize, &str, char); 3] = [(16, 120, "Nou (Ctrl+N)", '\u{E}'), (146, 160, "Porneste/opreste (Spatiu)", ' '), (316, 110, "Sterge (Del)", KEY_DELETE)];

const LABELS: [&str; 3] = ["Nume (litere mici, cifre, -)", "Cand: zilnic 08:00 | vineri 20:30 | la 4 ore", "Ce face: copii | amintire <text> | porneste <program>"];

static mut PIXELS: [u32; W * H] = [0; W * H];

fn read_text(path: &str) -> Option<String> {
    let size = cyber_user::stat(path);
    if size < 0 || size > 64 * 1024 {
        return None;
    }
    let fd = open(path);
    if fd < 0 {
        return None;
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
    Some(String::from_utf8_lossy(&data).into_owned())
}

/// `<path>.nou` first, then it takes the old file's place (a full disk never leaves half a list).
fn write_text(path: &str, text: &str) -> Result<(), String> {
    let new = format!("{}.nou", path);
    let _ = cyber_user::remove(&new);
    let r = create(&new, false);
    if r < 0 {
        return Err(format!("{}: {}", new, error_text(r)));
    }
    let fd = open(&new);
    if fd < 0 {
        return Err(format!("{}: {}", new, error_text(fd)));
    }
    let n = write(fd as u64, text.as_bytes());
    close(fd);
    if n != text.len() as i64 {
        let _ = cyber_user::remove(&new);
        return Err(format!("{}: scriere incompleta", path));
    }
    let _ = cyber_user::remove(path);
    let r = cyber_user::rename(&new, path);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

/// The config folder: the one with the list, else the stick's when it exists, else the test disk's (as the kernel).
fn dir() -> &'static str {
    for d in ["/usb/config", "/disk/config"] {
        if cyber_user::stat(&format!("{}/planificate.txt", d)) >= 0 {
            return d;
        }
    }
    if cyber_user::stat("/usb/config") >= 0 || cyber_user::stat("/usb") >= 0 { "/usb/config" } else { "/disk/config" }
}

/// The clock shown on the bar (the computer's clock + `fus_orar`), seconds since 1970; 0 without a clock.
fn local_now() -> u64 {
    let Some(t) = cyber_user::time() else { return 0 };
    let mut buf = [0u8; 512];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf)) as i64;
    let (y, m, d) = (t.year as i64, t.month as i64, t.day as i64);
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    (days * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64 + zone * 3600).max(0) as u64
}

enum Change {
    Add(Task),
    Remove(usize),
    Switch(usize),
}

struct Form {
    fields: [String; 3],
    at: usize,
}

struct App {
    dir: &'static str,
    tasks: Vec<Task>,
    bad: Vec<String>,
    /// (name, last run, result) from `planificate.stare`.
    state: Vec<(String, u64, String)>,
    pick: usize,
    top: usize,
    form: Option<Form>,
    asking: Option<Change>,
    message: String,
    now: u64,
}

impl App {
    fn list_path(&self) -> String {
        format!("{}/planificate.txt", self.dir)
    }

    fn state_path(&self) -> String {
        format!("{}/planificate.stare", self.dir)
    }

    fn load(&mut self) {
        let (tasks, bad) = parse(&read_text(&self.list_path()).unwrap_or_default());
        self.tasks = tasks;
        self.bad = bad;
        self.state = read_text(&self.state_path())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut w = l.splitn(3, ' ');
                let (n, t) = (w.next()?, w.next()?.parse().ok()?);
                Some((String::from(n), t, String::from(w.next().unwrap_or(""))))
            })
            .collect();
        self.pick = self.pick.min(self.tasks.len().saturating_sub(1));
        self.now = local_now();
    }

    fn describe(&self, c: &Change) -> String {
        match c {
            Change::Add(t) => format!("adaug `{}`: {}, {}", t.name, when_text(&t.when), action_text(&t.action)),
            Change::Remove(i) => format!("sterg `{}`", self.tasks[*i].name),
            Change::Switch(i) => format!("{} `{}`", if self.tasks[*i].on { "opresc" } else { "pornesc" }, self.tasks[*i].name),
        }
    }

    fn ask(&mut self, c: Change) {
        let what = self.describe(&c);
        println!("planificate: Sigur? {}", what);
        self.message = format!("Sigur? {}  (Enter = da, Esc = nu)", what);
        self.asking = Some(c);
    }

    /// Writes the list again (comments kept) with the change made.
    fn apply(&mut self, c: Change) -> Result<String, String> {
        let what = self.describe(&c);
        let old = read_text(&self.list_path()).unwrap_or_default();
        let mut tasks = self.tasks.clone();
        let mut added = None;
        match c {
            Change::Add(t) => {
                if tasks.iter().any(|x| x.name == t.name) {
                    return Err(format!("exista deja `{}`", t.name));
                }
                if tasks.len() >= reguli::MAX_TASKS {
                    return Err(format!("cel mult {} sarcini", reguli::MAX_TASKS));
                }
                added = Some(t.name.clone());
                tasks.push(t);
            }
            Change::Remove(i) => {
                tasks.remove(i);
            }
            Change::Switch(i) => tasks[i].on = !tasks[i].on,
        }
        let mut text: String = old.lines().filter(|l| l.trim().starts_with('#')).map(|l| format!("{}\n", l)).collect();
        if text.is_empty() {
            text.push_str("# nume | cand | ce face | pornit|oprit   (vezi `ajutor planificate`)\n");
        }
        for t in &tasks {
            text.push_str(&line_of(t));
            text.push('\n');
        }
        if cyber_user::stat(self.dir) < 0 {
            let _ = create(self.dir, true);
        }
        write_text(&self.list_path(), &text)?;
        if let Some(name) = added {
            // It starts counting now: nothing runs the moment it is added (the kernel does the same).
            let mut st: String = self.state.iter().filter(|(n, ..)| *n != name).map(|(n, t, r)| format!("{} {} {}\n", n, t, r)).collect();
            st.push_str(&format!("{} {} nou\n", name, local_now()));
            write_text(&self.state_path(), &st)?;
        }
        self.load();
        Ok(what)
    }

    fn check_form(&self, f: &Form) -> Result<Task, String> {
        let name = f.fields[0].trim();
        reguli::name_ok(name)?;
        let w: Vec<&str> = f.fields[1].split_whitespace().collect();
        let a: Vec<&str> = f.fields[2].split_whitespace().collect();
        if f.fields.iter().any(|x| x.contains('|')) {
            return Err(String::from("fara `|` in campuri"));
        }
        Ok(Task { name: String::from(name), when: parse_when(&w)?, action: parse_action(&a)?, on: true })
    }

    /// Returns false when the window should close.
    fn key(&mut self, k: char) -> bool {
        if let Some(c) = self.asking.take() {
            if k == '\n' {
                match self.apply(c) {
                    Ok(what) => {
                        println!("planificate: salvat ({})", what);
                        self.message = format!("Salvat: {}", what);
                        self.form = None;
                    }
                    Err(e) => {
                        println!("planificate: nu s-a salvat: {}", e);
                        self.message = format!("Nu s-a salvat: {}", e);
                    }
                }
            } else {
                println!("planificate: renuntat");
                self.message = String::from("Renuntat; nimic schimbat.");
            }
            return true;
        }
        if let Some(f) = &mut self.form {
            match k {
                '\u{1B}' => {
                    self.form = None;
                    self.message.clear();
                }
                '\t' | KEY_DOWN => f.at = (f.at + 1) % 3,
                KEY_UP => f.at = (f.at + 2) % 3,
                '\u{8}' => {
                    f.fields[f.at].pop();
                }
                '\n' => {
                    let r = self.check_form(self.form.as_ref().unwrap());
                    match r {
                        Ok(t) => self.ask(Change::Add(t)),
                        Err(e) => {
                            println!("planificate: formular gresit: {}", e);
                            self.message = e;
                        }
                    }
                }
                c if (' '..='~').contains(&c) && f.fields[f.at].len() < 80 => f.fields[f.at].push(c),
                _ => {}
            }
            return true;
        }
        match k {
            '\u{1B}' => return false,
            '\u{E}' => {
                self.form = Some(Form { fields: [String::new(), String::from("zilnic 08:00"), String::from("amintire ")], at: 0 });
                self.message.clear();
                println!("planificate: formular nou");
            }
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(self.tasks.len().saturating_sub(1)),
            ' ' if !self.tasks.is_empty() => self.ask(Change::Switch(self.pick)),
            KEY_DELETE if !self.tasks.is_empty() => self.ask(Change::Remove(self.pick)),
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
        if (BAR_Y..BAR_Y + 24).contains(&y) && self.form.is_none() {
            if let Some((.., k)) = BUTTONS.iter().find(|(bx, bw, ..)| (*bx..bx + bw).contains(&x)) {
                return self.key(*k);
            }
        }
        if self.form.is_none() && self.asking.is_none() && y >= LIST_Y && y < LIST_Y + ROWS * ROW * 2 {
            let row = self.top + (y - LIST_Y) / (ROW * 2);
            if row < self.tasks.len() {
                self.pick = row;
            }
        }
        true
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Sarcini planificate", TEXT, 2);
        let clock = if self.now == 0 { String::from("ora necunoscuta") } else { format!("Acum: {}", date_text(self.now)) };
        c.text(W - 16 - clock.len() * 6, 18, &clock, TEXT, 1);
        if let Some(f) = &self.form {
            c.text(20, 56, "Sarcina noua", TEXT, 2);
            for (i, label) in LABELS.iter().enumerate() {
                let y = 100 + i * 60;
                c.text(20, y, label, DIM, 1);
                c.fill(20, y + 12, W - 40, 26, if i == f.at { FIELD_ON } else { FIELD });
                let mut shown = f.fields[i].clone();
                if i == f.at {
                    shown.push('_');
                }
                c.text(26, y + 20, &shown, TEXT, 1);
            }
            c.text(20, 300, "Exemple: `copie-seara`, `vineri 20:30`, `copii`;  `pastile`, `zilnic 08:00`, `amintire ia pastilele`;", DIM, 1);
            c.text(20, 316, "`agenda-dimineata`, `zilnic 07:30`, `porneste agenda`.", DIM, 1);
            c.text(20, BAR_Y + 4, "Tab / sageti = alt camp, Enter = verifica si salveaza, Esc = renunta", DIM, 1);
            c.text(20, BAR_Y + 24, &self.message, if self.asking.is_some() { ASK } else { ERR }, 1);
            win.present_all(c);
            return;
        }
        c.text(16, 46, &format!("{} sarcini in {}  (copiile automate ale sistemului: Setari > Pornire)", self.tasks.len(), self.list_path()), DIM, 1);
        if self.tasks.is_empty() {
            c.text(16, LIST_Y + 8, "Nicio sarcina. Ctrl+N adauga una (de ex. o amintire zilnica la 08:00).", DIM, 1);
        }
        for (row, t) in self.tasks.iter().enumerate().skip(self.top).take(ROWS) {
            let y = LIST_Y + (row - self.top) * ROW * 2;
            if y + ROW * 2 > BAR_Y - 24 {
                break;
            }
            if row == self.pick {
                c.fill(8, y, W - 16, ROW * 2 - 2, if self.asking.is_some() { ASK_BG } else { PICK });
            }
            let st = self.state.iter().find(|(n, ..)| *n == t.name);
            let status = match (t.on, st) {
                (false, _) => String::from("OPRITA"),
                (true, Some((_, last, _))) if self.now > 0 => format!("urmeaza {}", date_text(next(&t.when, *last, self.now))),
                _ => String::from("porneste in cel mult un minut"),
            };
            let colour = if t.on { TEXT } else { OFF };
            c.text(16, y + 4, &t.name, colour, 1);
            c.text(180, y + 4, &when_text(&t.when), colour, 1);
            let mut what = action_text(&t.action);
            what.truncate(what.char_indices().nth(42).map_or(what.len(), |(b, _)| b));
            c.text(300, y + 4, &what, colour, 1);
            c.text(W - 16 - status.len() * 6, y + 4, &status, if t.on { BUTTON } else { OFF }, 1);
            let last = match st {
                Some((_, l, r)) if r != "nou" => format!("ultima data: {}  {}", date_text(*l), r),
                _ => String::from("n-a rulat inca"),
            };
            let mut last = last;
            last.truncate(last.char_indices().nth(118).map_or(last.len(), |(b, _)| b));
            c.text(30, y + 4 + ROW - 6, &last, if last.contains("EROARE") { ERR } else { DIM }, 1);
        }
        if let Some(b) = self.bad.first() {
            c.text(16, BAR_Y - 18, &format!("Rand gresit, sarit: {}", b), ERR, 1);
        }
        for (bx, bw, label, _) in BUTTONS {
            c.fill(bx, BAR_Y, bw, 24, BUTTON);
            c.text(bx + (bw - label.len() * 6) / 2, BAR_Y + 8, label, WHITE, 1);
        }
        c.text(440, BAR_Y + 8, "Sageti = alege, Esc = inchide", DIM, 1);
        c.text(16, BAR_Y + 32, &self.message, if self.asking.is_some() { ASK } else { TEXT }, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Planificate", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("planificate: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { dir: dir(), tasks: Vec::new(), bad: Vec::new(), state: Vec::new(), pick: 0, top: 0, form: None, asking: None, message: String::new(), now: 0 };
    app.load();
    println!("planificate: {} sarcini ({})", app.tasks.len(), app.list_path());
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
        app.now = local_now();
        app.draw(&mut c, &win);
    }
    println!("planificate: inchisa");
    0
}
