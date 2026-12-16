//! P6-TUF-89 step 6b: PDF documents made on Cyber Universe OS by `typst` (crates.io, over the real `std`).
//!
//! `pdf-std [<source.typ> [<out.pdf>]]` (defaults: /disk/doc/factura.typ, /disk/pdf-std.pdf): the fonts come from
//! /fonts (the OS's own), the other files the document reads from the source's folder; the date is the OS clock's.
//! tools/after-pdf-std.sh then reads the PDF on Linux (pdfinfo, pdftotext).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

/// getrandom's "custom" backend (zip / ahash ask for it): random bytes from the kernel (SYS_RANDOM, at most 4096 per
/// call).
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

const FONTS: &str = "/fonts";
/// typst's evaluation and layout recurse deeply; the program's first thread has a small stack.
const STACK: usize = 32 << 20;

/// What typst asks of the outside: the main source, the files next to it, the fonts, today's date.
struct Desk {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    folder: PathBuf,
    main: FileId,
}

impl Desk {
    fn new(source: &Path) -> Result<Desk, String> {
        let mut fonts = Vec::new();
        let mut names: Vec<PathBuf> = std::fs::read_dir(FONTS)
            .map_err(|e| format!("{FONTS}: {e}"))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ttf") || x.eq_ignore_ascii_case("otf")))
            .collect();
        names.sort();
        for p in &names {
            let data = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            fonts.extend(Font::iter(Bytes::new(data)));
        }
        if fonts.is_empty() {
            return Err(format!("niciun font in {FONTS}"));
        }
        println!("pdf-std: {} fonturi din {FONTS}", fonts.len());
        let name = source.file_name().and_then(|n| n.to_str()).ok_or("sursa fara nume")?;
        let vpath = VirtualPath::new(format!("/{name}")).map_err(|e| format!("{name}: {e:?}"))?;
        Ok(Desk {
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            folder: source.parent().unwrap_or(Path::new("/")).to_path_buf(),
            main: RootedPath::new(VirtualRoot::Project, vpath).intern(),
        })
    }

    /// Files only from the source's folder (and below it): `..` never leaves it.
    fn read(&self, id: FileId) -> FileResult<Vec<u8>> {
        if !matches!(id.get().root(), VirtualRoot::Project) {
            return Err(FileError::AccessDenied);
        }
        let rel = id.get().vpath().get_without_slash();
        if rel.split('/').any(|part| part == "..") {
            return Err(FileError::AccessDenied);
        }
        let path = self.folder.join(rel);
        std::fs::read(&path).map_err(|_| FileError::NotFound(path))
    }
}

impl World for Desk {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        let text = String::from_utf8(self.read(id)?).map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Ok(Bytes::new(self.read(id)?))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        // The OS keeps local time; with an offset typst wants UTC + offset, which the OS does not know: refuse.
        if offset.is_some() {
            return None;
        }
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        let (y, m, d) = civil_date(secs / 86_400);
        Datetime::from_ymd(y, m, d)
    }
}

/// Days since 1970-01-01 -> (year, month, day), proleptic Gregorian. Counts whole 400-year eras (146 097 days), then
/// years in the era from a calendar that starts on 1 March, so the leap day is the era-year's last day.
fn civil_date(days: u64) -> (i32, u8, u8) {
    let z = days + 719_468; // days from 0000-03-01
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400) as i32 + i32::from(month <= 2);
    (year, month, day)
}

fn show(what: &str, d: &SourceDiagnostic) {
    let place = d.span.id().map(|id| id.get().vpath().get_without_slash().to_string()).unwrap_or_default();
    println!("pdf-std: {what}: {place}: {}", d.message);
    for h in &d.hints {
        println!("pdf-std:   indiciu: {}", h.v);
    }
}

fn make(source: &Path, out: &Path) -> Result<(), String> {
    let t = Instant::now();
    let desk = Desk::new(source)?;
    let warned = typst::compile::<PagedDocument>(&desk);
    for w in &warned.warnings {
        show("avertisment", w);
    }
    let doc = match warned.output {
        Ok(doc) => doc,
        Err(errors) => {
            for e in &errors {
                show("eroare", e);
            }
            return Err(format!("{}: {} erori", source.display(), errors.len()));
        }
    };
    println!("pdf-std: {} pagini asezate", doc.pages().len());
    let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|errors| {
        for e in &errors {
            show("eroare pdf", e);
        }
        format!("{}: PDF-ul nu s-a facut", out.display())
    })?;
    if !pdf.starts_with(b"%PDF-") || !pdf.trim_ascii_end().ends_with(b"%%EOF") {
        return Err("PDF-ul nu incepe cu %PDF- sau nu se termina cu %%EOF".into());
    }
    std::fs::write(out, &pdf).map_err(|e| format!("{}: {e}", out.display()))?;
    if let Some(dir) = out.parent().and_then(|d| std::fs::File::open(d).ok()) {
        let _ = dir.sync_all();
    }
    let back = std::fs::read(out).map_err(|e| format!("{}: recitire: {e}", out.display()))?;
    if back != pdf {
        return Err(format!("{}: recitit altfel decat scris", out.display()));
    }
    println!("pdf-std: PDF scris in {} ({} octeti, {} ms)", out.display(), pdf.len(), t.elapsed().as_millis());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let source = PathBuf::from(args.first().map_or("/disk/doc/factura.typ", |s| s.as_str()));
    let out = PathBuf::from(args.get(1).map_or("/disk/pdf-std.pdf", |s| s.as_str()));
    let worker = std::thread::Builder::new().name("typst".into()).stack_size(STACK).spawn(move || make(&source, &out));
    let result = match worker {
        Ok(h) => h.join().unwrap_or_else(|_| Err("firul typst a cazut".into())),
        Err(e) => Err(format!("firul typst nu porneste: {e}")),
    };
    match result {
        Ok(()) => {
            println!("pdf-std: document facut");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("pdf-std: GRESIT: {e}");
            ExitCode::FAILURE
        }
    }
}
