//! P6-TUF-89 step 6: spreadsheets on Cyber Universe OS with crates from crates.io, unchanged, over the real `std`.
//!
//! - `calc-std` (no arguments): reads `/disk/foi/strain.xlsx` and `/disk/foi/strain.ods` (written on the host by
//!   tools/calc-std-fisiere.py, not by any crate used here) with `calamine`; writes `/disk/calc-std.xlsx` with
//!   `rust_xlsxwriter`; reads it back with `calamine` in the same process.
//! - `calc-std verifica <path>`: another process reads the written file again.
//!
//! Every check prints one line; any failure ends the program with code 1 and says which value was wrong.
//! tools/after-calc-std.sh then reads the written file on the host too.

use calamine::{Data, Range, Reader, open_workbook_auto};
use rust_xlsxwriter::{Format, Formula, Workbook};
use std::process::ExitCode;

/// getrandom's "custom" backend (zip asks for it): random bytes from the kernel (SYS_RANDOM, at most 4096 per call).
#[unsafe(no_mangle)]
unsafe extern "Rust" fn __getrandom_v03_custom(dest: *mut u8, len: usize) -> Result<(), getrandom::Error> {
    let mut done = 0;
    while done < len {
        let part = (len - done).min(4096);
        let r: i64;
        // SAFETY: SYS_RANDOM (32) fills `part` bytes of the buffer getrandom owns for this call.
        unsafe {
            std::arch::asm!("syscall", inlateout("rax") 32i64 => r, in("rdi") dest.add(done), in("rsi") part as u64,
                            in("rdx") 0u64, lateout("rcx") _, lateout("r11") _, options(nostack));
        }
        if r < 0 {
            return Err(getrandom::Error::UNSUPPORTED);
        }
        done += part;
    }
    Ok(())
}

const FOREIGN: [&str; 2] = ["/disk/foi/strain.xlsx", "/disk/foi/strain.ods"];
const OURS: &str = "/disk/calc-std.xlsx";
/// 2025-12-09 as a spreadsheet serial day (days since 1899-12-30).
const DAY: f64 = 46000.0;

struct Checks {
    passed: usize,
}

impl Checks {
    fn ok(&mut self, what: &str, good: bool, seen: &dyn std::fmt::Debug) -> Result<(), String> {
        if good {
            self.passed += 1;
            println!("calc-std: {what} ok");
            Ok(())
        } else {
            Err(format!("{what}: am gasit {seen:?}"))
        }
    }
}

fn cell<'a>(r: &'a Range<Data>, row: u32, col: u32) -> &'a Data {
    // Ranges start where the first used cell is; the files here all start at A1.
    r.get_value((row, col)).unwrap_or(&Data::Empty)
}

fn number(d: &Data) -> Option<f64> {
    match d {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        _ => None,
    }
}

/// A date cell: an xlsx keeps the serial day with a date format, an ods the ISO text.
fn is_day(d: &Data) -> bool {
    match d {
        Data::DateTime(t) => t.is_datetime() && t.as_f64() == DAY,
        Data::DateTimeIso(s) => s.starts_with("2025-12-09"),
        _ => false,
    }
}

