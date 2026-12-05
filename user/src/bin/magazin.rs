//! Magazin (P6-TUF-26, coada #24): the app store. Step 2: with no arguments, the window (see `gui`); the commands:
//!   magazin lista                the apps of the catalog, by category, with what is installed
//!   magazin cauta <cuvinte>      the apps whose name, description or category has every word
//!   magazin instaleaza <nume>    downloads, checks and installs it (its missing dependencies first)
//!   magazin actualizari          the installed apps that have a newer version in the catalog
//!   magazin actualizeaza <nume>|tot  puts the newer version in place, keeping the app's data (its `date/` folder)
//!   magazin sterge <nume>        removes an installed app (through the module manager)
//!   magazin inapoi <nume>        P6-TUF-73: back to the version kept from before the last update (and forward again)
//!   magazin aproba <nume>        approves the rights an installed app asks for (P6-TUF-27; after an update that wants more)
//!   magazin fisier <cale.cum>    installs a package from a file (a stick) only if the signed catalog lists exactly it
//!                                (its SHA-256); anything else is refused: unsigned never
//! The catalog (`catalog.toml` + `catalog.sig`) is read from the address in /etc/magazin.conf and taken only when its
//! signature is good with the project's key (/etc/cheie-actualizari.pub, the same as for releases). Without the key,
//! or with a bad or missing signature, nothing is shown and nothing is installed: unsigned never (Adrian, 5 Dec).
//! Each package must have the SHA-256 the signed catalog gives, and its module.toml must name the same app and version.
//! While the automatic test list is on the stick (`auto/teste.txt`) nothing is installed or removed.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::format;
use cyber_crypto::sha2::Sha256;
use cyber_user::println;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_UP, Window};

cyber_user::entry!(main);
cyber_user::heap!(24 * 1024 * 1024);

#[path = "../http_client.rs"]
mod http_client;
#[path = "../catalog.rs"]
#[allow(dead_code)]
mod catalog;
use catalog::{App, Catalog};
use http_client::{read_file, split_url};

const MAX_CATALOG: usize = 512 * 1024;
const MAX_PACKAGE: usize = 16 * 1024 * 1024;
const DOWNLOADS: &str = "/disk/magazin";
const AUTO_TESTS: &str = "/usb/auto/teste.txt";

struct Config {
    /// The folder address that holds catalog.toml and catalog.sig.
    catalog: String,
    address: Option<String>,
    key: String,
}

fn config() -> Config {
    let mut c = Config {
        catalog: "https://github.com/Adriancu91/cyber-magazin/releases/latest/download/".to_string(),
        address: None,
        key: "/etc/cheie-actualizari.pub".to_string(),
    };
    let Some(text) = read_file("/etc/magazin.conf", 4096) else { return c };
    for line in core::str::from_utf8(&text).unwrap_or("").lines() {
        let line = line.trim();
        let Some((name, value)) = line.split_once('=') else { continue };
        let (name, value) = (name.trim(), value.trim().to_string());
        if line.starts_with('#') || value.is_empty() {
            continue;
        }
        match name {
            "catalog" => c.catalog = value,
            "address" => c.address = Some(value),
            "cheie" => c.key = value,
            _ => println!("magazin: /etc/magazin.conf: nume necunoscut: {}", name),
        }
    }
    c
}

/// GET of a full https:// address, following up to 5 redirects (GitHub sends release files to its storage).
fn get(c: &Config, url: &str, max: usize) -> Result<Vec<u8>, String> {
    let mut target = split_url(url).ok_or_else(|| format!("adresa necunoscuta: {}", url))?;
    for _ in 0..6 {
        let r = http_client::request("magazin", c.address.as_deref(), &target.0, target.1, "GET", &target.2, "", &[], max)?;
        match r.status {
            200 => return Ok(r.body),
            301 | 302 | 303 | 307 | 308 => {
                let loc = r.location.ok_or("redirectionare fara adresa")?;
                target = split_url(&loc).ok_or_else(|| format!("redirectionare catre o adresa necunoscuta: {}", loc))?;
            }
            404 => return Err(format!("nu exista (404): {}", target.2)),
            s => return Err(format!("eroare {} la {}", s, target.2)),
        }
    }
    Err("prea multe redirectionari".to_string())
}

