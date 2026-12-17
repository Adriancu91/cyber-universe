//! Text helpers for programs without a heap.

/// A line of text built without a heap.
pub struct Line {
    buf: [u8; 128],
    len: usize,
}

impl Line {
    pub fn new() -> Line {
        Line { buf: [0; 128], len: 0 }
    }
    pub fn push(&mut self, s: &str) -> &mut Line {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        self
    }
    pub fn num(&mut self, mut v: u64) -> &mut Line {
        let mut digits = [0u8; 20];
        let mut i = digits.len();
        loop {
            i -= 1;
            digits[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.push(core::str::from_utf8(&digits[i..]).unwrap_or("?"))
    }
    /// Spaces up to column `col`.
    pub fn pad(&mut self, col: usize) -> &mut Line {
        while self.len < col && self.len < self.buf.len() {
            self.buf[self.len] = b' ';
            self.len += 1;
        }
        self
    }
    pub fn as_str(&self) -> &str {
        // P6-517: `push` may cut a letter with diacritics in two at the end; the rest of the line stays.
        match core::str::from_utf8(&self.buf[..self.len]) {
            Ok(s) => s,
            Err(e) => core::str::from_utf8(&self.buf[..e.valid_up_to()]).unwrap_or(""),
        }
    }
}

/// P6-TUF-49 (coada #47): a key that is text to type: not a control key (Enter, Backspace, Esc...) and not one of the
/// arrow / Home / End keys (`gfx::KEY_*`, private-use characters). Letters with diacritics (ă â î ș ț) are text.
pub fn typed(c: char) -> bool {
    !c.is_control() && !('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// P6-TUF-49: lower case without diacritics, for searches: "Setări", "setari" and "SETĂRI" all give "setari", so the
/// typed text finds the same with or without diacritics (the old cedilla forms ş ţ too).
pub fn fold_char(c: char) -> char {
    match c {
        'ă' | 'â' | 'Ă' | 'Â' | 'á' | 'à' | 'ä' | 'Á' | 'À' | 'Ä' => 'a',
        'î' | 'Î' | 'í' | 'Í' => 'i',
        'ș' | 'ş' | 'Ș' | 'Ş' => 's',
        'ț' | 'ţ' | 'Ț' | 'Ţ' => 't',
        'é' | 'è' | 'ë' | 'É' => 'e',
        'ó' | 'ö' | 'Ó' | 'Ö' => 'o',
        'ú' | 'ü' | 'Ú' | 'Ü' => 'u',
        c => c.to_ascii_lowercase(),
    }
}

