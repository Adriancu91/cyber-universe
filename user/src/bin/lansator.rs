//! The launcher with search (P6-TUF-12, coada #9 of the TUF lab = idei #11): type a few letters, the programs in /bin
//! that match come first (by name, by their Romanian title or by what they are for: "proces" finds the monitor,
//! "setari" the settings, "stick" the file manager). Enter starts the chosen one; Up/Down choose; a click starts the
//! one under it; Esc closes. `lansator <text>` starts with that text typed (the desktop passes the first letter).
//! Inspiration (ideas only): the search-to-launch boxes of desktop systems (type, see, press Enter).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{error_text, println, spawn};

cyber_user::entry!(main);
cyber_user::heap!(128 * 1024);

const W: usize = 560;
const H: usize = 420;
/// P6-TUF-48: the colours come from the theme (`cyber_user::tema`), the sizes from the text size; the launcher's dark
/// background stays a little lighter than the bar, as before.
const DARK_BG: u32 = 0x00_14_1C_26;

/// Sizes for normal or big text: (letter scale, search box height, row height).
fn sizes(big: bool) -> (usize, usize, usize) {
    if big { (3, 48, 36) } else { (2, 40, 28) }
}

/// What the known programs are called and what they are for (lower case, no diacritics: typed text has none).
const CATALOG: [(&str, &str, &str); 53] = [
    ("cauta", "Cauta in fisiere", "gaseste fisier document cuvant continut nume unde e"),
    ("files", "Fisiere", "dosare explorer copiere mutare stick disc usb cos gunoi documente"),
    ("imagini", "Imagini", "poze fotografii png jpg jpeg bmp vizualizator"),
    ("arhive", "Arhive", "zip tar gz tgz comprima dezarhiveaza despacheteaza impacheteaza"),
    ("captura", "Captura de ecran", "screenshot poza ecranului imprima print fereastra png"),
    ("notite", "Notite", "note notita liste bifat sarcini de facut cumparaturi memento"),
    ("ceas", "Ceas si calendar", "ora data calendar alarma trezire sarbatori luna ziua ceasul"),
    ("tabele", "Tabele (CSV)", "tabel tabele csv excel foaie de calcul coloane randuri sortare filtru date"),
    ("documente", "Documente", "document scrisoare raport word titlu lista aldin redactare text formatat office"),
    ("prezentare", "Prezentare de imagini", "prezentare slideshow poze fotografii ecran intreg diapozitive album"),
    ("foto", "Editor de imagini", "foto editor imagini poze decupare rotire marime luminozitate gri png"),
    ("agenda", "Agenda si contacte", "agenda calendar evenimente intalniri contacte telefon email adrese criptat seif"),
    ("inregistrare", "Inregistrare audio", "inregistrare audio microfon sunet voce wav reportofon"),
    ("diferente", "Compara fisiere si dosare", "diferente compara diff fisiere dosare text schimbari versiuni"),
    ("planificate", "Sarcini planificate", "planificate program ora fixa zilnic saptamanal amintire alarma copii automat cron"),
    ("pdf", "Cititor PDF", "pdf document carte citire pagini text acrobat"),
    ("player", "Player de sunet", "muzica sunet audio cantec wav flac ogg vorbis asculta player difuzor"),
    ("video", "Player de filme", "film video avi mjpeg clip vizioneaza camera"),
    ("calculator", "Calculator", "calcul socoteli matematica stiintific conversii unitati"),
    ("harta", "Harta discului", "spatiu disc stick plin ocupat mare dosare marime"),
    ("confidentialitate", "Confidentialitate", "intimitate secrete drepturi permisiuni urme istoric temporare cine are acces"),
    ("prima-pornire", "Prima pornire", "bun venit configurare inceput nume limba tastatura fus orar asistent"),
    ("ajutor", "Ajutor", "help manual ghid intrebari cum fac pagini explicatii instructiuni"),
    ("putere", "Profil de putere", "energie baterie economie performanta caldura ventilator zgomot"),
    ("discuri", "Discuri", "disc ssd nvme sata hdd partitii sanatate smart temperatura stick"),
    ("editor", "Editor de text", "scrie notite text fisier document"),
    ("terminal", "Terminal", "shell comenzi consola linie de comanda"),
    ("monitor", "Monitor de sistem", "procese programe cpu procesor memorie grafice task manager opreste"),
    ("settings", "Setari", "fus orar ceas ora tema preferinte configurare optiuni"),
    ("copii", "Copii de rezerva", "backup copie rezerva salvare restaurare pune la loc"),
    ("jurnale", "Jurnale", "log erori rapoarte caderi evenimente"),
    ("blocare", "Blocheaza ecranul", "blocare blocheaza ecran lock parola pauza plec siguranta seif"),
    ("dispozitive", "Dispozitive", "hardware drivere pci usb placa controler device manager gestionar periferice"),
    ("despre", "Despre sistem", "hardware versiune procesor memorie calculator informatii revenire"),
    ("network", "Retea", "internet ip wifi dhcp conexiune"),
    ("navigator", "Navigator web", "internet pagini browser site web https legaturi semne favorite descarcari formular cautare"),
    ("fetch", "Descarca", "http descarcare internet fisier"),
    ("agent", "Agentul", "ia asistent automat comenzi ajutor"),
    ("claude-app", "Claude (fereastra)", "ia asistent chat intrebari"),
    ("claude", "Claude (text)", "ia asistent chat intrebari"),
    ("kronos-chat", "Kronos (conversatie)", "ia model limbaj chat conversatie intrebari asistent fereastra"),
    ("kronos", "Kronos", "ia model limbaj chat"),
    ("kronos-calcul", "Kronos (calcul)", "ia model placa video gpu"),
    ("modules", "Module", "pachete instalare extensii"),
    ("actualizeaza", "Actualizare OS", "update versiune noua stick"),
    ("demo", "Demo grafic", "animatie grafica"),
    ("memorie", "Proba de memorie", "test ram"),
    ("vectori", "Proba de vectori", "test calcul simd"),
    ("fire", "Proba de fire", "test threads procesoare"),
    ("cat", "Afiseaza un fisier", "text citeste"),
    ("udp", "Proba UDP", "retea test"),
    ("hello", "Salut (proba)", "test"),
    ("magazin", "Magazin de aplicatii", "aplicatii programe instaleaza descarca module pachete magazin noi"),
];

