//! Veriga 4 din `LANT-DATE.md`: textul cu numere al amestecului W2, ca `text_numere(octeti, samanta)` din
//! `unelte/numere_ws.py` (Kronos), fără Python.
//!
//! Scris de noi, după ce face unealta (citită în `Adriancu91/cyberspace`, commit `7bad548`): bucăți de 6–30 de rânduri,
//! fiecare rând ales cu greutăți dintre șase feluri (calcule, date, prețuri, măsuri, ordine, propoziții), despărțite de
//! `<|endoftext|>`. Generatorul e cel al lui Python (`random.Random`, vezi [`crate::pyrandom`]); fiecare număr la
//! întâmplare se cere în ordinea în care îl cere Python (argumentele de la stânga la dreapta, condiția unei expresii
//! `x if c else y` înaintea ramurii). Calendarul e cel gregorian (ca `datetime.date`). Proba: `tests/numere.rs`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::pyrandom::PyRandom;
use crate::text_py;

pub const SEPARATOR: &str = "<|endoftext|>";
/// Cât scrie `scrie_numere` (`unelte/antreneaza_tokenizer_ws.py`, `NUMERE_OCTETI`).
pub const NUMERE_OCTETI: u64 = 260_000_000;

const UNITATI_RO: [&str; 20] = ["zero", "unu", "doi", "trei", "patru", "cinci", "șase", "șapte", "opt", "nouă", "zece",
    "unsprezece", "doisprezece", "treisprezece", "paisprezece", "cincisprezece", "șaisprezece", "șaptesprezece",
    "optsprezece", "nouăsprezece"];
const ZECI_RO: [&str; 10] = ["", "", "douăzeci", "treizeci", "patruzeci", "cincizeci", "șaizeci", "șaptezeci", "optzeci",
    "nouăzeci"];
const SUTE_RO: [&str; 10] = ["", "o sută", "două sute", "trei sute", "patru sute", "cinci sute", "șase sute",
    "șapte sute", "opt sute", "nouă sute"];
const UNITATI_EN: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const ZECI_EN: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const LUNI_RO: [&str; 12] = ["ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august",
    "septembrie", "octombrie", "noiembrie", "decembrie"];
const LUNI_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December"];
const ZILE_RO: [&str; 7] = ["luni", "marți", "miercuri", "joi", "vineri", "sâmbătă", "duminică"];
const ZILE_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const ORDINALE_RO: [&str; 10] = ["primul", "al doilea", "al treilea", "al patrulea", "al cincilea", "al șaselea",
    "al șaptelea", "al optulea", "al nouălea", "al zecelea"];
const LUCRURI: [(&str, &str); 20] = [("apples", "mere"), ("books", "cărți"), ("cats", "pisici"), ("stars", "stele"),
    ("days", "zile"), ("trees", "copaci"), ("birds", "păsări"), ("cars", "mașini"), ("houses", "case"),
    ("flowers", "flori"), ("pencils", "creioane"), ("chairs", "scaune"), ("eggs", "ouă"), ("coins", "monede"),
    ("pages", "pagini"), ("boxes", "cutii"), ("steps", "trepte"), ("windows", "ferestre"), ("stones", "pietre"),
    ("letters", "scrisori")];
const NUME: [&str; 14] = ["Ana", "Mihai", "Ioana", "Andrei", "Maria", "Tom", "Lily", "Sam", "Mia", "Ben", "Elena", "Radu",
    "Sara", "Max"];
const PRODUSE: [(&str, &str); 8] = [("a loaf of bread", "o pâine"), ("a notebook", "un caiet"), ("a ticket", "un bilet"),
    ("a toy", "o jucărie"), ("a coffee", "o cafea"), ("a pen", "un pix"), ("a book", "o carte"), ("a ball", "o minge")];
/// Greutățile felurilor (`FELURI`), în ordine: calcule, date, prețuri, măsuri, ordine, propoziții.
const GREUTATI: [f64; 6] = [0.30, 0.14, 0.12, 0.14, 0.14, 0.16];

// --- numere în litere și forme ------------------------------------------------------------------------------------

