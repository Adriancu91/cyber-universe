//! Network app: the card's address, mask, gateway, DNS server, DHCP lease and packet counts (updated every
//! second), plus a ping box: type an address or a name, press Enter, see four answers. `Esc` closes it.
//! P6-TUF-55 (coada #53 of the TUF lab): the settings too — DHCP or a fixed address, a name server chosen by hand —
//! applied at once and saved for the next start (`retea*` keys in the settings file; changing them asks "Sigur?"
//! first), and a connection test in four steps: card and address, gateway, name server, internet.
//! Tab moves between the ping box, the mode, the fields and the buttons; Enter acts. Inspired by the network panels
//! of desktop systems (the same few fields and a step-by-step check); no code from them.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::net::{self, Ipv4, Mode};
use cyber_user::{error_text, println, settings};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const W: usize = 560;
const H: usize = 520;
const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BOX: u32 = 0x00_FF_FF_FF;
const EDGE: u32 = 0x00_A0_A8_B0;
const FOCUS: u32 = 0x00_20_70_C0;
const GOOD: u32 = 0x00_1A_7F_37;
const BAD: u32 = 0x00_B0_20_20;
const WARN: u32 = 0x00_A0_60_00;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;

/// The name the connection test looks up (and then reaches on port 443).
const TEST_NAME: &str = "github.com";

/// What Tab moves through.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Focus {
    Ping,
    Mode,
    Field(usize),
    Apply,
    Test,
}

const FIELD_NAMES: [&str; 4] = ["Adresa", "Masca", "Ruta", "DNS"];
const FIELD_Y: usize = 196;
const FIELD_X: usize = 90;
const FIELD_W: usize = 150;
const MODE_Y: usize = 170;
const BUTTONS_Y: usize = 300;
const APPLY_X: usize = 10;
const TEST_X: usize = 200;
const RESULTS_Y: usize = 336;

static mut PIXELS: [u32; W * H] = [0; W * H];

fn ip_text(ip: Ipv4) -> String {
    format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
}

struct App {
    target: String,
    focus: Focus,
    /// The mode being edited (not yet applied): fixed address or DHCP.
    fixed: bool,
    fields: [String; 4],
    /// "Aplica" pressed once: the next press applies.
    confirm: bool,
    results: Vec<(String, u32)>,
    status: String,
}

impl App {
    /// The editable copy of the kernel's current mode.
    fn load_mode(&mut self) {
        let info = net::info();
        match net::mode() {
            Ok(Mode::Fixed { ip, mask, gateway, dns }) => {
                self.fixed = true;
                self.fields = [ip_text(ip), ip_text(mask), ip_text(gateway), ip_text(dns)];
            }
            Ok(Mode::Dhcp { dns }) => {
                self.fixed = false;
                // DHCP's values as a starting point for a fixed address; the DNS field only when chosen by hand.
                let i = info.as_ref();
                let show = |ip: Option<Ipv4>| ip.filter(|a| *a != [0; 4]).map(ip_text).unwrap_or_default();
                self.fields = [show(i.map(|i| i.ip)), show(i.map(|i| i.mask)), show(i.map(|i| i.gateway)), show(dns)];
            }
            Err(_) => {}
        }
    }

    fn add_result(&mut self, line: String, color: u32) {
        println!("retea: {}", line);
        self.results.push((line, color));
    }

    /// Resolves the typed name, then pings it four times (drawing after each answer).
    fn ping(&mut self, c: &mut Canvas, win: &Window) {
        self.results.clear();
        let name = self.target.clone();
        let ip = match net::resolve(&name) {
            Ok(ip) => ip,
            Err(e) => {
                self.add_result(format!("{}: {}", name, error_text(e)), BAD);
                return;
            }
        };
        for seq in 1..=4u16 {
            match net::ping(ip, seq, 2000) {
                Ok(ms) => self.add_result(format!("ping {}: raspuns in {} ms", ip_text(ip), ms), GOOD),
                Err(e) => self.add_result(format!("ping {}: {}", ip_text(ip), error_text(e)), BAD),
            }
            self.draw(c, win);
        }
    }

    /// The mode the fields describe, or what is wrong with them.
    fn wanted(&self) -> Result<Mode, String> {
        let field = |i: usize| -> Result<Option<Ipv4>, String> {
            let t = self.fields[i].trim();
            if t.is_empty() {
                return Ok(None);
            }
            net::parse_ip(t).map(Some).ok_or_else(|| format!("{}: \"{}\" nu e o adresa (ex. 192.168.1.20)", FIELD_NAMES[i], t))
        };
        if !self.fixed {
            return Ok(Mode::Dhcp { dns: field(3)? });
        }
        let ip = field(0)?.ok_or("Adresa lipseste")?;
        let mask = field(1)?.ok_or("Masca lipseste (de obicei 255.255.255.0)")?;
        let gateway = field(2)?.unwrap_or([0; 4]);
        let dns = field(3)?.unwrap_or([0; 4]);
        Ok(Mode::Fixed { ip, mask, gateway, dns })
    }

