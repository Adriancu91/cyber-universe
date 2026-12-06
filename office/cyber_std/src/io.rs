//! `std::io` over the OS: errors carry a kind (and the OS error code when there is one); `Read` / `Write` / `Seek`
//! and the buffered helpers the K.G.B. code uses.
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum ErrorKind {
    NotFound,
    PermissionDenied,
    AlreadyExists,
    WouldBlock,
    NotADirectory,
    IsADirectory,
    DirectoryNotEmpty,
    ReadOnlyFilesystem,
    StorageFull,
    InvalidInput,
    InvalidData,
    TimedOut,
    WriteZero,
    Interrupted,
    Unsupported,
    UnexpectedEof,
    OutOfMemory,
    ConnectionRefused,
    ConnectionReset,
    BrokenPipe,
    FileTooLarge,
    CrossesDevices,
    Other,
}

impl ErrorKind {
    fn text(self) -> &'static str {
        match self {
            ErrorKind::NotFound => "entity not found",
            ErrorKind::PermissionDenied => "permission denied",
            ErrorKind::AlreadyExists => "entity already exists",
            ErrorKind::WouldBlock => "operation would block",
            ErrorKind::NotADirectory => "not a directory",
            ErrorKind::IsADirectory => "is a directory",
            ErrorKind::DirectoryNotEmpty => "directory not empty",
            ErrorKind::ReadOnlyFilesystem => "read-only filesystem or storage medium",
            ErrorKind::StorageFull => "no storage space",
            ErrorKind::InvalidInput => "invalid input parameter",
            ErrorKind::InvalidData => "invalid data",
            ErrorKind::TimedOut => "timed out",
            ErrorKind::WriteZero => "write zero",
            ErrorKind::Interrupted => "operation interrupted",
            ErrorKind::Unsupported => "unsupported",
            ErrorKind::UnexpectedEof => "unexpected end of file",
            ErrorKind::OutOfMemory => "out of memory",
            ErrorKind::ConnectionRefused => "connection refused",
            ErrorKind::ConnectionReset => "connection reset",
            ErrorKind::BrokenPipe => "broken pipe",
            ErrorKind::FileTooLarge => "file too large",
            ErrorKind::CrossesDevices => "cross-device link or rename",
            ErrorKind::Other => "other error",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

enum Repr {
    Os(i64),
    Simple(ErrorKind),
    Custom(ErrorKind, Box<dyn core::error::Error + Send + Sync>),
}

pub struct Error {
    repr: Repr,
}

impl Error {
    pub fn new<E: Into<Box<dyn core::error::Error + Send + Sync>>>(kind: ErrorKind, error: E) -> Error {
        Error { repr: Repr::Custom(kind, error.into()) }
    }
    pub fn other<E: Into<Box<dyn core::error::Error + Send + Sync>>>(error: E) -> Error {
        Self::new(ErrorKind::Other, error)
    }
    /// An error from a system call's negative result (`cyber_user::E_*`).
    pub fn from_raw_os_error(code: i32) -> Error {
        Error { repr: Repr::Os(code as i64) }
    }
    pub fn raw_os_error(&self) -> Option<i32> {
        match self.repr {
            Repr::Os(c) => Some(c as i32),
            _ => None,
        }
    }
    pub fn kind(&self) -> ErrorKind {
        match &self.repr {
            Repr::Os(c) => kind_of(*c),
            Repr::Simple(k) | Repr::Custom(k, _) => *k,
        }
    }
    pub fn get_ref(&self) -> Option<&(dyn core::error::Error + Send + Sync + 'static)> {
        match &self.repr {
            Repr::Custom(_, e) => Some(&**e),
            _ => None,
        }
    }
    /// The inner error as type `E`, if that is what it holds; otherwise the error back.
    pub fn downcast<E: core::error::Error + Send + Sync + 'static>(self) -> core::result::Result<E, Error> {
        match self.repr {
            Repr::Custom(k, e) => match e.downcast::<E>() {
                Ok(inner) => Ok(*inner),
                Err(e) => Err(Error { repr: Repr::Custom(k, e) }),
            },
            repr => Err(Error { repr }),
        }
    }
    pub fn into_inner(self) -> Option<Box<dyn core::error::Error + Send + Sync>> {
        match self.repr {
            Repr::Custom(_, e) => Some(e),
            _ => None,
        }
    }
}

/// The kind of a system call's error code.
fn kind_of(code: i64) -> ErrorKind {
    match code {
        -3 => ErrorKind::NotFound,
        -4 => ErrorKind::IsADirectory,
        -7 => ErrorKind::AlreadyExists,
        -8 => ErrorKind::ReadOnlyFilesystem,
        -9 => ErrorKind::DirectoryNotEmpty,
        -10 => ErrorKind::StorageFull,
        -17 => ErrorKind::TimedOut,
        -18 => ErrorKind::ConnectionRefused,
        -20 => ErrorKind::ConnectionReset,
        -22 => ErrorKind::OutOfMemory,
        -24 => ErrorKind::PermissionDenied,
        -1 => ErrorKind::InvalidInput,
        _ => ErrorKind::Other,
    }
}

/// A system call result: negative = the error, else the value.
pub(crate) fn check(r: i64) -> Result<u64> {
    if r < 0 { Err(Error::from_raw_os_error(r as i32)) } else { Ok(r as u64) }
}

impl From<ErrorKind> for Error {
    fn from(k: ErrorKind) -> Error {
        Error { repr: Repr::Simple(k) }
    }
}

impl From<alloc::collections::TryReserveError> for Error {
    fn from(_: alloc::collections::TryReserveError) -> Error {
        ErrorKind::OutOfMemory.into()
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.repr {
            Repr::Os(c) => write!(f, "Os {{ code: {}, kind: {:?}, message: {:?} }}", c, self.kind(), cyber_user::error_text(*c)),
            Repr::Simple(k) => write!(f, "Kind({:?})", k),
            Repr::Custom(k, e) => write!(f, "Custom {{ kind: {:?}, error: {:?} }}", k, e),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.repr {
            Repr::Os(c) => write!(f, "{} (os error {})", cyber_user::error_text(*c), c),
            Repr::Simple(k) => f.write_str(k.text()),
            Repr::Custom(_, e) => fmt::Display::fmt(e, f),
        }
    }
}

impl core::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekFrom {
    Start(u64),
    End(i64),
    Current(i64),
}

pub trait Read {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize>;