/// Programs that are not for the launcher.
// `web` stays a terminal command; the launcher opens the windowed navigator (P6-TUF-51).
const HIDDEN: [&str; 5] = ["desktop", "lansator", "gh-ia", "gh-trimite", "web"];

static mut PIXELS: [u32; W * H] = [0; W * H];

struct App {
    name: String,
    title: String,
    words: String,
}

struct Launcher {
    apps: Vec<App>,
    query: String,
    hits: Vec<usize>,
    pick: usize,
    status: String,
    /// P6-TUF-48: the colours and the sizes (letter scale, search box height, row height).
    pal: cyber_user::tema::Palette,
    bg: u32,
    size: (usize, usize, usize),
}

/// How well `word` (lower case) matches the program; 0 = not at all.
fn word_score(app: &App, word: &str) -> u32 {
    let name = app.name.as_str();
    let title = app.title.chars().map(cyber_user::text::fold_char).collect::<String>();
    if name == word {
        100
    } else if name.starts_with(word) {
        80
    } else if title.split(' ').any(|t| t.starts_with(word)) {
        70
    } else if title.contains(word) {
        50
    } else if app.words.split(' ').any(|t| t.starts_with(word)) {
        40
    } else if name.contains(word) || app.words.contains(word) {
        20
    } else {
        0
    }
}

