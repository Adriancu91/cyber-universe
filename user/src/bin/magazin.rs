//! Magazin (P6-TUF-26, coada #24, step 1): the app store, for now as commands (the window comes in step 2).
//!   magazin [lista]              the apps of the catalog, by category, with what is installed
//!   magazin cauta <cuvinte>      the apps whose name, description or category has every word
//!   magazin instaleaza <nume>    downloads, checks and installs it (its missing dependencies first)
//!   magazin actualizari          the installed apps that have a newer version in the catalog
//!   magazin sterge <nume>        removes an installed app (through the module manager)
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

cyber_user::entry!(main);
cyber_user::heap!(24 * 1024 * 1024);

#[path = "../http_client.rs"]
mod http_client;
#[path = "../catalog.rs"]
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

/// The catalog, taken only when its signature is good.
fn load(c: &Config) -> Result<Catalog, String> {
    let key = public_key(&c.key)?;
    let base = if c.catalog.ends_with('/') { c.catalog.clone() } else { format!("{}/", c.catalog) };
    println!("magazin: citesc catalogul");
    let text = get(c, &format!("{}catalog.toml", base), MAX_CATALOG)?;
    let sig = get(c, &format!("{}catalog.sig", base), 1024).map_err(|_| "catalogul nu e semnat: nu il folosesc".to_string())?;
    if !key.verify::<Sha256>(&text, &sig) {
        return Err("semnatura catalogului nu e buna: nu il folosesc".to_string());
    }
    let cat = catalog::parse(core::str::from_utf8(&text).map_err(|_| "catalogul nu e text UTF-8")?)?;
    println!("magazin: catalog semnat, verificat (numarul {}, {} aplicatii)", cat.number, cat.apps.len());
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
    let _ = cyber_user::remove(path);
    let mut probe = [0u8; 1];
    if cyber_user::list(DOWNLOADS, &mut probe) < 0 && cyber_user::create(DOWNLOADS, true) < 0 {
        return Err(format!("nu pot crea dosarul {}", DOWNLOADS));
    }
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

/// Downloads one app, checks it against the signed catalog and installs it.
fn install_one(c: &Config, a: &App) -> Result<(), String> {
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
    let r = cyber_user::modules::install(&path);
    let _ = cyber_user::remove(&path);
    if r < 0 {
        return Err(format!("{}: managerul de module a refuzat: {}", a.name, cyber_user::error_text(r)));
    }
    println!("magazin: {} {} verificat si instalat", a.name, a.version);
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
        install_one(c, app)?;
    }
    Ok(())
}

fn run(args: &[&str]) -> Result<(), String> {
    let c = config();
    let changes = matches!(args.first(), Some(&"instaleaza") | Some(&"sterge"));
    if changes && exists(AUTO_TESTS) {
        return Err("lista automata de teste e pe stick: nu schimb aplicatiile acum".to_string());
    }
    match args {
        [] | ["lista"] => {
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
        ["sterge", name] => {
            let r = cyber_user::modules::remove(name);
            if r < 0 {
                return Err(format!("{}: {}", name, cyber_user::error_text(r)));
            }
            println!("magazin: {} sters", name);
        }
        _ => return Err("folosire: magazin [lista] | cauta <cuvinte> | instaleaza <nume> | actualizari | sterge <nume>".to_string()),
    }
    Ok(())
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    match run(&args) {
        Ok(()) => 0,
        Err(e) => {
            println!("magazin: {}", e);
            1
        }
    }
}
