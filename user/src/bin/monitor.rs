//! System monitor: memory, processor use and the running programs, updated every second, with two graphs of the
//! last 60 seconds (processor and memory, P6-TUF-09). Click a program and press `o` (or the "Opreste" button) to stop
//! it; `q` or Escape closes the monitor. P6-TUF-46 (coada #44): `i` (or the "24 h" button) switches the graphs to the
//! last 24 hours of temperature and memory, which the kernel records once a minute in `/etc/istoric-sistem.txt`
//! (`hw/istoric.rs`; the disk keeps a copy, so a restart keeps the day).
#![no_std]
#![no_main]

use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::text::Line;
use cyber_user::{mem_info, println};

cyber_user::entry!(main);

const W: usize = 660;
const H: usize = 330;
/// The graphs: one sample a second, the last `SAMPLES`.
const SAMPLES: usize = 60;
const GRAPH_X: usize = 330;
const GRAPH_W: usize = SAMPLES * 5;
const GRAPH_H: usize = 90;
const CPU_Y: usize = 60;
const MEM_Y: usize = 180;
const STOP: (usize, usize, usize, usize) = (GRAPH_X, 284, 96, 22);
const ROW_Y: usize = 60;
const ROW_H: usize = 20;
const ROWS: usize = 11;
const MAX: usize = 64;
/// The 24 h view: one pixel column per 4.8 minutes.
const DAY_COLS: usize = GRAPH_W;
const DAY_MIN: u64 = 24 * 60;
const NONE: u8 = 255;
const HISTORY: &str = "/etc/istoric-sistem.txt";
const DAY_BTN: (usize, usize, usize, usize) = (W - 110, 8, 100, 22);
const TEMP_COLOR: u32 = 0x00_D0_60_20;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const SELECTED: u32 = 0x00_C8_DC_F0;
const GRID: u32 = 0x00_D8_DE_E4;
const CPU_COLOR: u32 = 0x00_20_70_C0;
const MEM_COLOR: u32 = 0x00_20_A0_70;
const BUTTON: u32 = 0x00_C0_30_30;
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];
static mut FILE: [u8; 96 * 1024] = [0; 96 * 1024];

/// The kernel's history of the last 24 h, as pixel columns (the newest sample on the right edge).
struct Day {
    temp: [u8; DAY_COLS],
    mem: [u8; DAY_COLS],
    samples: usize,
    last_temp: Option<u64>,
    max_mem: u8,
}

impl Day {
    /// Reads `HISTORY`: each line `minute temp|- used_MiB total_MiB cpu`; a column keeps the highest value it covers.
    fn load() -> Day {
        let mut d = Day { temp: [NONE; DAY_COLS], mem: [NONE; DAY_COLS], samples: 0, last_temp: None, max_mem: 0 };
        let fd = cyber_user::open(HISTORY);
        if fd < 0 {
            return d;
        }
        // SAFETY: one thread; the only reference to FILE.
        let buf = unsafe { &mut *core::ptr::addr_of_mut!(FILE) };
        let mut n = 0;
        while n < buf.len() {
            let r = cyber_user::read(fd, &mut buf[n..]);
            if r <= 0 {
                break;
            }
            n += r as usize;
        }
        cyber_user::close(fd);
        let text = &buf[..n];
        let fields = |l: &[u8]| -> Option<(u64, Option<u64>, u64, u64)> {
            let mut f = l.split(|&b| b == b' ').filter(|x| !x.is_empty());
            let m = f.next()?;
            let m = m.strip_prefix(b"b").unwrap_or(m);
            let t = f.next()?;
            let (used, total) = (f.next()?, f.next()?);
            let t = if t == b"-" { None } else { Some(parse_u64(t)) };
            Some((parse_u64(m), t, parse_u64(used), parse_u64(total).max(1)))
        };
        let lines = || text.split(|&b| b == b'\n').filter(|l| !l.is_empty() && l[0] != b'#');
        let Some(now) = lines().filter_map(fields).map(|f| f.0).max() else { return d };
        for (minute, t, used, total) in lines().filter_map(fields) {
            let ago = now.saturating_sub(minute);
            if ago >= DAY_MIN {
                continue;
            }
            let col = DAY_COLS - 1 - (ago as usize * DAY_COLS / DAY_MIN as usize);
            if let Some(t) = t {
                let t = t.min(100) as u8;
                if d.temp[col] == NONE || d.temp[col] < t {
                    d.temp[col] = t;
                }
            }
            let m = (used * 100 / total).min(100) as u8;
            if d.mem[col] == NONE || d.mem[col] < m {
                d.mem[col] = m;
            }
            d.max_mem = d.max_mem.max(m);
            if minute == now {
                d.last_temp = t;
            }
            d.samples += 1;
        }
        d
    }
}

