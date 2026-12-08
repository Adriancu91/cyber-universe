//! Clock, calendar and alarms (P6-TUF-22, coada #20 of the TUF lab = O2). The time is the computer's clock plus the time
//! zone of the settings (`fus_orar`, as on the desktop bar). The network time (SNTP) is only READ and compared: the clock
//! is never changed. The calendar shows a month (Monday first) with today and Romania's legal holidays (Orthodox Easter
//! and Pentecost computed). Alarms live in `config/alarme.txt` (`HH:MM da|nu text`) and ring while the window is open.
//! Window keys: Left / Right = month, t = today, a = new alarm, Up / Down = choose one, space = on / off, Delete = remove,
//! n = network time, Esc = stop a ringing alarm or close.
//! From the terminal or the agent: `ceas acum | calendar [AAAA-LL] | paste AAAA | alarme | alarma HH:MM <text> |
//! sterge N | retea [server [port]] | placa [local | utc]`. C-195: `ceas placa local` = the computer's clock keeps the
//! local time (as Windows leaves it), so the time zone is not added to it (`ceas_placa` in the settings).
//! Inspiration (ideas only): the clock / calendar / alarm apps of phones and desktops; the Easter rule is the classic
//! Julian computus (as in Meeus) moved to the Gregorian calendar.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::net::{UdpSocket, parse_ip, resolve};
use cyber_user::{close, create, error_text, open, println, read, write};

cyber_user::entry!(main);
cyber_user::heap!(512 * 1024);

const W: usize = 700;
const H: usize = 440;
const CAL_X: usize = 380;
const CELL_W: usize = 44;
const CELL_H: usize = 34;
const CAL_Y: usize = 96;

const BG: u32 = 0x00_14_1C_28;
const PANEL: u32 = 0x00_1E_28_36;
const TEXT: u32 = 0x00_E6_EC_F2;
const DIM: u32 = 0x00_80_90_A4;
const TODAY: u32 = 0x00_20_70_C0;
const HOLIDAY: u32 = 0x00_E0_70_60;
const ON: u32 = 0x00_60_D0_80;
const RING: u32 = 0x00_C0_30_30;
const SEL: u32 = 0x00_2C_3A_4E;
const WHITE: u32 = 0x00_FF_FF_FF;

const MONTHS: [&str; 12] = ["ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie", "octombrie", "noiembrie", "decembrie"];
const DAYS: [&str; 7] = ["luni", "marti", "miercuri", "joi", "vineri", "sambata", "duminica"];
const DAY_HEADS: [&str; 7] = ["L", "Ma", "Mi", "J", "V", "S", "D"];

static mut PIXELS: [u32; W * H] = [0; W * H];

// ---- dates ----

/// Days since 1970-01-01 of a date (proleptic Gregorian).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day count since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// 0 = Monday .. 6 = Sunday (1970-01-01 was a Thursday).
fn weekday(days: i64) -> usize {
    (days + 3).rem_euclid(7) as usize
}

fn month_len(y: i64, m: u32) -> u32 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    (next - days_from_civil(y, m, 1)) as u32
}

/// Orthodox Easter: the Julian computus, moved to the Gregorian calendar (+13 days for 1900..2099, the rule's range).
fn orthodox_easter(y: i64) -> (i64, u32, u32) {
    let (a, b, c) = (y % 4, y % 7, y % 19);
    let d = (19 * c + 15) % 30;
    let e = (2 * a + 4 * b - d + 34) % 7;
    let month = ((d + e + 114) / 31) as u32;
    let day = ((d + e + 114) % 31 + 1) as u32;
    // The Julian date as a day count read with the Gregorian rule, then the calendars' gap.
    let gap = y / 100 - y / 400 - 2;
    civil_from_days(days_from_civil(y, month, day) + gap)
}