    fn read_exact(&mut self, mut buf: &mut [u8]) -> Result<()> {
        while !buf.is_empty() {
            match self.read(buf)? {
                0 => return Err(ErrorKind::UnexpectedEof.into()),
                n => buf = &mut buf[n..],
            }
        }
        Ok(())
    }
    fn read_to_end(&mut self, out: &mut Vec<u8>) -> Result<usize> {
        let start = out.len();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match self.read(&mut chunk)? {
                0 => return Ok(out.len() - start),
                n => out.extend_from_slice(&chunk[..n]),
            }
        }
    }
    fn read_to_string(&mut self, out: &mut String) -> Result<usize> {
        let mut v = Vec::new();
        let n = self.read_to_end(&mut v)?;
        let s = core::str::from_utf8(&v).map_err(|_| Error::from(ErrorKind::InvalidData))?;
        out.push_str(s);
        Ok(n)
    }
    fn by_ref(&mut self) -> &mut Self
    where
        Self: Sized,
    {
        self
    }
    fn take(self, limit: u64) -> Take<Self>
    where
        Self: Sized,
    {
        Take { inner: self, limit }
    }
    fn bytes(self) -> Bytes<Self>
    where
        Self: Sized,
    {
        Bytes { inner: self }
    }
    fn chain<R: Read>(self, next: R) -> Chain<Self, R>
    where
        Self: Sized,
    {
        Chain { first: self, second: next, done_first: false }
    }
}

/// The bytes of a reader one by one (`Read::bytes`).
pub struct Bytes<R> {
    inner: R,
}
impl<R: Read> Iterator for Bytes<R> {
    type Item = Result<u8>;
    fn next(&mut self) -> Option<Result<u8>> {
        let mut b = [0u8; 1];
        loop {
            return match self.inner.read(&mut b) {
                Ok(0) => None,
                Ok(_) => Some(Ok(b[0])),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => Some(Err(e)),
            };
        }
    }
}

/// One reader after another (`Read::chain`).
pub struct Chain<A, B> {
    first: A,
    second: B,
    done_first: bool,
}
impl<A: Read, B: Read> Read for Chain<A, B> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if !self.done_first {
            match self.first.read(buf)? {
                0 if !buf.is_empty() => self.done_first = true,
                n => return Ok(n),
            }
        }
        self.second.read(buf)
    }
}