/// The project's public key (hex of 04||x||y).
fn public_key(path: &str) -> Result<cyber_crypto::p256::PublicKey, String> {
    let text = read_file(path, 1024).ok_or("OS-ul nu are cheia de semnare a proiectului: magazinul e inchis")?;
    let hex: Vec<u8> = text.iter().copied().filter(|b| b.is_ascii_hexdigit()).collect();
    let bytes: Option<Vec<u8>> =
        hex.chunks(2).map(|c| core::str::from_utf8(c).ok().and_then(|s| u8::from_str_radix(s, 16).ok())).collect();
    bytes
        .filter(|b| b.len() == 65)
        .and_then(|b| cyber_crypto::p256::PublicKey::new(&b))
        .ok_or_else(|| format!("cheia de semnare din {} e stricata", path))
}

const CACHE_DIR: &str = "/disk/config";
const CACHE_TEXT: &str = "/disk/config/magazin-catalog.toml";
const CACHE_SIG: &str = "/disk/config/magazin-catalog.sig";

/// Checks a catalog text against its signature and reads it.
fn verified(key: &cyber_crypto::p256::PublicKey, text: &[u8], sig: &[u8]) -> Result<Catalog, String> {
    if !key.verify::<Sha256>(text, sig) {
        return Err("semnatura catalogului nu e buna: nu il folosesc".to_string());
    }
    catalog::parse(core::str::from_utf8(text).map_err(|_| "catalogul nu e text UTF-8")?)
}

/// The catalog, taken only when its signature is good (step 6: kept in /disk/config; used again when the address
/// cannot be reached, its signature checked again; a catalog with a smaller number than the kept one is refused, so an
/// old catalog with old, fixed problems cannot be served again).
fn load(c: &Config) -> Result<Catalog, String> {
    let key = public_key(&c.key)?;
    let base = if c.catalog.ends_with('/') { c.catalog.clone() } else { format!("{}/", c.catalog) };
    let kept = match (read_file(CACHE_TEXT, MAX_CATALOG), read_file(CACHE_SIG, 1024)) {
        (Some(t), Some(g)) => verified(&key, &t, &g).ok(),
        _ => None,
    };
    println!("magazin: citesc catalogul");
    let text = match get(c, &format!("{}catalog.toml", base), MAX_CATALOG) {
        Ok(t) => t,
        Err(e) => {
            let cat = kept.ok_or(e.clone())?;
            println!("magazin: catalogul nu se poate citi ({}): folosesc copia pastrata, verificata (numarul {})", e, cat.number);
            return Ok(cat);
        }
    };
    let sig = get(c, &format!("{}catalog.sig", base), 1024).map_err(|_| "catalogul nu e semnat: nu il folosesc".to_string())?;
    let cat = verified(&key, &text, &sig)?;
    if let Some(k) = &kept {
        if cat.number < k.number {
            return Err(format!("catalogul primit (numarul {}) e mai vechi decat cel stiut ({}): nu il folosesc", cat.number, k.number));
        }
    }
    println!("magazin: catalog semnat, verificat (numarul {}, {} aplicatii)", cat.number, cat.apps.len());
    if kept.as_ref().is_none_or(|k| k.number != cat.number) {
        let mut probe = [0u8; 1];
        if cyber_user::list(CACHE_DIR, &mut probe) >= 0 || cyber_user::create(CACHE_DIR, true) >= 0 {
            let _ = write_to(CACHE_TEXT, &text).and_then(|_| write_to(CACHE_SIG, &sig));
        }
    }
    Ok(cat)
}

/// The installed modules: (name, version).
fn installed() -> Vec<(String, String)> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::modules::list(&mut buf);
    if n < 0 {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?.to_string(), w.next()?.to_string()))
        })
        .collect()
}