    /// 🟡 First press: says what will happen. Second: applies now and saves for the next start.
    fn apply(&mut self) {
        let mode = match self.wanted() {
            Ok(m) => m,
            Err(e) => {
                self.confirm = false;
                self.status = e;
                println!("retea: {}", self.status);
                return;
            }
        };
        if !self.confirm {
            self.confirm = true;
            self.status = match mode {
                Mode::Fixed { ip, .. } => format!("Sigur? Adresa fixa {}; conexiunile deschise se pot rupe. Apasa Aplica inca o data.", ip_text(ip)),
                Mode::Dhcp { dns: Some(d) } => format!("Sigur? DHCP, cu DNS {} ales de mana. Apasa Aplica inca o data.", ip_text(d)),
                Mode::Dhcp { dns: None } => "Sigur? Adresa de la DHCP (automat). Apasa Aplica inca o data.".to_string(),
            };
            println!("retea: intreb: {}", self.status);
            return;
        }
        self.confirm = false;
        if let Err(e) = net::set_mode(mode) {
            self.status = match e {
                cyber_user::E_INVALID => "adresa, masca si ruta nu se potrivesc (ruta trebuie sa fie in aceeasi retea)".to_string(),
                e => format!("nu s-a schimbat: {}", error_text(e)),
            };
            println!("retea: {}", self.status);
            return;
        }
        let saved = save(mode);
        self.status = match (mode, saved) {
            (Mode::Fixed { ip, .. }, Ok(p)) => format!("aplicat: adresa fixa {}; salvat in {}", ip_text(ip), p),
            (Mode::Dhcp { .. }, Ok(p)) => format!("aplicat: DHCP; salvat in {}", p),
            (_, Err(e)) => format!("aplicat acum, dar nu s-a salvat pentru pornirea urmatoare: {}", error_text(e)),
        };
        println!("retea: {}", self.status);
    }

    /// The four-step check, each line with what to do when it fails.
    fn test(&mut self, c: &mut Canvas, win: &Window) {
        self.results.clear();
        let Some(i) = net::info() else {
            self.add_result("1. placa: nicio placa de retea cunoscuta".to_string(), BAD);
            return;
        };
        if i.ip == [0; 4] {
            self.add_result("1. adresa: lipseste (DHCP nu a raspuns); verifica cablul sau pune o adresa fixa".to_string(), BAD);
            return;
        }
        self.add_result(format!("1. placa si adresa: {} (masca {})", ip_text(i.ip), ip_text(i.mask)), GOOD);
        self.draw(c, win);
        if i.gateway == [0; 4] {
            self.add_result("2. ruta: nu e setata; fara ea nu se iese din reteaua locala".to_string(), BAD);
        } else {
            match net::ping(i.gateway, 1, 2000) {
                Ok(ms) => self.add_result(format!("2. ruta {}: raspunde in {} ms", ip_text(i.gateway), ms), GOOD),
                Err(e) => self.add_result(format!("2. ruta {}: {} (verifica adresa rutei)", ip_text(i.gateway), error_text(e)), BAD),
            }
        }
        self.draw(c, win);
        if i.dns == [0; 4] {
            self.add_result("3. DNS: niciun server; pune unul (ex. ruta, sau 1.1.1.1)".to_string(), BAD);
            return;
        }
        let ip = match net::resolve(TEST_NAME) {
            Ok(ip) => {
                self.add_result(format!("3. DNS {}: {} -> {}", ip_text(i.dns), TEST_NAME, ip_text(ip)), GOOD);
                ip
            }
            Err(e) if e == net::E_NO_NAME => {
                self.add_result(format!("3. DNS {}: serverul raspunde, dar nu stie {}", ip_text(i.dns), TEST_NAME), WARN);
                return;
            }
            Err(e) => {
                self.add_result(format!("3. DNS {}: {} (alt server DNS?)", ip_text(i.dns), error_text(e)), BAD);
                return;
            }
        };
        self.draw(c, win);
        match net::TcpStream::connect(ip, 443, 4000) {
            Ok(_) => self.add_result(format!("4. internet: {} raspunde (HTTPS)", TEST_NAME), GOOD),
            Err(e) => self.add_result(format!("4. internet: {}: {}", TEST_NAME, error_text(e)), BAD),
        }
    }

    fn order(&self) -> Vec<Focus> {
        let mut v = alloc::vec![Focus::Ping, Focus::Mode];
        if self.fixed {
            v.extend([Focus::Field(0), Focus::Field(1), Focus::Field(2)]);
        }
        v.extend([Focus::Field(3), Focus::Apply, Focus::Test]);
        v
    }