pub trait Write {
    fn write(&mut self, buf: &[u8]) -> Result<usize>;
    fn flush(&mut self) -> Result<()>;

    fn write_all(&mut self, mut buf: &[u8]) -> Result<()> {
        while !buf.is_empty() {
            match self.write(buf)? {
                0 => return Err(ErrorKind::WriteZero.into()),
                n => buf = &buf[n..],
            }
        }
        Ok(())
    }
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<()> {
        self.write_all(alloc::fmt::format(args).as_bytes())
    }
    fn by_ref(&mut self) -> &mut Self
    where
        Self: Sized,
    {
        self
    }
}

pub trait Seek {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64>;
    fn rewind(&mut self) -> Result<()> {
        self.seek(SeekFrom::Start(0)).map(|_| ())
    }
    fn stream_position(&mut self) -> Result<u64> {
        self.seek(SeekFrom::Current(0))
    }
}

impl<R: Read + ?Sized> Read for &mut R {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (**self).read(buf)
    }
}
impl<W: Write + ?Sized> Write for &mut W {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (**self).write(buf)
    }
    fn flush(&mut self) -> Result<()> {
        (**self).flush()
    }
}
impl<S: Seek + ?Sized> Seek for &mut S {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        (**self).seek(pos)
    }
}
impl Read for &[u8] {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let n = buf.len().min(self.len());
        buf[..n].copy_from_slice(&self[..n]);
        *self = &self[n..];
        Ok(n)
    }
}
impl Write for Vec<u8> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct Take<R> {
    inner: R,
    limit: u64,
}
impl<R> Take<R> {
    pub fn limit(&self) -> u64 {
        self.limit
    }
    pub fn set_limit(&mut self, limit: u64) {
        self.limit = limit;
    }
    pub fn get_ref(&self) -> &R {
        &self.inner
    }
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }
    pub fn into_inner(self) -> R {
        self.inner
    }
}
impl<R: Read> Read for Take<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if self.limit == 0 {
            return Ok(0);
        }
        let max = (buf.len() as u64).min(self.limit) as usize;
        let n = self.inner.read(&mut buf[..max])?;
        self.limit -= n as u64;
        Ok(n)
    }
}

/// Bytes in memory with a position.
#[derive(Debug, Default, Clone)]
pub struct Cursor<T> {
    inner: T,
    pos: u64,
}
impl<T> Cursor<T> {
    pub fn new(inner: T) -> Cursor<T> {
        Cursor { inner, pos: 0 }
    }
    pub fn into_inner(self) -> T {
        self.inner
    }
    pub fn get_ref(&self) -> &T {
        &self.inner
    }
    pub fn position(&self) -> u64 {
        self.pos
    }
    pub fn set_position(&mut self, pos: u64) {
        self.pos = pos;
    }
}
impl<T: AsRef<[u8]>> Read for Cursor<T> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let data = self.inner.as_ref();
        let at = (self.pos as usize).min(data.len());
        let n = buf.len().min(data.len() - at);
        buf[..n].copy_from_slice(&data[at..at + n]);
        self.pos += n as u64;
        Ok(n)
    }
}
impl Write for Cursor<Vec<u8>> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let at = self.pos as usize;
        let v = &mut self.inner;
        if v.len() < at {
            v.resize(at, 0);
        }
        let over = buf.len().min(v.len() - at);
        v[at..at + over].copy_from_slice(&buf[..over]);
        v.extend_from_slice(&buf[over..]);
        self.pos += buf.len() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}
impl<T: AsRef<[u8]>> Seek for Cursor<T> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        let (base, off) = match pos {
            SeekFrom::Start(n) => {
                self.pos = n;
                return Ok(n);
            }
            SeekFrom::End(n) => (self.inner.as_ref().len() as u64, n),
            SeekFrom::Current(n) => (self.pos, n),
        };
        match base.checked_add_signed(off) {
            Some(p) => {
                self.pos = p;
                Ok(p)
            }
            None => Err(ErrorKind::InvalidInput.into()),
        }
    }
}