/// The values every file here holds (the module comment of tools/calc-std-fisiere.py lists them).
fn check_book(c: &mut Checks, path: &str) -> Result<(), String> {
    let mut book = open_workbook_auto(path).map_err(|e| format!("{path}: nu se deschide: {e}"))?;
    let names = book.sheet_names();
    c.ok(&format!("{path}: foile"), names == ["Facturi", "Note"], &names)?;
    let r = book.worksheet_range("Facturi").map_err(|e| format!("{path}: Facturi: {e}"))?;
    c.ok(&format!("{path}: marimea"), r.get_size() == (3, 4), &r.get_size())?;
    let head: Vec<String> = (0..4).map(|i| cell(&r, 0, i).to_string()).collect();
    c.ok(&format!("{path}: capul de tabel"), head == ["Client", "Sumă", "Plătit", "Data"], &head)?;
    let a2 = cell(&r, 1, 0);
    c.ok(&format!("{path}: text cu diacritice"), *a2 == Data::String("Țesătoria Șerban".into()), a2)?;
    let b2 = cell(&r, 1, 1);
    c.ok(&format!("{path}: numarul"), number(b2) == Some(1234.5), b2)?;
    let c2 = cell(&r, 1, 2);
    c.ok(&format!("{path}: adevarat / fals"), *c2 == Data::Bool(true), c2)?;
    let d2 = cell(&r, 1, 3);
    c.ok(&format!("{path}: data"), is_day(d2), d2)?;
    let a3 = cell(&r, 2, 0);
    c.ok(&format!("{path}: al doilea text"), *a3 == Data::String("Ăla și ăla".into()), a3)?;
    let b3 = cell(&r, 2, 1);
    c.ok(&format!("{path}: rezultatul formulei"), number(b3) == Some(2469.0), b3)?;
    let f = book.worksheet_formula("Facturi").map_err(|e| format!("{path}: formulele: {e}"))?;
    let b3f = f.get_value((2, 1)).cloned().unwrap_or_default();
    // An xlsx keeps `B2*2`, an ods `of:=[.B2]*2`: both name B2.
    c.ok(&format!("{path}: formula"), b3f.contains("B2") && b3f.contains("*2"), &b3f)?;
    let n = book.worksheet_range("Note").map_err(|e| format!("{path}: Note: {e}"))?;
    let a1 = cell(&n, 0, 0);
    c.ok(&format!("{path}: a doua foaie"), number(a1) == Some(42.0), a1)?;
    Ok(())
}

fn write_book() -> Result<(), String> {
    let e = |e: rust_xlsxwriter::XlsxError| format!("{OURS}: scrierea: {e}");
    let mut book = Workbook::new();
    let date = Format::new().set_num_format("dd.mm.yyyy");
    let s = book.add_worksheet();
    s.set_name("Facturi").map_err(e)?;
    for (i, h) in ["Client", "Sumă", "Plătit", "Data"].iter().enumerate() {
        s.write_string(0, i as u16, *h).map_err(e)?;
    }
    s.write_string(1, 0, "Țesătoria Șerban").map_err(e)?;
    s.write_number(1, 1, 1234.5).map_err(e)?;
    s.write_boolean(1, 2, true).map_err(e)?;
    s.write_number_with_format(1, 3, DAY, &date).map_err(e)?;
    s.write_string(2, 0, "Ăla și ăla").map_err(e)?;
    s.write_formula(2, 1, Formula::new("=B2*2").set_result("2469")).map_err(e)?;
    let n = book.add_worksheet();
    n.set_name("Note").map_err(e)?;
    n.write_number(0, 0, 42).map_err(e)?;
    book.save(OURS).map_err(e)?;
    if let Ok(f) = std::fs::File::open("/disk") {
        let _ = f.sync_all();
    }
    println!("calc-std: foaie scrisa in {OURS}");
    Ok(())
}

fn run(args: &[String]) -> Result<usize, String> {
    let mut c = Checks { passed: 0 };
    match args {
        [] => {
            for p in FOREIGN {
                check_book(&mut c, p)?;
            }
            println!("calc-std: foile facute pe calculator citite in OS");
            write_book()?;
            check_book(&mut c, OURS)?;
            println!("calc-std: foaia scrisa in OS recitita");
        }
        [v, path] if v == "verifica" => {
            check_book(&mut c, path)?;
            println!("calc-std: foaia recitita de alt program");
        }
        _ => return Err("folosire: calc-std [verifica <fisier>]".into()),
    }
    Ok(c.passed)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(n) => {
            println!("calc-std: {n} verificari trecute");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("calc-std: GRESIT: {e}");
            ExitCode::FAILURE
        }
    }
}