/// Romania's legal holidays of a month (Codul muncii, art. 139): (day, name).
fn holidays(y: i64, m: u32) -> Vec<(u32, &'static str)> {
    let mut out: Vec<(u32, &'static str)> = match m {
        1 => alloc::vec![(1, "Anul Nou"), (2, "Anul Nou"), (6, "Boboteaza"), (7, "Sf. Ioan"), (24, "Unirea Principatelor")],
        5 => alloc::vec![(1, "Ziua Muncii")],
        6 => alloc::vec![(1, "Ziua Copilului")],
        8 => alloc::vec![(15, "Adormirea Maicii Domnului")],
        11 => alloc::vec![(30, "Sf. Andrei")],
        12 => alloc::vec![(1, "Ziua Nationala"), (25, "Craciunul"), (26, "Craciunul")],
        _ => Vec::new(),
    };
    let easter = days_from_civil(orthodox_easter(y).0, orthodox_easter(y).1, orthodox_easter(y).2);
    for (off, name) in [(-2, "Vinerea Mare"), (0, "Pastele"), (1, "Pastele"), (49, "Rusaliile"), (50, "Rusaliile")] {
        let (yy, mm, dd) = civil_from_days(easter + off);
        if yy == y && mm == m && !out.iter().any(|(d, _)| *d == dd) {
            out.push((dd, name));
        }
    }
    out.sort();
    out
}

/// The local time now: the computer's clock plus the settings' time zone, as seconds since 1970 (no leap seconds).
fn now_local() -> Option<i64> {
    let t = cyber_user::time()?;
    let mut buf = [0u8; 1024];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf)) as i64;
    let days = days_from_civil(t.year as i64, t.month as u32, t.day as u32);
    Some(days * 86_400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64 + zone * 3600)
}

fn split(t: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = t.div_euclid(86_400);
    let s = t.rem_euclid(86_400) as u32;
    let (y, m, d) = civil_from_days(days);
    (y, m, d, s / 3600, s / 60 % 60, s % 60)
}

/// Summer time in Romania: from the last Sunday of March 01:00 UTC to the last Sunday of October 01:00 UTC.
fn romania_offset(unix: i64) -> (i64, &'static str) {
    let (y, ..) = split(unix);
    let last_sunday = |m: u32| {
        let d31 = days_from_civil(y, m, 31);
        d31 - ((weekday(d31) + 1) % 7) as i64 // back to the Sunday on or before the 31st
    };
    let (start, end) = (last_sunday(3) * 86_400 + 3600, last_sunday(10) * 86_400 + 3600);
    if unix >= start && unix < end { (3 * 3600, "EEST") } else { (2 * 3600, "EET") }
}

// ---- the calendar as text ----

fn calendar_text(y: i64, m: u32) -> String {
    let mut s = format!("{} {}\n", MONTHS[m as usize - 1], y);
    for h in DAY_HEADS {
        s.push_str(&format!("{:>3}", h));
    }
    s.push('\n');
    let first = weekday(days_from_civil(y, m, 1));
    let mut row = "   ".repeat(first);
    for d in 1..=month_len(y, m) {
        row.push_str(&format!("{:>3}", d));
        if (first + d as usize) % 7 == 0 {
            s.push_str(row.trim_end());
            s.push('\n');
            row.clear();
        }
    }
    if !row.is_empty() {
        s.push_str(row.trim_end());
        s.push('\n');
    }
    let hol = holidays(y, m);
    if !hol.is_empty() {
        let list: Vec<String> = hol.iter().map(|(d, n)| format!("{} ({})", d, n)).collect();
        s.push_str(&format!("sarbatori legale: {}\n", list.join(", ")));
    }
    s
}

// ---- alarms ----

#[derive(Clone)]
struct Alarm {
    hour: u32,
    minute: u32,
    on: bool,
    text: String,
}

fn alarms_path() -> String {
    let root = if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" };
    format!("{}/config/alarme.txt", root)
}

fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60 && s.len() <= 5).then_some((h, m))
}