fn line(a: &App, have: &[(String, String)]) -> String {
    let state = match have.iter().find(|(n, _)| *n == a.name) {
        Some((_, v)) if catalog::newer(&a.version, v) => format!("  [instalat {}, nou {}]", v, a.version),
        Some(_) => "  [instalat]".to_string(),
        None => String::new(),
    };
    let rights = if a.rights.is_empty() { String::new() } else { format!(" (drepturi: {})", a.rights.join(", ")) };
    format!("  {} {} - {}, {} KiB{}{}", a.name, a.version, a.description, a.size.div_ceil(1024), rights, state)
}

fn show(apps: &[&App], have: &[(String, String)]) {
    let mut cats: Vec<&str> = catalog::CATEGORIES.to_vec();
    for a in apps {
        if !cats.contains(&a.category.as_str()) {
            cats.push(a.category.as_str());
        }
    }
    for cat in cats {
        let here: Vec<&&App> = apps.iter().filter(|a| a.category == cat).collect();
        if here.is_empty() {
            continue;
        }
        println!("{}:", cat);
        for a in here {
            println!("{}", line(a, have));
        }
    }
}

fn exists(path: &str) -> bool {
    cyber_user::stat(path) >= 0
}

fn write_file(path: &str, data: &[u8]) -> Result<(), String> {
    let mut probe = [0u8; 1];
    if cyber_user::list(DOWNLOADS, &mut probe) < 0 && cyber_user::create(DOWNLOADS, true) < 0 {
        return Err(format!("nu pot crea dosarul {}", DOWNLOADS));
    }
    write_to(path, data)
}

