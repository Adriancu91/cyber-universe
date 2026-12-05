//! Pictures from files, shared by the image viewer (`imagini`) and the slideshow (`prezentare`, P6-TUF-57): which
//! names are pictures, reading a file whole, decoding PNG / JPEG / BMP and the pictures of a folder in name order.
//! Included with `#[path]` next to `png.rs`, `jpeg.rs` and `bmp.rs` (the binary's modules `png`, `jpeg`, `bmp`).

use crate::png::Picture;
use crate::{bmp, jpeg, png};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::{close, error_text, open, read};

/// The largest file read (bytes).
pub const MAX_FILE: usize = 32 * 1024 * 1024;

/// Whether the name looks like a picture these programs open.
pub fn is_picture_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".bmp"].iter().any(|e| lower.ends_with(e))
}

pub fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{}: fisier prea mare ({} octeti)", path, size));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut data = alloc::vec![0u8; size as usize];
    let mut at = 0;
    while at < data.len() {
        let n = read(fd, &mut data[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    close(fd);
    data.truncate(at);
    Ok(data)
}

pub fn decode(data: &[u8]) -> Result<Picture, String> {
    if png::is_png(data) {
        png::decode(data)
    } else if jpeg::is_jpeg(data) {
        jpeg::decode(data)
    } else if bmp::is_bmp(data) {
        bmp::decode(data)
    } else {
        Err(String::from("nu e o imagine PNG, JPEG sau BMP"))
    }
}

/// The pictures in `dir`, by name.
pub fn pictures_in(dir: &str) -> Vec<String> {
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let mut names: Vec<String> =
        String::from_utf8_lossy(&buf[..n as usize]).lines().filter(|l| !l.ends_with('/') && is_picture_name(l)).map(|l| l.to_string()).collect();
    names.sort();
    names
}
