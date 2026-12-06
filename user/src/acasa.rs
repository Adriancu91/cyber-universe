//! P6-TUF-81 (coada #80 = U9): "home", the one place your files live, as the kernel decided it at boot and wrote it in
//! `/etc/acasa.txt` (kernel/src/acasa.rs): the stick, else the own disk with `cyber.rw`, else memory (`/acasa`).
//! Also whether the guest mode is on (then nothing is saved anywhere but memory, and nothing is sent).

/// The file the kernel writes at boot.
pub const FILE: &str = "/etc/acasa.txt";

/// Reads `FILE` into `buf`; empty text when it is missing (an older kernel).
fn text(buf: &mut [u8]) -> &str {
    let fd = crate::open(FILE);
    if fd < 0 {
        return "";
    }
    let n = crate::read(fd, buf).max(0) as usize;
    crate::close(fd);
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

/// The value of `key` in `FILE`, copied into `out` (at most its length); the number of bytes copied.
fn value(key: &str, out: &mut [u8]) -> usize {
    let mut buf = [0u8; 512];
    let t = text(&mut buf);
    let v = t.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()).unwrap_or("");
    let n = v.len().min(out.len());
    out[..n].copy_from_slice(&v.as_bytes()[..n]);
    n
}

/// Home: `/usb`, `/disk` or `/acasa`, written into `out` (64 bytes are enough); `/disk` when the kernel wrote
/// nothing (as before P6-TUF-81).
pub fn root(out: &mut [u8]) -> &str {
    let n = value("radacina", out);
    if n > 0 && out[0] == b'/' {
        if let Ok(s) = core::str::from_utf8(&out[..n]) {
            return s;
        }
    }
    "/disk"
}

/// Whether the guest mode is on.
pub fn guest() -> bool {
    let mut out = [0u8; 4];
    let n = value("musafir", &mut out);
    &out[..n] == b"da"
}