#[derive(Clone, Copy)]
struct Program {
    id: u64,
    ticks: u64,
    name: [u8; 24],
    name_len: usize,
    /// Processor use since the previous update, in percent.
    percent: u64,
}

impl Program {
    fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len]).unwrap_or("?")
    }
}

struct Monitor {
    list: [Program; MAX],
    count: usize,
    selected: Option<u64>,
    last_uptime: u64,
    last_idle: u64,
    cpu: u64,
    reported: usize,
    /// The last samples, oldest first: processor %, memory used %.
    cpu_hist: [u8; SAMPLES],
    mem_hist: [u8; SAMPLES],
    samples: usize,
    /// The 24 h view instead of the last 60 s.
    day: bool,
}

fn parse_u64(s: &[u8]) -> u64 {
    s.iter().take_while(|c| c.is_ascii_digit()).fold(0, |v, &c| v * 10 + (c - b'0') as u64)
}

impl Monitor {
    fn refresh(&mut self) {
        let Some(m) = mem_info() else { return };
        let elapsed = m.uptime_ms.saturating_sub(self.last_uptime).max(1) * m.ticks_per_second / 1000;
        if self.last_uptime != 0 {
            self.cpu = 100u64.saturating_sub(m.idle_ticks.saturating_sub(self.last_idle) * 100 / elapsed.max(1));
        }
        let mut buf = [0u8; 2048];
        let n = cyber_user::programs(&mut buf).max(0) as usize;
        let old = self.list;
        let old_count = self.count;
        self.count = 0;
        for line in buf[..n].split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
            if self.count == MAX {
                break;
            }
            let mut parts = line.splitn(3, |&b| b == b' ');
            let (Some(id), Some(ticks), Some(name)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let mut p = Program { id: parse_u64(id), ticks: parse_u64(ticks), name: [0; 24], name_len: name.len().min(24), percent: 0 };
            p.name[..p.name_len].copy_from_slice(&name[..p.name_len]);
            if let Some(before) = old[..old_count].iter().find(|o| o.id == p.id) {
                p.percent = (p.ticks.saturating_sub(before.ticks) * 100 / elapsed.max(1)).min(100);
            }
            self.list[self.count] = p;
            self.count += 1;
        }
        if self.last_uptime != 0 {
            self.cpu_hist.copy_within(1.., 0);
            self.mem_hist.copy_within(1.., 0);
            self.cpu_hist[SAMPLES - 1] = self.cpu.min(100) as u8;
            self.mem_hist[SAMPLES - 1] = (m.used * 100 / m.total.max(1)).min(100) as u8;
            self.samples += 1;
            if self.samples == 3 {
                let mut line = Line::new();
                line.push("monitor: 3 masuratori in grafice (procesor ").num(self.cpu).push("%, memorie ");
                line.num(m.used >> 20).push(" MiB)");
                println!("{}", line.as_str());
            }
        }
        self.last_uptime = m.uptime_ms;
        self.last_idle = m.idle_ticks;
        if self.count != self.reported {
            self.reported = self.count;
            print_names(&self.list[..self.count]);
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        if let Some(m) = mem_info() {
            let mut line = Line::new();
            line.push("Memorie ").num(m.used >> 20).push(" / ").num(m.total >> 20).push(" MiB");
            line.push("  Procesor ").num(self.cpu).push("%");
            c.text(10, 10, line.as_str(), TEXT, 2);
            let mut up = Line::new();
            up.push("pornit de ").num(m.uptime_ms / 60_000).push(" min ").num(m.uptime_ms / 1000 % 60).push(" s");
            c.text(10, 34, up.as_str(), DIM, 1);
        }
        c.text(10, 46, "ID     CPU   PROGRAM", DIM, 1);
        for (i, p) in self.list[..self.count].iter().take(ROWS).enumerate() {
            let y = ROW_Y + i * ROW_H;
            if self.selected == Some(p.id) {
                c.fill(0, y, GRAPH_X - 10, ROW_H, SELECTED);
            }
            let mut line = Line::new();
            line.num(p.id);
            line.pad(7).num(p.percent).push("%");
            line.pad(13).push(p.name());
            c.text(10, y + 4, line.as_str(), TEXT, 1);
        }
        if self.day {
            self.draw_day(c);
        } else {
            let mut cpu_title = Line::new();
            cpu_title.push("Procesor, ultimele 60 s (acum ").num(self.cpu).push("%)");
            graph(c, CPU_Y, cpu_title.as_str(), &self.cpu_hist, self.samples, CPU_COLOR);
            if let Some(m) = mem_info() {
                let mut mem_title = Line::new();
                mem_title.push("Memorie, ultimele 60 s (").num(m.used >> 20).push(" din ").num(m.total >> 20).push(" MiB)");
                graph(c, MEM_Y, mem_title.as_str(), &self.mem_hist, self.samples, MEM_COLOR);
            }
        }
        let (bx, by, bw, bh) = DAY_BTN;
        c.fill(bx, by, bw, bh, if self.day { CPU_COLOR } else { GRID });
        c.text(bx + 8, by + 4, if self.day { "60 s" } else { "24 h" }, if self.day { WHITE } else { TEXT }, 2);
        if self.selected.is_some() {
            let (x, y, w, h) = STOP;
            c.fill(x, y, w, h, BUTTON);
            c.text(x + 6, y + 4, "Opreste", WHITE, 2);
        }
        c.text(10, H - 14, "clic pe un program + o = opreste    i = ultimele 24 h / 60 s    q = iesire", DIM, 1);
        win.present_all(c);
    }
}

impl Monitor {
    fn draw_day(&self, c: &mut Canvas) {
        let d = Day::load();
        let mut t = Line::new();
        t.push("Temperatura, ultimele 24 h");
        if let Some(v) = d.last_temp {
            t.push(" (acum ").num(v).push(" C)");
        }
        day_graph(c, CPU_Y, t.as_str(), &d.temp, TEMP_COLOR);
        if d.temp.iter().all(|&v| v == NONE) {
            let why = if d.samples == 0 { "istoricul porneste: o masuratoare pe minut" } else { "fara senzor de temperatura (masina virtuala?)" };
            c.text(GRAPH_X + 10, CPU_Y + GRAPH_H / 2 - 4, why, DIM, 1);
        }
        let mut m = Line::new();
        m.push("Memorie, ultimele 24 h (cel mult ").num(d.max_mem as u64).push("%)");
        day_graph(c, MEM_Y, m.as_str(), &d.mem, MEM_COLOR);
        if d.samples == 0 {
            c.text(GRAPH_X + 10, MEM_Y + GRAPH_H / 2 - 4, "inca nimic in /etc/istoric-sistem.txt", DIM, 1);
        }
    }
}

/// The 24 h graph: one pixel column per 4.8 minutes, the scale 0..100 (degrees or percent), -24 h .. acum below.
fn day_graph(c: &mut Canvas, y: usize, title: &str, cols: &[u8; DAY_COLS], color: u32) {
    c.text(GRAPH_X, y - 12, title, DIM, 1);
    c.fill(GRAPH_X - 1, y - 1, GRAPH_W + 2, GRAPH_H + 2, DIM);
    c.fill(GRAPH_X, y, GRAPH_W, GRAPH_H, WHITE);
    for q in 1..4 {
        c.fill(GRAPH_X, y + GRAPH_H * q / 4, GRAPH_W, 1, GRID);
    }
    for q in 1..4 {
        c.fill(GRAPH_X + GRAPH_W * q / 4, y, 1, GRAPH_H, GRID);
    }
    for (i, &v) in cols.iter().enumerate() {
        if v != NONE {
            let h = (v as usize * GRAPH_H / 100).max(1);
            c.fill(GRAPH_X + i, y + GRAPH_H - h, 1, h, color);
        }
    }
    c.text(GRAPH_X, y + GRAPH_H + 3, "-24 h", DIM, 1);
    c.text(GRAPH_X + GRAPH_W / 2 - 15, y + GRAPH_H + 3, "-12 h", DIM, 1);
    c.text(GRAPH_X + GRAPH_W - 24, y + GRAPH_H + 3, "acum", DIM, 1);
}

/// A graph box at `y`: the title above, one 5-pixel column per sample (oldest on the left), lines at 25 / 50 / 75 %.
fn graph(c: &mut Canvas, y: usize, title: &str, hist: &[u8; SAMPLES], samples: usize, color: u32) {
    c.text(GRAPH_X, y - 12, title, DIM, 1);
    c.fill(GRAPH_X - 1, y - 1, GRAPH_W + 2, GRAPH_H + 2, DIM);
    c.fill(GRAPH_X, y, GRAPH_W, GRAPH_H, WHITE);
    for q in 1..4 {
        c.fill(GRAPH_X, y + GRAPH_H * q / 4, GRAPH_W, 1, GRID);
    }
    for (i, &v) in hist.iter().enumerate().skip(SAMPLES.saturating_sub(samples)) {
        let h = (v as usize * GRAPH_H / 100).max(1);
        c.fill(GRAPH_X + i * 5, y + GRAPH_H - h, 4, h, color);
    }
}

fn print_names(list: &[Program]) {
    let mut line = Line::new();
    line.push("monitor: ").num(list.len() as u64).push(" programe (");
    for (i, p) in list.iter().enumerate() {
        if i > 0 {
            line.push(", ");
        }
        line.push(p.name());
    }
    line.push(")");
    println!("{}", line.as_str());
}

fn main() -> i64 {
    let win = match Window::open("Monitor sistem", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("monitor: nu pot deschide fereastra ({})", cyber_user::error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let empty = Program { id: 0, ticks: 0, name: [0; 24], name_len: 0, percent: 0 };
    let mut m = Monitor {
        list: [empty; MAX],
        count: 0,
        selected: None,
        last_uptime: 0,
        last_idle: 0,
        cpu: 0,
        reported: 0,
        cpu_hist: [0; SAMPLES],
        mem_hist: [0; SAMPLES],
        samples: 0,
        day: false,
    };
    m.refresh();
    m.draw(&mut c, &win);
    loop {
        match win.wait_event_for(1000) {
            Err(()) => break,
            Ok(Some(Event::Key('q' | '\u{1b}'))) => break,
            Ok(Some(Event::Key('o'))) => m.stop_selected(&mut c, &win),
            Ok(Some(Event::Key('i'))) => {
                m.day = !m.day;
                println!("monitor: graficele pe {}", if m.day { "ultimele 24 h" } else { "ultimele 60 s" });
                m.draw(&mut c, &win);
            }
            Ok(Some(Event::Click { x, y, .. })) if in_rect(x, y, DAY_BTN) => {
                m.day = !m.day;
                m.draw(&mut c, &win);
            }
            Ok(Some(Event::Click { x, y, .. })) if m.selected.is_some() && in_rect(x, y, STOP) => m.stop_selected(&mut c, &win),
            Ok(Some(Event::Click { x, y, .. })) if x < GRAPH_X - 10 => {
                if y >= ROW_Y && (y - ROW_Y) / ROW_H < m.count.min(ROWS) {
                    m.selected = Some(m.list[(y - ROW_Y) / ROW_H].id);
                }
                m.draw(&mut c, &win);
            }
            Ok(_) => {
                m.refresh();
                m.draw(&mut c, &win);
            }
        }
    }
    0
}

fn in_rect(x: usize, y: usize, (rx, ry, rw, rh): (usize, usize, usize, usize)) -> bool {
    (rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y)
}

impl Monitor {
    fn stop_selected(&mut self, c: &mut Canvas, win: &Window) {
        if let Some(p) = self.list[..self.count].iter().find(|p| Some(p.id) == self.selected) {
            println!("monitor: opresc {} ({})", p.name(), p.id);
            if cyber_user::kill(p.id) < 0 {
                println!("monitor: programul nu mai exista");
            }
            self.selected = None;
        }
        self.refresh();
        self.draw(c, win);
    }
}