fn load_alarms(path: &str) -> Vec<Alarm> {
    let fd = open(path);
    if fd < 0 {
        return Vec::new();
    }
    let mut data = alloc::vec![0u8; 16 * 1024];
    let mut at = 0;
    while at < data.len() {
        let n = read(fd, &mut data[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    close(fd);
    String::from_utf8_lossy(&data[..at])
        .lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, ' ');
            let (h, m) = parse_hhmm(parts.next()?)?;
            let on = parts.next()? == "da";
            Some(Alarm { hour: h, minute: m, on, text: parts.next().unwrap_or("").to_string() })
        })
        .collect()
}

fn save_alarms(path: &str, alarms: &[Alarm]) -> Result<(), String> {
    let dir = path.rsplit_once('/').map_or("/", |(d, _)| d);
    if cyber_user::stat(dir) == cyber_user::E_NOT_FOUND {
        create(dir, true);
    }
    let mut text = String::new();
    for a in alarms {
        text.push_str(&format!("{:02}:{:02} {} {}\n", a.hour, a.minute, if a.on { "da" } else { "nu" }, a.text));
    }
    let fresh = format!("{}.nou", path);
    let _ = cyber_user::remove(&fresh);
    let r = create(&fresh, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(&fresh);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let n = if text.is_empty() { 0 } else { write(fd as u64, text.as_bytes()) };
    close(fd);
    if n < 0 || n as usize != text.len() {
        return Err(format!("{}: scrierea nu a mers", path));
    }
    let _ = cyber_user::remove(path);
    let r = cyber_user::rename(&fresh, path);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

// ---- network time (read only) ----

/// Asks an SNTP server (RFC 4330) for the time: (seconds since 1970 UTC, stratum). Never sets the clock.
fn sntp(server: &str, port: u16) -> Result<(i64, u8), String> {
    let ip = match parse_ip(server) {
        Some(ip) => ip,
        None => resolve(server).map_err(|e| format!("{}: {}", server, error_text(e)))?,
    };
    let sock = UdpSocket::bind(0).map_err(|e| format!("port UDP: {}", error_text(e)))?;
    let mut ask = [0u8; 48];
    ask[0] = 0x23; // version 4, mode 3 (client)
    let mut answer = [0u8; 64];
    for _ in 0..3 {
        sock.send_to(&ask, ip, port).map_err(|e| format!("{}:{}: {}", server, port, error_text(e)))?;
        if let Ok((n, _, _)) = sock.recv_from(&mut answer, 2000) {
            if n >= 48 && answer[0] & 0x07 == 4 && answer[1] != 0 {
                let secs = u32::from_be_bytes([answer[40], answer[41], answer[42], answer[43]]) as i64;
                return Ok((secs - 2_208_988_800, answer[1]));
            }
        }
    }
    Err(format!("{}:{}: niciun raspuns bun", server, port))
}

/// The network time next to the computer's clock (both shown; nothing is changed).
fn network_line(server: &str, port: u16) -> Result<String, String> {
    let (unix, stratum) = sntp(server, port)?;
    let (off, zone) = romania_offset(unix);
    let (y, mo, d, h, mi, s) = split(unix + off);
    let mut line = format!("din retea ({}, strat {}): {:04}-{:02}-{:02} {:02}:{:02}:{:02} ora Romaniei ({})", server, stratum, y, mo, d, h, mi, s, zone);
    if let Some(local) = now_local() {
        let diff = local - (unix + off);
        line.push_str(&format!("; ceasul de aici {}{} s{}", if diff >= 0 { "+" } else { "-" }, diff.abs(), if diff.abs() <= 120 { " (bun)" } else { " (diferenta mare: fusul orar din Setari sau bateria ceasului)" }));
    }
    Ok(line)
}

/// C-195 point 5: `ceas placa` shows whether the computer's clock keeps UTC or the local time; `local` / `utc` saves it
/// (`ceas_placa`, every other setting kept).
fn board_clock(choice: Option<&str>) -> Result<String, String> {
    use cyber_user::settings;
    let mut old = [0u8; 2048];
    let text = settings::read(&mut old);
    let describe = |text: &str| {
        let z = settings::time_zone(text);
        if settings::rtc_local(text) {
            format!("ceasul placii = ora locala (ca in Windows): fusul {}{} nu se mai adauga; UTC = ceasul {}{} h", if z < 0 { "-" } else { "+" }, z.abs(), if z < 0 { "+" } else { "-" }, z.abs())
        } else {
            format!("ceasul placii = UTC: ora aratata = ceasul {}{} h (fusul orar)", if z < 0 { "-" } else { "+" }, z.abs())
        }
    };
    match choice {
        None => Ok(format!("ceas: {}", describe(text))),
        Some(v @ ("local" | "utc")) => {
            let base = if text.is_empty() { "# Setarile Cyber Universe\n" } else { text };
            let mut out = [0u8; 2200];
            let n = settings::with(base, "ceas_placa", v, &mut out).ok_or_else(|| String::from("setarile sunt prea lungi"))?;
            let new = core::str::from_utf8(&out[..n]).unwrap_or("");
            let path = settings::save(&out[..n]).map_err(|e| format!("nu am putut salva setarile ({})", e))?;
            Ok(format!("ceas: {}; salvat in {}", describe(new), path))
        }
        Some(_) => Err(String::from("folosire: ceas placa [local | utc]")),
    }
}

// ---- the window ----

#[derive(PartialEq, Eq)]
enum Mode {
    Normal,
    NewAlarm,
}

struct App {
    shown: (i64, u32),
    alarms: Vec<Alarm>,
    path: String,
    sel: usize,
    /// The alarm ringing now (index), and the minute it rang for (so it rings once).
    ringing: Option<usize>,
    rang: Vec<(usize, i64)>,
    mode: Mode,
    input: String,
    status: String,
}

impl App {
    fn today(&self) -> (i64, u32, u32) {
        now_local().map(|t| {
            let (y, m, d, ..) = split(t);
            (y, m, d)
        }).unwrap_or((2026, 1, 1))
    }

    fn save(&mut self) {
        if let Err(e) = save_alarms(&self.path, &self.alarms) {
            self.status = e;
        }
    }

    /// Rings the alarms of this minute (once each).
    fn tick(&mut self, now: i64) {
        let (_, _, _, h, m, _) = split(now);
        let minute = now.div_euclid(60);
        for (i, a) in self.alarms.iter().enumerate() {
            if a.on && a.hour == h && a.minute == m && !self.rang.contains(&(i, minute)) {
                self.rang.push((i, minute));
                self.ringing = Some(i);
                println!("ceas: alarma {:02}:{:02} {}", a.hour, a.minute, a.text);
            }
        }
        self.rang.retain(|(_, mm)| *mm >= minute - 1);
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        if self.ringing.is_some() {
            if matches!(k, '\u{1b}' | '\n' | ' ') {
                self.ringing = None;
                println!("ceas: alarma oprita");
            }
            return true;
        }
        if self.mode == Mode::NewAlarm {
            match k {
                '\u{1b}' => self.mode = Mode::Normal,
                '\n' => {
                    let line = self.input.trim().to_string();
                    let (time, text) = line.split_once(' ').unwrap_or((&line, ""));
                    match parse_hhmm(time) {
                        Some((h, m)) => {
                            self.alarms.push(Alarm { hour: h, minute: m, on: true, text: text.trim().to_string() });
                            self.alarms.sort_by_key(|a| (a.hour, a.minute));
                            self.save();
                            self.status = format!("alarma {:02}:{:02} pusa", h, m);
                            self.mode = Mode::Normal;
                        }
                        None => self.status = String::from("scrie ora asa: 07:30 text"),
                    }
                }
                '\u{8}' => {
                    self.input.pop();
                }
                c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) && self.input.len() < 60 => self.input.push(c),
                _ => {}
            }
            return true;
        }
        match k {
            '\u{1b}' | 'q' => return false,
            KEY_LEFT => {
                let (y, m) = self.shown;
                self.shown = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
            }
            KEY_RIGHT => {
                let (y, m) = self.shown;
                self.shown = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            }
            't' => {
                let (y, m, _) = self.today();
                self.shown = (y, m);
            }
            'a' => {
                self.mode = Mode::NewAlarm;
                self.input.clear();
            }
            KEY_UP if self.sel > 0 => self.sel -= 1,
            KEY_DOWN if self.sel + 1 < self.alarms.len() => self.sel += 1,
            ' ' if self.sel < self.alarms.len() => {
                self.alarms[self.sel].on = !self.alarms[self.sel].on;
                self.save();
            }
            KEY_DELETE if self.sel < self.alarms.len() => {
                self.alarms.remove(self.sel);
                self.sel = self.sel.min(self.alarms.len().saturating_sub(1));
                self.rang.clear();
                self.save();
            }
            'n' => {
                self.status = match network_line("pool.ntp.org", 123) {
                    Ok(l) => {
                        println!("ceas: {}", l);
                        l
                    }
                    Err(e) => format!("ora din retea: {}", e),
                }
            }
            _ => {}
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if self.ringing.is_some() {
            return self.key('\u{1b}');
        }
        if (CAL_Y - 56..CAL_Y - 28).contains(&y) {
            if (CAL_X..CAL_X + 30).contains(&x) {
                return self.key(KEY_LEFT);
            }
            if (CAL_X + 7 * CELL_W - 30..CAL_X + 7 * CELL_W).contains(&x) {
                return self.key(KEY_RIGHT);
            }
        }
        if x < CAL_X - 20 && y >= 200 {
            let i = (y - 200) / 22;
            if i < self.alarms.len() {
                self.sel = i;
            }
        }
        true
    }

    fn draw(&self, c: &mut Canvas, win: &Window, now: Option<i64>) {
        c.fill(0, 0, W, H, BG);
        c.fill(CAL_X - 16, 0, W - CAL_X + 16, H, PANEL);
        match now {
            Some(t) => {
                let (y, m, d, h, mi, s) = split(t);
                c.text(20, 30, &format!("{:02}:{:02}", h, mi), TEXT, 8);
                c.text(20 + 5 * 48 + 6, 58, &format!("{:02}", s), DIM, 3);
                let wd = DAYS[weekday(t.div_euclid(86_400))];
                c.text(22, 104, &format!("{}, {} {} {}", wd, d, MONTHS[m as usize - 1], y), TEXT, 2);
                if let Some((_, name)) = holidays(y, m).into_iter().find(|(dd, _)| *dd == d) {
                    c.text(22, 128, &format!("sarbatoare: {}", name), HOLIDAY, 1);
                }
            }
            None => {
                c.text(20, 40, "fara ceas", TEXT, 4);
            }
        }
        c.text(20, 170, "Alarme (a = noua, spatiu = pornita/oprita, Delete = sterge)", DIM, 1);
        for (i, a) in self.alarms.iter().enumerate().take(9) {
            let y = 200 + i * 22;
            if i == self.sel {
                c.fill(14, y - 3, CAL_X - 44, 20, SEL);
            }
            c.text(20, y, &format!("{:02}:{:02}", a.hour, a.minute), if a.on { ON } else { DIM }, 2);
            let text: String = a.text.chars().take(28).collect();
            c.text(90, y + 4, &format!("{} {}", if a.on { "pornita" } else { "oprita " }, text), if a.on { TEXT } else { DIM }, 1);
        }
        if self.alarms.is_empty() {
            c.text(20, 200, "nicio alarma", DIM, 1);
        }
        if self.mode == Mode::NewAlarm {
            c.fill(14, 398, CAL_X - 44, 22, SEL);
            c.text(20, 404, &format!("alarma noua (07:30 text): {}_", self.input), TEXT, 1);
        }
        // The calendar.
        let (y, m) = self.shown;
        let title = format!("{} {}", MONTHS[m as usize - 1], y);
        c.text(CAL_X, CAL_Y - 50, "<", TEXT, 2);
        c.text(CAL_X + 7 * CELL_W - 14, CAL_Y - 50, ">", TEXT, 2);
        c.text(CAL_X + (7 * CELL_W - title.len() * 12) / 2, CAL_Y - 50, &title, TEXT, 2);
        for (i, h) in DAY_HEADS.iter().enumerate() {
            c.text(CAL_X + i * CELL_W + (CELL_W - h.len() * 6) / 2, CAL_Y - 18, h, if i >= 5 { HOLIDAY } else { DIM }, 1);
        }
        let first = weekday(days_from_civil(y, m, 1));
        let hol = holidays(y, m);
        let today = self.today();
        for d in 1..=month_len(y, m) {
            let k = first + d as usize - 1;
            let (cx, cy) = (CAL_X + (k % 7) * CELL_W, CAL_Y + (k / 7) * CELL_H);
            if (y, m, d) == today {
                c.fill(cx + 2, cy - 6, CELL_W - 4, CELL_H - 6, TODAY);
            }
            let colour = if hol.iter().any(|(hd, _)| *hd == d) || k % 7 >= 5 { HOLIDAY } else { TEXT };
            let s = format!("{}", d);
            c.text(cx + (CELL_W - s.len() * 12) / 2, cy, &s, if (y, m, d) == today { WHITE } else { colour }, 2);
        }
        let mut ly = CAL_Y + 6 * CELL_H + 4;
        for (d, name) in hol.iter().take(5) {
            c.text(CAL_X, ly, &format!("{:>2} {}", d, name), HOLIDAY, 1);
            ly += 12;
        }
        c.text(CAL_X, H - 16, "stanga/dreapta = luna, t = azi, n = ora din retea", DIM, 1);
        let status: String = self.status.chars().take(110).collect();
        c.text(20, H - 16, &status.chars().take(56).collect::<String>(), DIM, 1);
        if status.chars().count() > 56 {
            c.text(20, H - 28, &status.chars().skip(56).collect::<String>(), DIM, 1);
        }
        if let Some(i) = self.ringing {
            let a = &self.alarms[i.min(self.alarms.len().saturating_sub(1))];
            c.fill(40, 140, W - 80, 140, RING);
            c.text(70, 168, &format!("ALARMA {:02}:{:02}", a.hour, a.minute), WHITE, 5);
            let text: String = a.text.chars().take(40).collect();
            c.text(72, 230, &text, WHITE, 2);
            c.text(72, 258, "Esc, Enter, spatiu sau clic o opreste", WHITE, 1);
        }
        win.present_all(c);
    }
}

// ---- the terminal ----

fn cli(args: &[&str]) -> i64 {
    let path = alarms_path();
    let result: Result<String, String> = match args[0] {
        "acum" => match now_local() {
            Some(t) => {
                let (y, m, d, h, mi, s) = split(t);
                Ok(format!("ceas: {}, {} {} {}, {:02}:{:02}:{:02}", DAYS[weekday(t.div_euclid(86_400))], d, MONTHS[m as usize - 1], y, h, mi, s))
            }
            None => Err(String::from("calculatorul nu are ceas")),
        },
        "calendar" => {
            let (y, m) = match args.get(1) {
                Some(a) => match a.split_once('-').and_then(|(y, m)| Some((y.parse::<i64>().ok()?, m.parse::<u32>().ok()?))) {
                    Some((y, m)) if (1..=12).contains(&m) && (1900..=2099).contains(&y) => (y, m),
                    _ => return fail("scrie luna asa: 2026-12"),
                },
                None => match now_local() {
                    Some(t) => {
                        let (y, m, ..) = split(t);
                        (y, m)
                    }
                    None => return fail("calculatorul nu are ceas"),
                },
            };
            Ok(calendar_text(y, m).trim_end().to_string())
        }
        "paste" => match args.get(1).and_then(|y| y.parse::<i64>().ok()).filter(|y| (1900..=2099).contains(y)) {
            Some(y) => {
                let (_, m, d) = orthodox_easter(y);
                Ok(format!("ceas: Pastele ortodox {}: {} {}", y, d, MONTHS[m as usize - 1]))
            }
            None => Err(String::from("scrie un an intre 1900 si 2099")),
        },
        "alarme" => {
            let list = load_alarms(&path);
            let mut s = format!("ceas: {} alarme", list.len());
            for (i, a) in list.iter().enumerate() {
                s.push_str(&format!("\n{}. {:02}:{:02} {} {}", i + 1, a.hour, a.minute, if a.on { "pornita" } else { "oprita" }, a.text));
            }
            Ok(s)
        }
        "alarma" => match args.get(1).and_then(|t| parse_hhmm(t)) {
            Some((h, m)) => {
                let mut list = load_alarms(&path);
                let text = args.get(2..).map(|a| a.join(" ")).unwrap_or_default();
                list.push(Alarm { hour: h, minute: m, on: true, text });
                list.sort_by_key(|a| (a.hour, a.minute));
                save_alarms(&path, &list).map(|_| format!("ceas: alarma {:02}:{:02} pusa ({} alarme)", h, m, list.len()))
            }
            None => Err(String::from("scrie ora asa: ceas alarma 07:30 trezirea")),
        },
        "sterge" => {
            let mut list = load_alarms(&path);
            match args.get(1).and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=list.len()).contains(n)) {
                Some(n) => {
                    let a = list.remove(n - 1);
                    save_alarms(&path, &list).map(|_| format!("ceas: alarma {:02}:{:02} stearsa", a.hour, a.minute))
                }
                None => Err(format!("care alarma? (1..{})", list.len())),
            }
        }
        "retea" => {
            let server = args.get(1).copied().unwrap_or("pool.ntp.org");
            let port = args.get(2).and_then(|p| p.parse::<u16>().ok()).unwrap_or(123);
            network_line(server, port).map(|l| format!("ceas: {}", l))
        }
        "placa" => board_clock(args.get(1).copied()),
        _ => Err(String::from("folosire: ceas [acum | calendar [AAAA-LL] | paste AAAA | alarme | alarma HH:MM <text> | sterge N | retea [server [port]] | placa [local | utc]]")),
    };
    match result {
        Ok(s) => {
            println!("{}", s);
            0
        }
        Err(e) => fail(&e),
    }
}

fn fail(e: &str) -> i64 {
    println!("ceas: {}", e);
    1
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if !args.is_empty() {
        return cli(&args);
    }
    let win = match Window::open("Ceas si calendar", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("ceas: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let path = alarms_path();
    let alarms = load_alarms(&path);
    let mut app = App { shown: (2026, 1), alarms, path, sel: 0, ringing: None, rang: Vec::new(), mode: Mode::Normal, input: String::new(), status: String::new() };
    let (y, m, _) = app.today();
    app.shown = (y, m);
    let mut last = None;
    loop {
        let now = now_local();
        if let Some(t) = now {
            app.tick(t);
        }
        if now != last {
            app.draw(&mut c, &win, now);
            last = now;
        }
        match win.wait_event_for(250) {
            Err(()) => break,
            Ok(None) => continue,
            Ok(Some(Event::Key(k))) => {
                if !app.key(k) {
                    break;
                }
            }
            Ok(Some(Event::Click { x, y, buttons })) if buttons & 1 != 0 => {
                if !app.click(x, y) {
                    break;
                }
            }
            Ok(Some(_)) => {}
        }
        app.draw(&mut c, &win, now);
    }
    0
}