/// Writes `data` as the file `path` (an old one is replaced).
fn write_to(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
    if cyber_user::create(path, false) < 0 {
        return Err(format!("nu pot crea {}", path));
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    for part in data.chunks(64 * 1024) {
        if cyber_user::write(fd as u64, part) != part.len() as i64 {
            cyber_user::close(fd);
            let _ = cyber_user::remove(path);
            return Err(format!("{}: scriere incompleta", path));
        }
    }
    cyber_user::close(fd);
    Ok(())
}

/// Downloads one app, checks it against the signed catalog and installs it (or, `upgrade`, replaces the installed one).
fn install_one(c: &Config, a: &App, upgrade: bool) -> Result<(), String> {
    println!("magazin: descarc {} {} ({} KiB)", a.name, a.version, a.size.div_ceil(1024));
    let data = get(c, &a.url, MAX_PACKAGE)?;
    if Sha256::digest(&data) != a.sha256 {
        return Err(format!("{}: suma SHA-256 nu se potriveste cu catalogul semnat: nu il instalez", a.name));
    }
    let manifest = catalog::package_manifest(&data).ok_or_else(|| format!("{}: pachetul nu are module.toml", a.name))?;
    let (name, version) = (catalog::manifest_value(&manifest, "name"), catalog::manifest_value(&manifest, "version"));
    if name.as_deref() != Some(a.name.as_str()) || version.as_deref() != Some(a.version.as_str()) {
        return Err(format!(
            "{}: pachetul spune {} {}, catalogul {} {}: nu il instalez",
            a.name,
            name.unwrap_or_default(),
            version.unwrap_or_default(),
            a.name,
            a.version
        ));
    }
    let path = format!("{}/{}.cum", DOWNLOADS, a.name);
    write_file(&path, &data)?;
    let r = if upgrade { cyber_user::modules::upgrade(&path) } else { cyber_user::modules::install(&path) };
    let _ = cyber_user::remove(&path);
    if r < 0 {
        return Err(format!("{}: managerul de module a refuzat: {}", a.name, cyber_user::error_text(r)));
    }
    println!("magazin: {} {} verificat si {}", a.name, a.version, if upgrade { "pus in locul celei vechi (datele raman)" } else { "instalat" });
    // P6-TUF-27: a new app gets the rights it showed before "Sigur?" / the command; an update that asks for more keeps
    // the old ones until `aproba` (the kernel says which are new).
    if !upgrade {
        approve(&a.name)?;
    }
    Ok(())
}

fn install(c: &Config, name: &str) -> Result<(), String> {
    let cat = load(c)?;
    let have = installed();
    if have.iter().any(|(n, _)| n == name) {
        println!("magazin: {} e deja instalat", name);
        return Ok(());
    }
    let order = catalog::plan(&cat, name, &|n| have.iter().any(|(h, _)| h == n))?;
    if order.len() > 1 {
        println!("magazin: instalez intai ce ii trebuie: {}", order[..order.len() - 1].join(", "));
    }
    let a = cat.apps.iter().find(|a| a.name == name).ok_or("lipsa")?;
    if !a.rights.is_empty() {
        println!("magazin: {} cere drepturile: {}", a.name, a.rights.join(", "));
    }
    for n in &order {
        let app = cat.apps.iter().find(|a| &a.name == n).ok_or("lipsa")?;
        install_one(c, app, false)?;
    }
    Ok(())
}

/// Step 5: a package from a file, taken only when the signed catalog (or its kept copy) lists exactly these bytes.
fn from_file(c: &Config, path: &str) -> Result<(), String> {
    let data = read_file(path, MAX_PACKAGE).ok_or_else(|| format!("nu pot citi {}", path))?;
    let sum = Sha256::digest(&data);
    let inside = catalog::package_manifest(&data).ok_or_else(|| format!("{}: pachetul nu are module.toml", path))?;
    let (name, version) = (catalog::manifest_value(&inside, "name"), catalog::manifest_value(&inside, "version"));
    let cat = load(c)?;
    let a = cat
        .apps
        .iter()
        .find(|a| a.sha256 == sum && Some(&a.name) == name.as_ref() && Some(&a.version) == version.as_ref())
        .ok_or_else(|| format!("{} nu e in catalogul semnat (suma lui nu e acolo): nu il instalez", path))?;
    println!("magazin: {} este {} {} din catalogul semnat", path, a.name, a.version);
    let have = installed();
    if have.iter().any(|(n, _)| *n == a.name) {
        println!("magazin: {} e deja instalat", a.name);
        return Ok(());
    }
    let order = catalog::plan(&cat, &a.name, &|n| have.iter().any(|(h, _)| h == n))?;
    for d in &order[..order.len() - 1] {
        let dep = cat.apps.iter().find(|x| &x.name == d).ok_or("lipsa")?;
        install_one(c, dep, false)?;
    }
    let r = cyber_user::modules::install(path);
    if r < 0 {
        return Err(format!("{}: managerul de module a refuzat: {}", a.name, cyber_user::error_text(r)));
    }
    println!("magazin: {} {} instalat din fisier (verificat cu catalogul semnat)", a.name, a.version);
    approve(&a.name)?;
    Ok(())
}

fn approve(name: &str) -> Result<(), String> {
    let r = cyber_user::modules::approve(name);
    if r < 0 {
        return Err(format!("{}: drepturile nu au putut fi aprobate: {}", name, cyber_user::error_text(r)));
    }
    println!("magazin: {}: drepturile cerute sunt aprobate", name);
    Ok(())
}

/// Updates `name` (or every app with a newer version, `tot`); missing new dependencies are installed first.
fn update(c: &Config, name: &str) -> Result<(), String> {
    let cat = load(c)?;
    let have = installed();
    let newer: Vec<&App> = cat
        .apps
        .iter()
        .filter(|a| (name == "tot" || a.name == name) && have.iter().any(|(n, v)| *n == a.name && catalog::newer(&a.version, v)))
        .collect();
    if newer.is_empty() {
        if name != "tot" && !have.iter().any(|(n, _)| n == name) {
            return Err(format!("{} nu e instalat", name));
        }
        println!("magazin: {} la zi", if name == "tot" { "toate aplicatiile sunt" } else { name });
        return Ok(());
    }
    for a in newer {
        let missing = catalog::plan(&cat, &a.name, &|n| n == a.name || installed().iter().any(|(h, _)| h == n))?;
        for d in &missing {
            let dep = cat.apps.iter().find(|x| &x.name == d).ok_or("lipsa")?;
            install_one(c, dep, false)?;
        }
        install_one(c, a, true)?;
    }
    Ok(())
}

fn run(args: &[&str]) -> Result<(), String> {
    let c = config();
    let changes = matches!(args.first(), Some(&"instaleaza") | Some(&"sterge") | Some(&"actualizeaza") | Some(&"fisier") | Some(&"aproba") | Some(&"inapoi"));
    if changes && exists(AUTO_TESTS) {
        return Err("lista automata de teste e pe stick: nu schimb aplicatiile acum".to_string());
    }
    match args {
        ["lista"] => {
            let cat = load(&c)?;
            let have = installed();
            show(&cat.apps.iter().collect::<Vec<_>>(), &have);
        }
        ["cauta", words @ ..] if !words.is_empty() => {
            let cat = load(&c)?;
            let found = catalog::search(&cat, &words.join(" "));
            if found.is_empty() {
                println!("magazin: nimic gasit pentru `{}`", words.join(" "));
            } else {
                show(&found, &installed());
            }
        }
        ["instaleaza", name] => install(&c, name)?,
        ["actualizeaza", name] => update(&c, name)?,
        ["fisier", path] => from_file(&c, path)?,
        ["aproba", name] => approve(name)?,
        ["actualizari"] => {
            let cat = load(&c)?;
            let have = installed();
            let newer: Vec<&App> = cat
                .apps
                .iter()
                .filter(|a| have.iter().any(|(n, v)| *n == a.name && catalog::newer(&a.version, v)))
                .collect();
            if newer.is_empty() {
                println!("magazin: toate aplicatiile sunt la zi");
            } else {
                show(&newer, &have);
            }
        }
        // P6-TUF-73 (coada #72): back to the version kept from before the last update (the current one is kept instead).
        ["inapoi", name] => {
            let mut buf = [0u8; 64];
            let n = cyber_user::modules::previous(name, &mut buf);
            if n < 0 {
                return Err(format!("{}: nu exista o versiune dinainte (se pastreaza la prima actualizare)", name));
            }
            let old = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
            let now = installed().into_iter().find(|(a, _)| a == name).map(|(_, v)| v).unwrap_or_default();
            let r = cyber_user::modules::rollback(name);
            if r < 0 {
                return Err(format!("{}: {}", name, cyber_user::error_text(r)));
            }
            println!("magazin: {} inapoi la {} (versiunea {} pastrata: `magazin inapoi {}` revine la ea; datele raman)", name, old, now, name);
        }
        ["sterge", name] => {
            let r = cyber_user::modules::remove(name);
            if r < 0 {
                return Err(format!("{}: {}", name, cyber_user::error_text(r)));
            }
            println!("magazin: {} sters", name);
        }
        _ => return Err("folosire: magazin (fereastra) | lista | cauta <cuvinte> | instaleaza <nume> | actualizari | actualizeaza <nume>|tot | sterge <nume> | inapoi <nume> | aproba <nume> | fisier <cale.cum>".to_string()),
    }
    Ok(())
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.is_empty() {
        return gui();
    }
    match run(&args) {
        Ok(()) => 0,
        Err(e) => {
            println!("magazin: {}", e);
            1
        }
    }
}

// ---- The window (step 2) ----
// Left: the categories and "Actualizari"; middle: the search line and the apps; right: the chosen app's page with its
// button (Instaleaza / Sterge). Installing or removing asks "Sigur?" first and shows the rights the app asks for.
// Keys: letters = search, Backspace, Up/Down = app, Tab = next category, Enter = the button, Delete = remove, Esc.
// Inspiration (ideas only): the three-pane layout of desktop app stores (GNOME Software).

const W: usize = 860;
const H: usize = 540;
const LEFT_W: usize = 170;
const MID_X: usize = LEFT_W + 10;
const MID_W: usize = 300;
const PAGE_X: usize = MID_X + MID_W + 10;
const TOP: usize = 44;
const ROW_H: usize = 34;
const LIST_Y: usize = TOP + 36;
const ROWS: usize = (H - LIST_Y - 28) / ROW_H;
const BUTTON_Y: usize = H - 80;

const BG: u32 = 0x00_F4_F6_F8;
const PANEL: u32 = 0x00_FF_FF_FF;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const ON: u32 = 0x00_20_70_C0;
const PICK: u32 = 0x00_C8_DC_F0;
const GOOD: u32 = 0x00_2E_9E_4F;
const BAD: u32 = 0x00_C8_3C_3C;
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];