const BUF: usize = 64 * 1024;

/// Collects small writes and passes them on in pieces of up to 64 KiB (the most one write call takes).
pub struct BufWriter<W: Write> {
    inner: Option<W>,
    buf: Vec<u8>,
}

impl<W: Write> BufWriter<W> {
    pub fn new(inner: W) -> BufWriter<W> {
        Self::with_capacity(BUF, inner)
    }
    pub fn with_capacity(cap: usize, inner: W) -> BufWriter<W> {
        BufWriter { inner: Some(inner), buf: Vec::with_capacity(cap) }
    }
    fn flush_buf(&mut self) -> Result<()> {
        let w = self.inner.as_mut().expect("BufWriter used after into_inner");
        let r = w.write_all(&self.buf);
        self.buf.clear();
        r
    }
    pub fn get_ref(&self) -> &W {
        self.inner.as_ref().expect("BufWriter used after into_inner")
    }
    pub fn get_mut(&mut self) -> &mut W {
        self.inner.as_mut().expect("BufWriter used after into_inner")
    }
    pub fn buffer(&self) -> &[u8] {
        &self.buf
    }
    pub fn into_inner(mut self) -> core::result::Result<W, IntoInnerError<BufWriter<W>>> {
        match self.flush_buf() {
            Ok(()) => Ok(self.inner.take().expect("BufWriter used after into_inner")),
            Err(e) => Err(IntoInnerError { writer: self, error: e }),
        }
    }
}

impl<W: Write> Write for BufWriter<W> {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        if self.buf.len() + data.len() > self.buf.capacity().max(BUF) {
            self.flush_buf()?;
        }
        if data.len() >= BUF {
            return self.get_mut().write(data);
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> Result<()> {
        self.flush_buf()?;
        self.get_mut().flush()
    }
}

impl<W: Write + Seek> Seek for BufWriter<W> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        self.flush_buf()?;
        self.get_mut().seek(pos)
    }
}

impl<W: Write> Drop for BufWriter<W> {
    fn drop(&mut self) {
        if self.inner.is_some() && !self.buf.is_empty() {
            let _ = self.flush_buf();
        }
    }
}

#[derive(Debug)]
pub struct IntoInnerError<W> {
    writer: W,
    error: Error,
}
impl<W> IntoInnerError<W> {
    pub fn error(&self) -> &Error {
        &self.error
    }
    pub fn into_error(self) -> Error {
        self.error
    }
    pub fn into_inner(self) -> W {
        self.writer
    }
}
impl<W: fmt::Debug> core::error::Error for IntoInnerError<W> {}
impl<W> fmt::Display for IntoInnerError<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.error, f)
    }
}
impl<W> From<IntoInnerError<W>> for Error {
    fn from(e: IntoInnerError<W>) -> Error {
        e.error
    }
}
impl<W: Write + fmt::Debug> fmt::Debug for BufWriter<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BufWriter").field("buffered", &self.buf.len()).finish()
    }
}

/// Reads ahead in pieces of 64 KiB.
pub struct BufReader<R> {
    inner: R,
    buf: Vec<u8>,
    pos: usize,
}
impl<R: Read> BufReader<R> {
    pub fn new(inner: R) -> BufReader<R> {
        Self::with_capacity(BUF, inner)
    }
    pub fn with_capacity(cap: usize, inner: R) -> BufReader<R> {
        BufReader { inner, buf: Vec::with_capacity(cap), pos: 0 }
    }
    pub fn into_inner(self) -> R {
        self.inner
    }
    pub fn get_ref(&self) -> &R {
        &self.inner
    }
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }
}
impl<R: fmt::Debug> fmt::Debug for BufReader<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BufReader").field("reader", &self.inner).field("buffered", &(self.buf.len() - self.pos)).finish()
    }
}