    fn next_focus(&mut self) {
        let order = self.order();
        let at = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = order[(at + 1) % order.len()];
    }

    fn edited(&mut self) -> Option<&mut String> {
        match self.focus {
            Focus::Ping => Some(&mut self.target),
            Focus::Field(i) => Some(&mut self.fields[i]),
            _ => None,
        }
    }

    fn key(&mut self, k: char, c: &mut Canvas, win: &Window) -> bool {
        if k != '\n' || self.focus != Focus::Apply {
            self.confirm = false;
        }
        match k {
            '\u{1b}' => return false,
            '\t' => self.next_focus(),
            '\n' | ' ' if self.focus == Focus::Mode => {
                self.fixed = !self.fixed;
                println!("retea: mod ales: {}", if self.fixed { "adresa fixa" } else { "DHCP" });
            }
            '\n' => match self.focus {
                Focus::Ping if !self.target.is_empty() => self.ping(c, win),
                Focus::Field(_) => self.next_focus(),
                Focus::Apply => self.apply(),
                Focus::Test => self.test(c, win),
                _ => {}
            },
            '\u{8}' => {
                if let Some(s) = self.edited() {
                    s.pop();
                }
            }
            ch if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' => {
                if let Some(s) = self.edited()
                    && s.len() < 63
                {
                    s.push(ch);
                }
            }
            _ => {}
        }
        true
    }

    fn click(&mut self, x: usize, y: usize, c: &mut Canvas, win: &Window) {
        self.confirm = self.confirm && (APPLY_X..APPLY_X + 170).contains(&x) && (BUTTONS_Y..BUTTONS_Y + 24).contains(&y);
        if (132..152).contains(&y) {
            self.focus = Focus::Ping;
        } else if (MODE_Y..MODE_Y + 20).contains(&y) {
            self.focus = Focus::Mode;
            if x < 130 {
                self.fixed = false;
            } else if x < 270 {
                self.fixed = true;
            }
        } else if let Some(i) = (0..4).find(|i| (FIELD_Y + i * 24..FIELD_Y + i * 24 + 20).contains(&y)) {
            if i == 3 || self.fixed {
                self.focus = Focus::Field(i);
            }
        } else if (BUTTONS_Y..BUTTONS_Y + 24).contains(&y) {
            if (APPLY_X..APPLY_X + 170).contains(&x) {
                self.focus = Focus::Apply;
                self.apply();
            } else if (TEST_X..TEST_X + 190).contains(&x) {
                self.focus = Focus::Test;
                self.test(c, win);
            }
        }
    }

    fn input(c: &mut Canvas, x: usize, y: usize, w: usize, text: &str, focused: bool, enabled: bool) {
        c.fill(x, y, w, 20, if focused { FOCUS } else { EDGE });
        c.fill(x + 1, y + 1, w - 2, 18, if enabled { BOX } else { BG });
        let shown = if focused { format!("{}_", text) } else { text.to_string() };
        c.text(x + 6, y + 6, &shown, if enabled { TEXT } else { DIM }, 1);
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(10, 10, "Retea", TEXT, 2);
        let Some(i) = net::info() else {
            c.text(10, 44, "Nicio placa de retea cunoscuta.", BAD, 1);
            win.present_all(c);
            return;
        };
        let mac: Vec<String> = i.mac.iter().map(|b| format!("{:02x}", b)).collect();
        let mode = match net::mode() {
            Ok(Mode::Fixed { .. }) => "adresa fixa",
            Ok(Mode::Dhcp { dns: Some(_) }) => "DHCP, DNS ales de mana",
            _ => "DHCP (automat)",
        };
        c.text(10, 40, &format!("Placa (MAC) {}   mod: {}", mac.join(":"), mode), TEXT, 1);
        let addr = if i.ip == [0; 4] { "Adresa: astept DHCP...".to_string() } else { format!("Adresa {}  masca {}", ip_text(i.ip), ip_text(i.mask)) };
        c.text(10, 56, &addr, TEXT, 1);
        c.text(10, 72, &format!("Ruta {}   DNS {}", ip_text(i.gateway), ip_text(i.dns)), TEXT, 1);
        let mut l = format!("Pachete trimise {}, primite {}", i.sent, i.received);
        if i.lease_s > 0 {
            l.push_str(&format!("   DHCP inca {} min", i.lease_s / 60));
        }
        c.text(10, 88, &l, DIM, 1);

        c.text(10, 118, "Ping la (adresa sau nume), apoi Enter:", TEXT, 1);
        Self::input(c, 10, 132, W - 20, &self.target, self.focus == Focus::Ping, true);

        c.text(10, MODE_Y - 12, "Setari (se aplica acum si raman la pornirea urmatoare):", TEXT, 1);
        for (k, (label, on)) in [("( ) DHCP automat", !self.fixed), ("( ) Adresa fixa", self.fixed)].iter().enumerate() {
            let x = 10 + k * 130;
            let label = if *on { label.replacen("( )", "(o)", 1) } else { label.to_string() };
            let color = if self.focus == Focus::Mode && *on { FOCUS } else { TEXT };
            c.text(x, MODE_Y + 6, &label, color, 1);
        }
        for (k, name) in FIELD_NAMES.iter().enumerate() {
            let y = FIELD_Y + k * 24;
            let enabled = k == 3 || self.fixed;
            c.text(10, y + 6, name, if enabled { TEXT } else { DIM }, 1);
            Self::input(c, FIELD_X, y, FIELD_W, &self.fields[k], self.focus == Focus::Field(k), enabled);
        }
        c.text(FIELD_X + FIELD_W + 10, FIELD_Y + 3 * 24 + 6, if self.fixed { "" } else { "gol = cel dat de DHCP" }, DIM, 1);
        for (x, w, label, f) in [(APPLY_X, 170, "Aplica", Focus::Apply), (TEST_X, 190, "Test conexiune", Focus::Test)] {
            c.fill(x, BUTTONS_Y, w, 24, if self.focus == f { FOCUS } else { BUTTON });
            if self.focus == f {
                c.fill(x + 2, BUTTONS_Y + 2, w - 4, 20, BUTTON);
            }
            c.text(x + 8, BUTTONS_Y + 4, label, WHITE, 2);
        }
        let status_color = if self.confirm { WARN } else { DIM };
        let chars: Vec<char> = self.status.chars().collect();
        for (k, part) in chars.chunks((W - 20) / 6).take(2).enumerate() {
            let s: String = part.iter().collect();
            c.text(10, BUTTONS_Y + 30 + k * 12 - 2, &s, status_color, 1);
        }
        for (k, (line, color)) in self.results.iter().enumerate().take(8) {
            let s: String = line.chars().take((W - 20) / 6).collect();
            c.text(10, RESULTS_Y + 24 + k * 16, &s, *color, 1);
        }
        c.text(10, H - 14, "Tab = urmatorul camp   Enter = ping / aplica / test   Esc = iesire", DIM, 1);
        win.present_all(c);
    }
}