struct Store {
    conf: Config,
    cat: Option<Catalog>,
    error: String,
    have: Vec<(String, String)>,
    /// 0 = Toate, 1..=6 = the categories, 7 = Actualizari.
    group: usize,
    search: String,
    pick: usize,
    /// Waiting for "Sigur?" before this action.
    confirm: Option<Action>,
    status: String,
}

fn groups() -> Vec<&'static str> {
    let mut g = alloc::vec!["Toate"];
    g.extend_from_slice(&catalog::CATEGORIES);
    g.push("Actualizari");
    g
}

impl Store {
    fn reload(&mut self) {
        match load(&self.conf) {
            Ok(c) => {
                self.cat = Some(c);
                self.error.clear();
            }
            Err(e) => {
                self.cat = None;
                self.error = e;
            }
        }
        self.have = installed();
    }

    fn installed_version(&self, name: &str) -> Option<&str> {
        self.have.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    fn shown(&self) -> Vec<&App> {
        let Some(cat) = &self.cat else { return Vec::new() };
        let g = groups();
        catalog::search(cat, &self.search.chars().map(cyber_user::text::fold_char).collect::<String>())
            .into_iter()
            .filter(|a| match self.group {
                0 => true,
                i if i == g.len() - 1 => self.installed_version(&a.name).is_some_and(|v| catalog::newer(&a.version, v)),
                i => a.category == g[i],
            })
            .collect()
    }

    fn chosen(&self) -> Option<&App> {
        self.shown().get(self.pick).copied()
    }

    fn set_group(&mut self, g: usize) {
        self.group = g % groups().len();
        self.pick = 0;
        self.confirm = None;
    }

    /// What the button does for the chosen app.
    fn action(&self, a: &App) -> Action {
        match self.installed_version(&a.name) {
            None => Action::Install,
            Some(v) if catalog::newer(&a.version, v) => Action::Update,
            Some(_) => Action::Remove,
        }
    }

    fn act(&mut self, c: &mut Canvas, win: &Window, wanted: Option<Action>) {
        let Some(a) = self.chosen().cloned() else { return };
        let action = wanted.unwrap_or(self.action(&a));
        if self.confirm != Some(action) {
            self.confirm = Some(action);
            return;
        }
        self.confirm = None;
        if exists(AUTO_TESTS) {
            self.status = "lista automata de teste e pe stick: nu schimb aplicatiile acum".to_string();
            return;
        }
        self.status = match action {
            Action::Install => format!("descarc si verific {}...", a.name),
            Action::Update => format!("descarc si verific {} {}...", a.name, a.version),
            Action::Remove => format!("sterg {}...", a.name),
        };
        self.draw(c, win);
        let r = match action {
            Action::Install => install(&self.conf, &a.name).map(|_| format!("{} {} instalat (verificat cu catalogul semnat)", a.name, a.version)),
            // The page showed the rights the new version asks for before "Sigur?": they are approved with it.
            Action::Update => update(&self.conf, &a.name)
                .and_then(|_| approve(&a.name))
                .map(|_| format!("{} actualizat la {} (datele au ramas)", a.name, a.version)),
            Action::Remove => {
                let r = cyber_user::modules::remove(&a.name);
                if r < 0 { Err(format!("{}: {}", a.name, cyber_user::error_text(r))) } else { Ok(format!("{} sters", a.name)) }
            }
        };
        self.status = match r {
            Ok(t) => t,
            Err(e) => format!("NU: {}", e),
        };
        println!("magazin: {}", self.status);
        self.have = installed();
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(12, 10, "Magazin", TEXT, 2);
        let note = "doar aplicatii semnate de proiect";
        c.text(W - 12 - note.len() * 6, 16, note, DIM, 1);
        // Left: the groups.
        let updates = self.cat.as_ref().map_or(0, |cat| {
            cat.apps.iter().filter(|a| self.installed_version(&a.name).is_some_and(|v| catalog::newer(&a.version, v))).count()
        });
        for (i, g) in groups().iter().enumerate() {
            let y = TOP + i * 30;
            if i == self.group {
                c.fill(6, y - 4, LEFT_W - 6, 26, ON);
            }
            let label = if *g == "Actualizari" && updates > 0 { format!("{} ({})", g, updates) } else { g.to_string() };
            c.text(14, y + 2, &label, if i == self.group { WHITE } else { TEXT }, 1);
        }
        // Middle: search and list.
        c.fill(MID_X, TOP - 4, MID_W, 28, PANEL);
        let search = if self.search.is_empty() { "scrie ca sa cauti".to_string() } else { format!("{}_", self.search) };
        c.text(MID_X + 8, TOP + 2, &search, if self.search.is_empty() { DIM } else { TEXT }, 2);
        c.fill(MID_X, LIST_Y - 4, MID_W, H - LIST_Y - 20, PANEL);
        if self.cat.is_none() {
            c.text(MID_X + 8, LIST_Y + 4, "Magazinul e inchis:", BAD, 1);
            for (i, l) in wrap(&self.error, (MID_W - 16) / 6).iter().take(8).enumerate() {
                c.text(MID_X + 8, LIST_Y + 20 + i * 12, l, TEXT, 1);
            }
        }
        let shown = self.shown();
        if self.cat.is_some() && shown.is_empty() {
            c.text(MID_X + 8, LIST_Y + 4, "nicio aplicatie aici", DIM, 1);
        }
        let first = self.pick.saturating_sub(ROWS - 1);
        for (i, a) in shown.iter().enumerate().skip(first).take(ROWS) {
            let y = LIST_Y + (i - first) * ROW_H;
            if i == self.pick {
                c.fill(MID_X, y - 4, MID_W, ROW_H - 2, PICK);
            }
            c.text(MID_X + 8, y, &a.name, TEXT, 2);
            let mark = match self.installed_version(&a.name) {
                Some(v) if catalog::newer(&a.version, v) => ("versiune noua", ON),
                Some(_) => ("instalat", GOOD),
                None => ("", DIM),
            };
            c.text(MID_X + MID_W - 8 - mark.0.len() * 6, y + 4, mark.0, mark.1, 1);
            let mut d = a.description.clone();
            d.truncate((MID_W - 16) / 6);
            c.text(MID_X + 8, y + 18, &d, DIM, 1);
        }
        // Right: the app's page.
        let pw = W - PAGE_X - 8;
        c.fill(PAGE_X, TOP - 4, pw, H - TOP - 16, PANEL);
        if let Some(a) = self.chosen() {
            let mut y = TOP + 4;
            c.text(PAGE_X + 10, y, &a.name, TEXT, 2);
            y += 26;
            let mut lines = alloc::vec![
                format!("versiunea {} - {}", a.version, a.category),
                format!("marime: {} KiB", a.size.div_ceil(1024)),
            ];
            lines.push(match self.installed_version(&a.name) {
                Some(v) if catalog::newer(&a.version, v) => format!("instalat: {} (in catalog: {})", v, a.version),
                Some(v) => format!("instalat: {}", v),
                None => "neinstalat".to_string(),
            });
            for l in &lines {
                c.text(PAGE_X + 10, y, l, DIM, 1);
                y += 14;
            }
            y += 8;
            for l in wrap(&a.description, (pw - 20) / 6).iter().take(5) {
                c.text(PAGE_X + 10, y, l, TEXT, 1);
                y += 14;
            }
            y += 8;
            c.text(PAGE_X + 10, y, "Drepturi cerute:", TEXT, 1);
            y += 14;
            let rights = if a.rights.is_empty() { "niciunul".to_string() } else { a.rights.join(", ") };
            for l in wrap(&rights, (pw - 30) / 6).iter().take(3) {
                c.text(PAGE_X + 20, y, l, DIM, 1);
                y += 14;
            }
            if !a.depends.is_empty() {
                y += 6;
                c.text(PAGE_X + 10, y, &format!("Are nevoie de: {}", a.depends.join(", ")), TEXT, 1);
            }
            let (label, color) = match (self.confirm, self.action(a)) {
                (Some(Action::Remove), _) => ("Sterg? Enter = Da, Esc = Nu", BAD),
                (Some(_), _) => ("Sigur? Enter = Da, Esc = Nu", BAD),
                (None, Action::Install) => ("Instaleaza", ON),
                (None, Action::Update) => ("Actualizeaza", ON),
                (None, Action::Remove) => ("Sterge", DIM),
            };
            c.fill(PAGE_X + 10, BUTTON_Y, label.len() * 12 + 24, 32, color);
            c.text(PAGE_X + 22, BUTTON_Y + 8, label, WHITE, 2);
            if self.action(a) == Action::Update {
                c.text(PAGE_X + 10, BUTTON_Y - 16, "datele aplicatiei raman; Delete = sterge", DIM, 1);
            }
        }
        let help = "litere: cauta   Sus/Jos: aplicatia   Tab: categoria   Enter: butonul   Esc: iesire";
        c.text(12, H - 14, if self.status.is_empty() { help } else { &self.status }, if self.status.starts_with("NU") { BAD } else { DIM }, 1);
        win.present_all(c);
    }

    fn click(&mut self, x: usize, y: usize, c: &mut Canvas, win: &Window) {
        if x < LEFT_W && y >= TOP - 4 {
            let i = (y + 4 - TOP) / 30;
            if i < groups().len() {
                self.set_group(i);
            }
        } else if (MID_X..MID_X + MID_W).contains(&x) && y >= LIST_Y - 4 {
            let row = self.pick.saturating_sub(ROWS - 1) + (y + 4 - LIST_Y) / ROW_H;
            if row < self.shown().len() {
                self.pick = row;
                self.confirm = None;
            }
        } else if x >= PAGE_X && (BUTTON_Y..BUTTON_Y + 32).contains(&y) {
            self.act(c, win, None);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Install,
    Update,
    Remove,
}

/// Splits a text into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        if !cur.is_empty() && cur.len() + 1 + w.len() > width {
            out.push(core::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn gui() -> i64 {
    let win = match Window::open("Magazin", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("magazin: nu pot deschide fereastra ({})", cyber_user::error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut s = Store {
        conf: config(),
        cat: None,
        error: "citesc catalogul...".to_string(),
        have: Vec::new(),
        group: 0,
        search: String::new(),
        pick: 0,
        confirm: None,
        status: String::new(),
    };
    s.draw(&mut c, &win);
    s.reload();
    s.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') if s.confirm.is_some() => s.confirm = None,
            Event::Key('\u{1b}') => break,
            Event::Key('\t') => s.set_group(s.group + 1),
            Event::Key(KEY_UP) => {
                s.pick = s.pick.saturating_sub(1);
                s.confirm = None;
            }
            Event::Key(KEY_DOWN) => {
                s.pick = (s.pick + 1).min(s.shown().len().saturating_sub(1));
                s.confirm = None;
            }
            Event::Key('\n') => s.act(&mut c, &win, s.confirm),
            Event::Key(KEY_DELETE) => {
                if s.chosen().is_some_and(|a| s.installed_version(&a.name).is_some()) {
                    s.act(&mut c, &win, Some(Action::Remove));
                }
            }
            Event::Key('\u{8}') => {
                s.search.pop();
                s.pick = 0;
            }
            Event::Key(k) if (k.is_alphanumeric() || k == ' ' || k == '-') && s.search.len() < 30 => {
                s.search.extend(k.to_lowercase());
                s.pick = 0;
                s.confirm = None;
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => s.click(x, y, &mut c, &win),
            _ => {}
        }
        s.draw(&mut c, &win);
    }
    0
}