/// 0–999 în română, forma de numărat (`in_litere_ro`).
pub fn in_litere_ro(n: u32) -> String {
    assert!(n <= 999);
    let (sute, rest) = (n / 100, n % 100);
    let coada = if rest < 20 {
        if rest != 0 || sute == 0 { UNITATI_RO[rest as usize].to_string() } else { String::new() }
    } else {
        let (zeci, unitati) = (rest / 10, rest % 10);
        let mut c = ZECI_RO[zeci as usize].to_string();
        if unitati != 0 {
            c.push_str(" și ");
            c.push_str(UNITATI_RO[unitati as usize]);
        }
        c
    };
    uneste_nevide(&[SUTE_RO[sute as usize], &coada])
}

/// 0–999 în engleză (`in_litere_en`).
pub fn in_litere_en(n: u32) -> String {
    assert!(n <= 999);
    let (sute, rest) = (n / 100, n % 100);
    let coada = if rest < 20 {
        if rest != 0 || sute == 0 { UNITATI_EN[rest as usize].to_string() } else { String::new() }
    } else {
        let (zeci, unitati) = (rest / 10, rest % 10);
        let mut c = ZECI_EN[zeci as usize].to_string();
        if unitati != 0 {
            c.push('-');
            c.push_str(UNITATI_EN[unitati as usize]);
        }
        c
    };
    let cap = if sute != 0 { format!("{} hundred", UNITATI_EN[sute as usize]) } else { String::new() };
    uneste_nevide(&[&cap, &coada])
}

fn uneste_nevide(parti: &[&str]) -> String {
    let v: Vec<&str> = parti.iter().copied().filter(|p| !p.is_empty()).collect();
    v.join(" ")
}

/// `ordinal_en`: 1st, 2nd, 3rd, 4th, 11th, 12th, 13th, 21st, 112th.
pub fn ordinal_en(n: i64) -> String {
    let m100 = n.rem_euclid(100);
    if (10..=20).contains(&m100) {
        return format!("{}th", n);
    }
    let coada = match n.rem_euclid(10) {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    };
    format!("{}{}", n, coada)
}

/// `cu_de`: „5 mere”, „20 de mere”, „101 mere”, „120 de mere”.
pub fn cu_de(n: i64, substantiv: &str) -> String {
    let m = n.rem_euclid(100);
    if n >= 20 && !(1..=19).contains(&m) {
        format!("{} de {}", n, substantiv)
    } else {
        format!("{} {}", n, substantiv)
    }
}