impl<R: Read> Read for BufReader<R> {
    fn read(&mut self, out: &mut [u8]) -> Result<usize> {
        if self.pos >= self.buf.len() {
            if out.len() >= self.buf.capacity() {
                return self.inner.read(out);
            }
            let cap = self.buf.capacity().max(1);
            self.buf.resize(cap, 0);
            let n = self.inner.read(&mut self.buf)?;
            self.buf.truncate(n);
            self.pos = 0;
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}
impl<R: Read + Seek> Seek for BufReader<R> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        let ahead = (self.buf.len() - self.pos) as i64;
        self.buf.clear();
        self.pos = 0;
        match pos {
            SeekFrom::Current(n) => self.inner.seek(SeekFrom::Current(n - ahead)),
            other => self.inner.seek(other),
        }
    }
}

/// Reading by lines (`std::io::BufRead`).
pub trait BufRead: Read {
    fn fill_buf(&mut self) -> Result<&[u8]>;
    fn consume(&mut self, n: usize);

    fn read_until(&mut self, byte: u8, out: &mut Vec<u8>) -> Result<usize> {
        let start = out.len();
        loop {
            let (done, used) = {
                let buf = self.fill_buf()?;
                if buf.is_empty() {
                    break;
                }
                match buf.iter().position(|&b| b == byte) {
                    Some(i) => {
                        out.extend_from_slice(&buf[..=i]);
                        (true, i + 1)
                    }
                    None => {
                        out.extend_from_slice(buf);
                        (false, buf.len())
                    }
                }
            };
            self.consume(used);
            if done {
                break;
            }
        }
        Ok(out.len() - start)
    }
    fn read_line(&mut self, out: &mut String) -> Result<usize> {
        let mut v = Vec::new();
        let n = self.read_until(b'\n', &mut v)?;
        out.push_str(core::str::from_utf8(&v).map_err(|_| Error::from(ErrorKind::InvalidData))?);
        Ok(n)
    }
    fn lines(self) -> Lines<Self>
    where
        Self: Sized,
    {
        Lines { r: self }
    }
}

pub struct Lines<R> {
    r: R,
}
impl<R: BufRead> Iterator for Lines<R> {
    type Item = Result<String>;
    fn next(&mut self) -> Option<Result<String>> {
        let mut s = String::new();
        match self.r.read_line(&mut s) {
            Ok(0) => None,
            Ok(_) => {
                if s.ends_with('\n') {
                    s.pop();
                    if s.ends_with('\r') {
                        s.pop();
                    }
                }
                Some(Ok(s))
            }
            Err(e) => Some(Err(e)),
        }
    }
}

impl<R: Read> BufRead for BufReader<R> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        if self.pos >= self.buf.len() {
            let cap = self.buf.capacity().max(1);
            self.buf.resize(cap, 0);
            let n = self.inner.read(&mut self.buf)?;
            self.buf.truncate(n);
            self.pos = 0;
        }
        Ok(&self.buf[self.pos..])
    }
    fn consume(&mut self, n: usize) {
        self.pos = (self.pos + n).min(self.buf.len());
    }
}
impl BufRead for &[u8] {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        Ok(self)
    }
    fn consume(&mut self, n: usize) {
        *self = &self[n..];
    }
}

/// Writes are dropped (`std::io::sink`).
/// A reader that gives the same byte forever (`std::io::repeat`).
#[derive(Debug, Clone, Copy)]
pub struct Repeat {
    byte: u8,
}
pub fn repeat(byte: u8) -> Repeat {
    Repeat { byte }
}
impl Read for Repeat {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        buf.fill(self.byte);
        Ok(buf.len())
    }
}

pub struct Sink;
pub fn sink() -> Sink {
    Sink
}
impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

/// The program's console as `std::io::stdout()` / `stderr()`.
pub struct Stdout;
pub fn stdout() -> Stdout {
    Stdout
}
pub fn stderr() -> Stdout {
    Stdout
}
impl Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let n = buf.len().min(64 * 1024);
        check(cyber_user::write(1, &buf[..n])).map(|_| n)
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

/// Copies everything from `r` to `w`; returns the bytes copied.
pub fn copy<R: Read + ?Sized, W: Write + ?Sized>(r: &mut R, w: &mut W) -> Result<u64> {
    let mut chunk = [0u8; 16 * 1024];
    let mut total = 0u64;
    loop {
        match r.read(&mut chunk)? {
            0 => return Ok(total),
            n => {
                w.write_all(&chunk[..n])?;
                total += n as u64;
            }
        }
    }
}
