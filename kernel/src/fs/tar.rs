//! Reader for `tar` archives in the POSIX ustar format (the initrd). Written from the ustar header
//! description in POSIX (IEEE Std 1003.1, `pax` utility, "ustar Interchange Format").

/// One entry of the archive.
pub struct Entry<'a> {
    /// Full name (prefix + name), without a leading `./` or `/`.
    pub name: alloc::string::String,
    pub is_dir: bool,
    pub data: &'a [u8],
}

fn octal(field: &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for &b in field {
        match b {
            b'0'..=b'7' => v = v.checked_mul(8)?.checked_add((b - b'0') as u64)?,
            b' ' | 0 => {}
            _ => return None,
        }
    }
    Some(v)
}

fn text(field: &[u8]) -> &str {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    core::str::from_utf8(&field[..end]).unwrap_or("")
}

/// Calls `f` for every regular file and directory of `archive`. Stops at the end marker; returns an
/// error message for a damaged archive. Other entry types (links, devices) are skipped.
pub fn for_each<'a>(archive: &'a [u8], mut f: impl FnMut(Entry<'a>)) -> Result<usize, &'static str> {
    let mut pos = 0;
    let mut count = 0;
    while pos + 512 <= archive.len() {
        let h = &archive[pos..pos + 512];
        if h.iter().all(|&b| b == 0) {
            return Ok(count); // end of archive
        }
        if &h[257..262] != b"ustar" {
            return Err("arhiva nu e in format ustar");
        }
        let stored = octal(&h[148..156]).ok_or("suma de control ilizibila")?;
        let sum: u64 = h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { b' ' as u64 } else { b as u64 }).sum();
        if sum != stored {
            return Err("suma de control gresita");
        }
        let size = octal(&h[124..136]).ok_or("marime ilizibila")? as usize;
        let data_start = pos + 512;
        let data_end = data_start.checked_add(size).filter(|&e| e <= archive.len()).ok_or("fisier trunchiat")?;
        let (prefix, name) = (text(&h[345..500]), text(&h[0..100]));
        let mut full = alloc::string::String::new();
        if !prefix.is_empty() {
            full.push_str(prefix);
            full.push('/');
        }
        full.push_str(name);
        let trimmed = full.trim_start_matches("./").trim_start_matches('/').trim_end_matches('/');
        let kind = h[156];
        if !trimmed.is_empty() && (kind == b'0' || kind == 0 || kind == b'5') {
            f(Entry { name: alloc::string::String::from(trimmed), is_dir: kind == b'5', data: &archive[data_start..data_end] });
            count += 1;
        }
        pos = data_start + size.div_ceil(512) * 512;
    }
    Ok(count)
}

// ---------- P6-TUF-41 (coada #39): writing, and reading piece by piece (the backups) ----------

/// The two zero blocks that end an archive.
pub const END: [u8; 1024] = [0; 1024];

/// Zero bytes after `size` bytes of data, up to the next 512-byte block.
pub fn padding(size: u64) -> usize {
    ((512 - size % 512) % 512) as usize
}

fn put_octal(field: &mut [u8], v: u64) {
    // digits, then NUL: as many digits as the field minus one
    let n = field.len() - 1;
    let mut x = v;
    for i in (0..n).rev() {
        field[i] = b'0' + (x & 7) as u8;
        x >>= 3;
    }
    field[n] = 0;
}

/// The header block of a regular file `name` (relative, `/` between folders) of `size` bytes. Names longer than 100
/// bytes are split into prefix (up to 155) and name (up to 100) at a `/`; longer ones are refused.
pub fn header(name: &str, size: u64, mtime: u64) -> Result<[u8; 512], &'static str> {
    let b = name.as_bytes();
    if b.is_empty() || b[0] == b'/' {
        return Err("nume gol sau absolut");
    }
    if size >= 1 << 33 {
        return Err("fisier de peste 8 GiB");
    }
    let (prefix, base) = if b.len() <= 100 {
        (&b[..0], b)
    } else {
        let cut = (0..b.len())
            .rev()
            .find(|&i| b[i] == b'/' && i <= 155 && b.len() - i - 1 <= 100 && b.len() - i - 1 > 0)
            .ok_or("nume prea lung pentru ustar (155 + 100 octeti)")?;
        (&b[..cut], &b[cut + 1..])
    };
    let mut h = [0u8; 512];
    h[..base.len()].copy_from_slice(base);
    h[100..108].copy_from_slice(b"0000644\0");
    h[108..116].copy_from_slice(b"0000000\0");
    h[116..124].copy_from_slice(b"0000000\0");
    put_octal(&mut h[124..136], size);
    put_octal(&mut h[136..148], mtime);
    h[156] = b'0';
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[345..345 + prefix.len()].copy_from_slice(prefix);
    h[148..156].copy_from_slice(b"        ");
    let sum: u64 = h.iter().map(|&x| x as u64).sum();
    put_octal(&mut h[148..155], sum);
    h[155] = b' ';
    Ok(h)
}