/// `f"{n:,}"`: grupe de trei cifre despărțite de virgulă.
pub fn cu_virgule(n: i64) -> String {
    let cifre = n.unsigned_abs().to_string();
    let mut out = String::new();
    if n < 0 {
        out.push('-');
    }
    let l = cifre.len();
    for (i, c) in cifre.chars().enumerate() {
        if i > 0 && (l - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `mii_ro`: `f"{n:,}".replace(",", ".")`.
pub fn mii_ro(n: i64) -> String {
    cu_virgule(n).replace(',', ".")
}

/// `str.capitalize()`: prima literă mare (forma de titlu), restul mici (ca `str.lower()` al lui Python).
pub fn capitalize(s: &str) -> String {
    let mut it = s.chars();
    match it.next() {
        None => String::new(),
        Some(c) => {
            let mut out: String = titlu(c);
            out.push_str(&text_py::mici(it.as_str()));
            out
        }
    }
}

/// Forma de titlu a unei litere; pentru literele din acest text (latine, cu diacritice românești, cifre) e aceeași cu
/// litera mare. Literele care au o formă de titlu diferită (ex. „ǆ”) nu apar în text: refuzate, ca să nu greșim tăcut.
fn titlu(c: char) -> String {
    assert!(!matches!(c, 'Ǆ'..='ǌ' | 'Ǳ'..='ǳ'), "litera {:?} are altă formă de titlu", c);
    let mut s = String::new();
    for u in c.to_uppercase() {
        s.push(u);
    }
    s
}

/// `repr` al unei liste de întregi: `[1, 2, 3]`.
fn lista(v: &[i64]) -> String {
    let parti: Vec<String> = v.iter().map(|x| x.to_string()).collect();
    format!("[{}]", parti.join(", "))
}

fn uneste(v: &[i64], sep: &str) -> String {
    let parti: Vec<String> = v.iter().map(|x| x.to_string()).collect();
    parti.join(sep)
}

// --- calendarul (ca `datetime.date`) ----------------------------------------------------------------------------

/// O zi din calendarul gregorian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zi {
    pub an: i64,
    pub luna: u32,
    pub zi: u32,
    /// zile de la 1 ianuarie 1900 (o zi de luni)
    zile: i64,
}

fn bisect(an: i64) -> bool {
    (an % 4 == 0 && an % 100 != 0) || an % 400 == 0
}

fn zile_in_luna(an: i64, luna: u32) -> u32 {
    match luna {
        2 => if bisect(an) { 29 } else { 28 },
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Zi {
    /// `date(1900, 1, 1) + timedelta(days=zile)`, zile ≥ 0.
    pub fn din_1900(zile: i64) -> Zi {
        assert!(zile >= 0);
        let mut rest = zile;
        let mut an = 1900i64;
        loop {
            let z = if bisect(an) { 366 } else { 365 };
            if rest < z {
                break;
            }
            rest -= z;
            an += 1;
        }
        let mut luna = 1u32;
        loop {
            let z = zile_in_luna(an, luna) as i64;
            if rest < z {
                break;
            }
            rest -= z;
            luna += 1;
        }
        Zi { an, luna, zi: rest as u32 + 1, zile }
    }

    pub fn plus(self, zile: i64) -> Zi {
        Zi::din_1900(self.zile + zile)
    }

    /// `weekday()`: luni = 0 … duminică = 6 (1 ianuarie 1900 a fost luni).
    pub fn weekday(self) -> usize {
        self.zile.rem_euclid(7) as usize
    }

    /// `isoformat()`: AAAA-LL-ZZ.
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.an, self.luna, self.zi)
    }
}

// --- felurile de rânduri ------------------------------------------------------------------------------------------

fn ri(r: &mut PyRandom, a: i64, b: i64) -> i64 {
    r.randint(a, b).expect("interval nevid")
}

fn alege<T: Copy>(r: &mut PyRandom, v: &[T]) -> T {
    v[r.choice(v.len())]
}

fn calcule(r: &mut PyRandom) -> String {
    let (mut a, mut b, c) = (ri(r, 0, 999), ri(r, 0, 999), ri(r, 2, 12));
    let fel = r.randrange(16);
    match fel {
        0 => format!("{} + {} = {}", a, b, a + b),
        1 => {
            let (x, y) = (a.max(b), a.min(b));
            format!("{} - {} = {}", x, y, x - y)
        }
        2 => {
            a = ri(r, 0, 99);
            b = ri(r, 0, 99);
            let op = alege(r, &["*", "x", "×"]);
            format!("{} {} {} = {}", a, op, b, a * b)
        }
        3 => {
            b = ri(r, 1, 99);
            let op = alege(r, &["/", ":", "÷"]);
            format!("{} {} {} = {}", a * b, op, b, a)
        }
        4 => format!("{} + {} + {} = {}", a, b, c, a + b + c),
        5 => {
            a = ri(r, 1, 99);
            b = ri(r, 1, 99);
            format!("({} + {}) * {} = {}, dar {} + {} * {} = {}", a, b, c, (a + b) * c, a, b, c, a + b * c)
        }
        6 => {
            let procent = alege(r, &[10i64, 20, 25, 50, 75]);
            let intreg = alege(r, &[20i64, 40, 60, 80, 100, 120, 200, 360, 480, 800]);
            if r.random() < 0.5 {
                format!("{}% din {} = {}", procent, intreg, procent * intreg / 100)
            } else {
                format!("{}% of {} is {}", procent, intreg, procent * intreg / 100)
            }
        }
        7 => {
            b = ri(r, 2, 19);
            format!("{} = {} * {} + {}; {} // {} = {}; {} % {} = {}", a, b, a / b, a % b, a, b, a / b, a, b, a % b)
        }
        8 => {
            a = ri(r, 0, 31);
            if r.random() < 0.5 { format!("{}² = {}", a, a * a) } else { format!("{} ** 2 == {}", a, a * a) }
        }
        9 => format!("x = {}\ny = {}\nprint(x + y)  # {}\nprint(x * 2)  # {}", a, b, a + b, a * 2),
        10 => {
            a = ri(r, 0, 499);
            if r.random() < 0.5 {
                format!("Dublul lui {} este {}. Jumătatea lui {} este {}.", a, a * 2, a * 2, a)
            } else {
                format!("Double {} is {}. Half of {} is {}.", a, a * 2, a * 2, a)
            }
        }
        11 => {
            a = ri(r, 1, 12);
            b = ri(r, 1, 12);
            if r.random() < 0.5 { format!("{} ori {} fac {}", a, b, a * b) } else { format!("{} times {} is {}", a, b, a * b) }
        }
        12 => format!("{} < {}, {} > {}, {} == {}, {} != {}, {} <= {}", a, a + b + 1, a + b + 1, a, a, a, a, a + c,
                      a.min(b), a.max(b)),
        13 => {
            let cate = ri(r, 3, 6);
            let valori: Vec<i64> = (0..cate).map(|_| ri(r, 0, 99)).collect();
            format!("sum({}) = {}; max = {}; min = {}; len = {}", lista(&valori), valori.iter().sum::<i64>(),
                    valori.iter().max().unwrap(), valori.iter().min().unwrap(), valori.len())
        }
        14 => {
            let (x, y) = (a.max(b), a.min(b));
            if r.random() < 0.5 {
                format!("Diferența dintre {} și {} este {}, iar suma lor este {}.", x, y, x - y, x + y)
            } else {
                format!("The difference between {} and {} is {}, and their sum is {}.", x, y, x - y, x + y)
            }
        }
        _ => format!("{} + {} = {} + {} = {}; {} + 0 = {}; {} * 1 = {}; {} * 0 = 0", a, b, b, a, a + b, a, a, a, a, a),
    }
}

fn date(r: &mut PyRandom) -> String {
    let zi = Zi::din_1900(ri(r, 0, 51_000));
    let fel = r.randrange(8);
    let lro = LUNI_RO[zi.luna as usize - 1];
    match fel {
        0 => format!("{} {} {} a fost într-o zi de {}.", zi.zi, lro, zi.an, ZILE_RO[zi.weekday()]),
        1 => format!("{} {}, {} was a {}.", LUNI_EN[zi.luna as usize - 1], zi.zi, zi.an, ZILE_EN[zi.weekday()]),
        2 => format!("{:02}.{:02}.{} = {} = {} {} {}", zi.zi, zi.luna, zi.an, zi.iso(), zi.zi, lro, zi.an),
        3 => {
            let peste = ri(r, 1, 60);
            let dupa = zi.plus(peste);
            format!("La {} zile după {} {} {} este {} {} {}.", peste, zi.zi, lro, zi.an, dupa.zi,
                    LUNI_RO[dupa.luna as usize - 1], dupa.an)
        }
        4 => {
            let an2 = zi.an + ri(r, 1, 80);
            if r.random() < 0.5 {
                format!("Din {} până în {} au trecut {} ani.", zi.an, an2, an2 - zi.an)
            } else {
                format!("From {} to {} is {} years.", zi.an, an2, an2 - zi.an)
            }
        }
        5 => {
            let (ore, minute, plus) = (ri(r, 0, 23), ri(r, 0, 59), ri(r, 1, 180));
            let total = (ore * 60 + minute + plus).rem_euclid(24 * 60);
            format!("{:02}:{:02} + {} min = {:02}:{:02}", ore, minute, plus, total / 60, total % 60)
        }
        6 => {
            let luna = ri(r, 1, 12);
            let zile = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][luna as usize - 1];
            format!("Luna {} este luna {} din an și are {} zile{}", LUNI_RO[luna as usize - 1], luna, zile,
                    if luna == 2 { " (29 în anii bisecți)." } else { "." })
        }
        _ => {
            let varsta = ri(r, 1, 99);
            if r.random() < 0.5 {
                let nume = alege(r, &NUME);
                format!("{} s-a născut în {}. În {} avea {} ani.", nume, zi.an, zi.an + varsta, varsta)
            } else {
                let nume = alege(r, &NUME);
                format!("{} was born in {}. In {} they were {} years old.", nume, zi.an, zi.an + varsta, varsta)
            }
        }
    }
}

fn preturi(r: &mut PyRandom) -> String {
    let lei = ri(r, 1, 199);
    let bani = alege(r, &[0i64, 0, 50, 99, 25, 75, 10]);
    let bucati = ri(r, 2, 12);
    let (en, ro) = alege(r, &PRODUSE);
    let fel = r.randrange(6);
    let total_bani = (lei * 100 + bani) * bucati;
    match fel {
        0 => format!("{} costă {},{:02} lei. {} bucăți costă {},{:02} lei.", capitalize(ro), lei, bani, bucati,
                     total_bani / 100, total_bani % 100),
        1 => format!("{} costs ${}.{:02}. {} of them cost ${}.{:02}.", capitalize(en), lei, bani, bucati,
                     total_bani / 100, total_bani % 100),
        2 => {
            let platit = (lei / 50 + 1) * 50;
            format!("Am plătit cu {} lei pentru ceva de {} lei și am primit rest {} lei.", platit, lei, platit - lei)
        }
        3 => {
            let reducere = alege(r, &[10i64, 20, 25, 50]);
            let pret = alege(r, &[20i64, 40, 60, 80, 100, 120, 200, 400]);
            format!("Preț: {} lei. Reducere {}%: {} lei. Preț nou: {} lei.", pret, reducere, pret * reducere / 100,
                    pret - pret * reducere / 100)
        }
        4 => {
            let (a, b, c) = (ri(r, 1, 99), ri(r, 1, 99), ri(r, 1, 99));
            format!("{} lei + {} lei + {} lei = {} lei; {} € + {} € = {} €; {} RON", a, b, c, a + b + c, a, b, a + b, a)
        }
        _ => {
            let nume = alege(r, &NUME);
            let ch = lei.min(bucati * 3);
            format!("{} are {} lei și cheltuiește {} lei. Îi rămân {} lei.", nume, lei, ch, lei - ch)
        }
    }
}

fn masuri(r: &mut PyRandom) -> String {
    let (a, b) = (ri(r, 1, 999), ri(r, 1, 99));
    let fel = r.randrange(9);
    match fel {
        0 => format!("{} km = {} m; {} m = {} cm; {} cm = {} mm", a, mii_ro(a * 1000), b, b * 100, b, b * 10),
        1 => format!("{} kg = {} g; {} kg {} g = {} g", a, mii_ro(a * 1000), b, a, mii_ro(b * 1000 + a)),
        2 => format!("{} l = {} ml; {} ml = {},{:02} l", b, mii_ro(b * 1000), a * 10, a / 100, a % 100),
        3 => format!("{} ore = {} minute = {} secunde; {} minute = {} h {} min", b, b * 60, mii_ro(b * 3600), a, a / 60,
                     a % 60),
        4 => format!("{} hours = {} minutes; {} minutes = {} h {} min; {} weeks = {} days", b, b * 60, a, a / 60, a % 60,
                     b, b * 7),
        5 => {
            let (lat, lung) = (ri(r, 1, 60), ri(r, 1, 60));
            if r.random() < 0.5 {
                format!("Un dreptunghi de {} m pe {} m are aria {} m² și perimetrul {} m.", lat, lung, lat * lung,
                        2 * (lat + lung))
            } else {
                format!("A {} m by {} m rectangle has an area of {} m² and a perimeter of {} m.", lat, lung, lat * lung,
                        2 * (lat + lung))
            }
        }
        6 => {
            let viteza = alege(r, &[4i64, 5, 12, 20, 50, 60, 80, 90, 100, 120]);
            let ore = ri(r, 1, 9);
            if r.random() < 0.5 {
                format!("Cu {} km/h, în {} ore se parcurg {} km.", viteza, ore, viteza * ore)
            } else {
                format!("At {} km/h, you travel {} km in {} hours.", viteza, viteza * ore, ore)
            }
        }
        7 => {
            let (t1, t2) = (ri(r, -20, 35), ri(r, -20, 35));
            format!("Dimineața erau {} °C, iar la prânz {} °C: o diferență de {} grade.", t1, t2, (t2 - t1).abs())
        }
        _ => format!("{} cm = {} m {} cm; {} g; {} t = {} kg", a, a / 100, a % 100, a, b, mii_ro(b * 1000)),
    }
}

fn ordine(r: &mut PyRandom) -> String {
    let fel = r.randrange(9);
    let k = ri(r, 4, 8) as u64;
    let valori: Vec<i64> = r.sample(1000, k).expect("k ≤ 1000").into_iter().map(|x| x as i64).collect();
    match fel {
        0 => {
            let mut s = valori.clone();
            s.sort();
            format!("{} sortat crescător: {}", lista(&valori), lista(&s))
        }
        1 => {
            let mut s = valori.clone();
            s.sort();
            s.reverse();
            format!("sorted({}, reverse=True) == {}", lista(&valori), lista(&s))
        }
        2 => format!("Cel mai mare dintre {} este {}, iar cel mai mic este {}.", uneste(&valori, ", "),
                     valori.iter().max().unwrap(), valori.iter().min().unwrap()),
        3 => {
            let (start, pas) = (ri(r, 0, 200), ri(r, 1, 25));
            let cate = ri(r, 5, 10);
            let sir: Vec<i64> = (0..cate).map(|k| start + pas * k).collect();
            format!("{}, ... (din {} în {}); urmează {}", uneste(&sir, ", "), pas, pas, sir[sir.len() - 1] + pas)
        }
        4 => {
            let n = ri(r, 1, 998);
            if r.random() < 0.5 {
                format!("Înainte de {} vine {}, iar după {} vine {}.", n, n - 1, n, n + 1)
            } else {
                format!("{} comes before {}, and {} comes after {}.", n - 1, n, n + 1, n)
            }
        }
        5 => {
            let copii: Vec<&str> = r.sample(NUME.len() as u64, 4).expect("4 ≤ 14").into_iter()
                .map(|j| NUME[j as usize]).collect();
            let parti: Vec<String> = copii.iter().enumerate().map(|(k, nume)| format!("{} {}", ORDINALE_RO[k], nume))
                .collect();
            format!("La cursă: {}. {} a fost pe locul 1, iar {} pe locul 4.", parti.join(", "), copii[0], copii[3])
        }
        6 => {
            let n = ri(r, 1, 130);
            format!("{}, {}, {}; the {} comes before the {}", ordinal_en(n), ordinal_en(n + 1), ordinal_en(n + 2),
                    ordinal_en(n), ordinal_en(n + 1))
        }
        7 => {
            let n = ri(r, 0, 999);
            let par = n % 2 == 0;
            if r.random() < 0.5 {
                format!("{} este un număr {}; {} este {}.", n, if par { "par" } else { "impar" }, n + 1,
                        if !par { "par" } else { "impar" })
            } else {
                format!("{} is {}; {} is {}.", n, if par { "even" } else { "odd" }, n + 1, if !par { "even" } else { "odd" })
            }
        }
        _ => {
            let start = ri(r, 1, 990);
            let cate = ri(r, 5, 12);
            let v: Vec<i64> = (start..start + cate).collect();
            uneste(&v, " ")
        }
    }
}

fn propozitii(r: &mut PyRandom) -> String {
    let (mut a, mut b) = (ri(r, 2, 999), ri(r, 2, 999));
    let (en, ro) = alege(r, &LUCRURI);
    let nume = alege(r, &NUME);
    let fel = r.randrange(12);
    match fel {
        0 => format!("{} = {} = {}", a, in_litere_ro(a as u32), in_litere_en(a as u32)),
        1 => format!("{} se scrie {}. {} is written {}.", capitalize(&in_litere_ro(a as u32)), a,
                     capitalize(&in_litere_en(b as u32)), b),
        2 => format!("{} are {} și mai primește {}. Acum are {}.", nume, cu_de(a, ro), cu_de(b, ro), cu_de(a + b, ro)),
        3 => format!("{} has {} {} and gets {} more. Now {} has {} {}.", nume, a, en, b, nume, a + b, en),
        4 => {
            let (x, y) = (a.max(b) + 2, a.min(b));
            a = x;
            b = y;
            format!("Erau {}. Au dispărut {}. Au rămas {}.", cu_de(a, ro), cu_de(b, ro), cu_de(a - b, ro))
        }
        5 => {
            let (randuri, pe_rand) = (ri(r, 2, 30), ri(r, 2, 30));
            if r.random() < 0.5 {
                format!("Sunt {} cu câte {}: în total {}.", cu_de(randuri, "rânduri"), cu_de(pe_rand, ro),
                        cu_de(randuri * pe_rand, ro))
            } else {
                format!("There are {} rows of {} {}: {} {} in all.", randuri, pe_rand, en, randuri * pe_rand, en)
            }
        }
        6 => {
            let mare = ri(r, 1000, 99_999_999);
            format!("Orașul are {} locuitori. The city has {} people. Fără separatori: {}.", mii_ro(mare), cu_virgule(mare),
                    mare)
        }
        7 => {
            let (etaj, etaje) = (ri(r, 1, 40), ri(r, 41, 120));
            format!("Blocul are {}. {} stă la etajul {}, cu {} etaje sub ultimul.", cu_de(etaje, "etaje"), nume, etaj,
                    etaje - etaj)
        }
        8 => {
            let (pagini, citite) = (ri(r, 50, 900), ri(r, 1, 49));
            format!("Cartea are {}. După {} citite, mai rămân {}.", cu_de(pagini, "pagini"), cu_de(citite, "pagini"),
                    cu_de(pagini - citite, "pagini"))
        }
        9 => {
            let (copii, fiecare) = (ri(r, 2, 12), ri(r, 1, 20));
            if r.random() < 0.5 {
                format!("{} se împart la {} copii: fiecare primește {}.", capitalize(&cu_de(copii * fiecare, ro)), copii,
                        fiecare)
            } else {
                format!("{} {} are shared by {} children: each one gets {}.", copii * fiecare, en, copii, fiecare)
            }
        }
        10 => {
            let cifre: Vec<String> = a.to_string().chars().map(|c| c.to_string()).collect();
            let suma: u32 = a.to_string().chars().map(|c| c.to_digit(10).unwrap()).sum();
            format!("Numărul {} are cifrele {}; suma cifrelor este {}.", a, cifre.join(", "), suma)
        }
        _ => format!("{} rotunjit la zeci este {}; la sute este {}.", a, (a + 5) / 10 * 10, (a + 50) / 100 * 100),
    }
}

// --- textul întreg ------------------------------------------------------------------------------------------------

/// Generatorul de bucăți al lui `text_numere`: fiecare apel dă următoarea bucată (rândurile + `\n<|endoftext|>\n`).
pub struct Numere {
    r: PyRandom,
    cumulate: [f64; 6],
}

impl Numere {
    /// `random.Random(samanta)` și sumele cumulate ale greutăților (de la stânga, ca `itertools.accumulate`).
    pub fn new(samanta: i128) -> Self {
        let mut cumulate = [0.0f64; 6];
        let mut s = 0.0f64;
        for (i, g) in GREUTATI.iter().enumerate() {
            s = if i == 0 { *g } else { s + *g };
            cumulate[i] = s;
        }
        Numere { r: PyRandom::new(samanta), cumulate }
    }

    pub fn bucata(&mut self) -> String {
        let cate = ri(&mut self.r, 6, 30);
        let mut randuri: Vec<String> = Vec::with_capacity(cate as usize);
        for _ in 0..cate {
            let fel = self.r.choices_unu(&self.cumulate);
            let r = &mut self.r;
            randuri.push(match fel {
                0 => calcule(r),
                1 => date(r),
                2 => preturi(r),
                3 => masuri(r),
                4 => ordine(r),
                _ => propozitii(r),
            });
        }
        let mut b = randuri.join("\n");
        b.push('\n');
        b.push_str(SEPARATOR);
        b.push('\n');
        b
    }
}

/// `text_numere(octeti, samanta)`: bucăți până ce textul are cel puțin `octeti` octeți UTF-8.
pub fn text_numere(octeti: u64, samanta: i128) -> String {
    let mut g = Numere::new(samanta);
    let mut out = String::new();
    while (out.len() as u64) < octeti {
        let b = g.bucata();
        out.push_str(&b);
    }
    out
}
