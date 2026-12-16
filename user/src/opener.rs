//! P6-TUF-32: which program opens a file, by its extension (the search window and Files use it).

/// (extensions, program) in order; files with another extension open in the text editor.
const APPS: [(&[&str], &str); 9] = [
    (&["png", "jpg", "jpeg", "bmp"], "/bin/imagini"),
    (&["pdf"], "/bin/pdf"),
    (&["wav", "flac", "ogg"], "/bin/player"),
    (&["avi"], "/bin/video"),
    (&["zip", "tar", "gz", "tgz"], "/bin/arhive"),
    (&["cum"], "/bin/modules"),
    // P6-TUF-52: tables.
    (&["csv", "tsv"], "/bin/tabele"),
    // P6-TUF-96: PowerPoint presentations.
    (&["pptx"], "/bin/diapozitive"),
    // P6-TUF-98: saved e-mail messages.
    (&["eml"], "/bin/email"),
];

/// The program that opens `path` (`/bin/editor` for text and anything unknown).
pub fn app_for(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((_, ext)) = name.rsplit_once('.') else { return "/bin/editor" };
    APPS.iter().find(|(exts, _)| exts.iter().any(|e| e.eq_ignore_ascii_case(ext))).map_or("/bin/editor", |(_, app)| app)
}