/// What `Scan` finds, in order: a file starts, pieces of its data, it ends; the archive ends.
pub enum Item<'a> {
    File { name: alloc::string::String, size: u64 },
    Data(&'a [u8]),
    FileEnd,
    End,
}

enum State {
    Header,
    /// bytes of data left, whether they are a file's (else skipped), the padding after them
    Data(u64, bool, usize),
    Pad(usize),
    End,
}

/// Reads an archive given in pieces of any size (the backups are decrypted 256 KiB at a time, never held whole).
/// Folders and other entry types are skipped; a damaged header is an error.
pub struct Scan {
    pending: alloc::vec::Vec<u8>,
    state: State,
}

impl Default for Scan {
    fn default() -> Self {
        Scan { pending: alloc::vec::Vec::new(), state: State::Header }
    }
}

impl Scan {
    /// Whether the end marker was seen.
    pub fn ended(&self) -> bool {
        matches!(self.state, State::End)
    }

    pub fn feed(&mut self, data: &[u8], f: &mut dyn FnMut(Item) -> Result<(), alloc::string::String>) -> Result<(), alloc::string::String> {
        use alloc::string::String;
        self.pending.extend_from_slice(data);
        let mut i = 0;
        let buf = core::mem::take(&mut self.pending);
        let r = (|| -> Result<(), String> {
            loop {
                match self.state {
                    State::End => {
                        i = buf.len();
                        return Ok(());
                    }
                    State::Header => {
                        if buf.len() - i < 512 {
                            return Ok(());
                        }
                        let h = &buf[i..i + 512];
                        i += 512;
                        if h.iter().all(|&b| b == 0) {
                            self.state = State::End;
                            f(Item::End)?;
                            continue;
                        }
                        if &h[257..262] != b"ustar" {
                            return Err(String::from("arhiva nu e in format ustar"));
                        }
                        let stored = octal(&h[148..156]).ok_or("suma de control ilizibila")?;
                        let sum: u64 = h.iter().enumerate().map(|(k, &b)| if (148..156).contains(&k) { b' ' as u64 } else { b as u64 }).sum();
                        if sum != stored {
                            return Err(String::from("suma de control gresita"));
                        }
                        let size = octal(&h[124..136]).ok_or("marime ilizibila")?;
                        let (prefix, name) = (text(&h[345..500]), text(&h[0..100]));
                        let full = if prefix.is_empty() { String::from(name) } else { alloc::format!("{}/{}", prefix, name) };
                        let kind = h[156];
                        let file = kind == b'0' || kind == 0;
                        if file {
                            f(Item::File { name: full, size })?;
                        }
                        if size == 0 {
                            if file {
                                f(Item::FileEnd)?;
                            }
                            self.state = State::Header;
                        } else {
                            self.state = State::Data(size, file, padding(size));
                        }
                    }
                    State::Data(left, wanted, pad) => {
                        if i == buf.len() {
                            return Ok(());
                        }
                        let n = (left.min((buf.len() - i) as u64)) as usize;
                        if wanted {
                            f(Item::Data(&buf[i..i + n]))?;
                        }
                        i += n;
                        let left = left - n as u64;
                        if left == 0 {
                            if wanted {
                                f(Item::FileEnd)?;
                            }
                            self.state = State::Pad(pad);
                        } else {
                            self.state = State::Data(left, wanted, pad);
                        }
                    }
                    State::Pad(n) => {
                        let take = n.min(buf.len() - i);
                        i += take;
                        if take < n {
                            self.state = State::Pad(n - take);
                            return Ok(());
                        }
                        self.state = State::Header;
                    }
                }
            }
        })();
        self.pending = buf[i.min(buf.len())..].to_vec();
        r
    }
}