/// Saves the mode in the settings file (`retea`, `retea_ip`, `retea_masca`, `retea_ruta`, `retea_dns`), every other
/// setting kept. With DHCP the address keys are emptied (the kernel ignores empty values).
fn save(mode: Mode) -> Result<&'static str, i64> {
    let mut old = [0u8; 4096];
    let text = settings::read(&mut old);
    let mut text = if text.is_empty() { String::from("# Setarile Cyber Universe\n") } else { String::from(text) };
    let show = |ip: Ipv4| if ip == [0; 4] { String::new() } else { ip_text(ip) };
    let values: [(&str, String); 5] = match mode {
        Mode::Dhcp { dns } => [
            ("retea", "dhcp".to_string()),
            ("retea_ip", String::new()),
            ("retea_masca", String::new()),
            ("retea_ruta", String::new()),
            ("retea_dns", dns.map(ip_text).unwrap_or_default()),
        ],
        Mode::Fixed { ip, mask, gateway, dns } => [
            ("retea", "fix".to_string()),
            ("retea_ip", ip_text(ip)),
            ("retea_masca", ip_text(mask)),
            ("retea_ruta", show(gateway)),
            ("retea_dns", show(dns)),
        ],
    };
    let mut out = alloc::vec![0u8; text.len() + 512];
    for (key, value) in values.iter() {
        let n = settings::with(&text, key, value, &mut out).ok_or(-28i64)?;
        text = String::from_utf8_lossy(&out[..n]).into_owned();
        out.resize(text.len() + 512, 0);
    }
    settings::save(text.as_bytes())
}

fn main() -> i64 {
    let win = match Window::open("Retea", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("network: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App {
        target: String::new(),
        focus: Focus::Ping,
        fixed: false,
        fields: Default::default(),
        confirm: false,
        results: Vec::new(),
        status: String::new(),
    };
    app.load_mode();
    // Start with the gateway filled in: the simplest check that the network works.
    if let Some(i) = net::info().filter(|i| i.gateway != [0; 4]) {
        app.target = ip_text(i.gateway);
    }
    app.draw(&mut c, &win);
    loop {
        match win.wait_event_for(1000) {
            Err(()) => break,
            Ok(Some(Event::Key(k))) => {
                if !app.key(k, &mut c, &win) {
                    break;
                }
            }
            Ok(Some(Event::Click { x, y, buttons })) if buttons & 1 != 0 => app.click(x, y, &mut c, &win),
            Ok(_) => {}
        }
        app.draw(&mut c, &win);
    }
    0
}