impl Launcher {
    fn read() -> Launcher {
        let mut buf = alloc::vec![0u8; 4096];
        let n = cyber_user::list("/bin", &mut buf);
        let mut apps = Vec::new();
        if n > 0 {
            for name in String::from_utf8_lossy(&buf[..n as usize]).lines() {
                if name.is_empty() || name.ends_with('/') || HIDDEN.contains(&name) {
                    continue;
                }
                let known = CATALOG.iter().find(|(n, _, _)| *n == name);
                let (title, words) = known.map_or((name, ""), |&(_, t, w)| (t, w));
                apps.push(App { name: name.to_string(), title: title.to_string(), words: words.to_string() });
            }
        }
        // Known programs in the catalog's order (the useful ones first), the rest after them by name.
        let rank = |a: &App| CATALOG.iter().position(|(n, _, _)| *n == a.name).unwrap_or(CATALOG.len());
        apps.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.name.cmp(&b.name)));
        let (light, big) = cyber_user::tema::current();
        let pal = cyber_user::tema::palette(light);
        let bg = if light { pal.bar } else { DARK_BG };
        let mut l = Launcher { apps, query: String::new(), hits: Vec::new(), pick: 0, status: String::new(), pal, bg, size: sizes(big) };
        l.search();
        l
    }

    /// Recomputes the hits: every typed word must match; the best total first.
    fn search(&mut self) {
        let query = self.query.chars().map(cyber_user::text::fold_char).collect::<String>();
        let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
        let mut scored: Vec<(u32, usize)> = Vec::new();
        for (i, app) in self.apps.iter().enumerate() {
            let mut total = 0;
            let mut all = true;
            for w in &words {
                let s = word_score(app, w);
                all &= s > 0;
                total += s;
            }
            if all {
                scored.push((total, i));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.hits = scored.into_iter().map(|(_, i)| i).collect();
        self.pick = 0;
        match self.hits.first() {
            Some(&i) if !words.is_empty() => {
                println!("lansator: \"{}\": {} rezultate, primul {}", self.query, self.hits.len(), self.apps[i].name);
                self.status = "Enter = porneste, sus/jos = alege, Tab = cauta in fisiere, Esc = iesire".to_string();
            }
            Some(_) => self.status = format!("{} programe; scrie ca sa cauti", self.hits.len()),
            None => {
                println!("lansator: \"{}\": nimic", self.query);
                self.status = format!("niciun program pentru \"{}\"; Tab = cauta in fisiere", self.query);
            }
        }
    }

    /// Starts the hit at `row`; true when it started (the launcher then closes).
    fn launch(&mut self, row: usize) -> bool {
        let Some(&i) = self.hits.get(row) else { return false };
        let path = format!("/bin/{}", self.apps[i].name);
        let r = spawn(&path);
        if r < 0 {
            self.status = format!("{}: {}", path, error_text(r));
            println!("lansator: {}: {}", path, error_text(r));
            return false;
        }
        println!("lansator: pornesc {}", path);
        true
    }

    /// False when the launcher should close.
    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' => return false,
            '\n' => return !self.launch(self.pick),
            // P6-TUF-32: Tab looks for the typed text in the files (names and content) instead of the programs.
            '\t' if !self.query.is_empty() => {
                let r = cyber_user::spawn_with("/bin/cauta", &self.query);
                println!("lansator: caut \"{}\" in fisiere{}", self.query, if r < 0 { " (nu porneste)" } else { "" });
                return r < 0;
            }
            '\u{8}' => {
                self.query.pop();
                self.search();
            }
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(self.hits.len().saturating_sub(1)),
            c if cyber_user::text::typed(c) && self.query.len() < 40 => {
                self.query.push(c);
                self.search();
            }
            _ => {}
        }
        true
    }

    /// How many hits fit in the list.
    fn rows(&self) -> usize {
        (H - self.size.1 - 24) / self.size.2
    }

    fn click(&mut self, y: usize) -> bool {
        let (_, box_h, row_h) = self.size;
        if y >= box_h + 4 {
            let row = (y - box_h - 4) / row_h;
            if row < self.rows().min(self.hits.len()) {
                return !self.launch(self.first_row() + row);
            }
        }
        true
    }

    /// The first hit shown (the list scrolls so that the chosen one is visible).
    fn first_row(&self) -> usize {
        self.pick.saturating_sub(self.rows() - 1)
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        let (p, (scale, box_h, row_h)) = (self.pal, self.size);
        c.fill(0, 0, W, H, self.bg);
        c.fill(8, 6, W - 16, box_h - 10, p.surface);
        let typed = format!("Cauta: {}_", self.query);
        c.text(16, 12, &typed, p.text, scale);
        let first = self.first_row();
        for (row, &i) in self.hits.iter().skip(first).take(self.rows()).enumerate() {
            let y = box_h + 4 + row * row_h;
            let app = &self.apps[i];
            let picked = first + row == self.pick;
            if picked {
                c.fill(4, y, W - 8, row_h - 2, p.accent);
            }
            c.text(14, y + 6, &app.title, if picked { p.on_accent } else { p.text }, scale);
            let name_x = W - 10 - app.name.len() * 6;
            c.text(name_x, y + row_h / 2 - 4, &app.name, if picked { p.on_accent } else { p.highlight }, 1);
        }
        c.text(8, H - 16, &self.status, p.dim, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Lansator", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("lansator: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut l = Launcher::read();
    println!("lansator: {} programe", l.apps.len());
    if let Some(start) = cyber_user::args().nth(1) {
        for ch in start.chars() {
            l.key(ch);
        }
    }
    l.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => l.key(k),
            Event::Click { y, buttons, .. } if buttons & 1 != 0 => l.click(y),
            Event::Click { .. } | Event::Ctrl(_) => true,
        };
        if !go_on {
            break;
        }
        l.draw(&mut c, &win);
    }
    0
}
