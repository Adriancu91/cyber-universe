//! TLS 1.3 inside the kernel (task P6-455, PLAN-OS step 2.3 a): our own client (`tls/`, until now used only by programs
//! such as /bin/fetch) on top of the kernel's TCP, the certificate checked against the trusted roots in /etc/certs.
//! It is the pipe of the remote screen's link to the relay on the lab laptop (A1, Tailscale Funnel, step 2.3 c): the OS
//! calls out, so nothing has to be open in the workstation's router.
//!
//! The certificate's validity is judged on UTC: when the computer's clock keeps the local time (`ceas_placa = "local"`)
//! the `fus_orar` hours are taken off first (`ui::board_clock_ahead_of_utc`).
//!
//! The TLS client keeps no heap and borrows its work buffer, so a link lives inside `with_tls`: the buffer is made
//! there, the caller's work runs in the closure, and everything is let go when it returns.

use super::{Ipv4, dns, sntp, tcp};
use alloc::{format, string::String, vec, vec::Vec};
use cyber_crypto::x509::{self, TrustStore, subject_id};
use cyber_tls::{Io, MIN_BUFFER, Tls, record::MAX_PLAIN};

/// How long a read may wait for the server before the link counts as dead (the relay pings every 25 s).
pub const READ_MS_DEFAULT: u64 = 90_000;
/// How long one read may wait during the TLS handshake (P6-491).
const HANDSHAKE_READ_MS: u64 = 20_000;
/// How long the rest of a record may take once its first byte is here (P6-491).
const RECORD_MS: u64 = 20_000;
const CONNECT_MS: u64 = 10_000;
const SEND_MS: u64 = 60_000;

/// A kernel TCP connection as the pipe under TLS.
pub struct TcpIo {
    id: u32,
    read_ms: u64,
    send_ms: u64,
}

impl Io for TcpIo {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, ()> {
        let got = tcp::recv(self.id, buf.len(), self.read_ms).map_err(|_| ())?;
        buf[..got.len()].copy_from_slice(&got);
        Ok(got.len())
    }
    fn write_all(&mut self, data: &[u8]) -> Result<(), ()> {
        tcp::send(self.id, data, self.send_ms).map_err(|_| ())
    }
}

/// The trusted roots in /etc/certs (tools/roots.py; the same files /bin/fetch reads): only the files named after the
/// issuer looked for are read.
pub struct EtcCerts;

impl TrustStore for EtcCerts {
    fn find(&mut self, subject: &[u8], f: &mut dyn FnMut(&[u8]) -> bool) -> bool {
        let id = subject_id(subject);
        let Ok(id) = core::str::from_utf8(&id) else { return false };
        for n in 0..10 {
            let Ok(der) = crate::fs::read_all(&format!("/etc/certs/{}.{}", id, n)) else { return false };
            if f(&der) {
                return true;
            }
        }
        false
    }
}

/// UTC now as YYYYMMDDHHMMSS (the form the certificate check takes), from the computer's clock.
pub fn utc_now() -> Option<u64> {
    let t = crate::drivers::rtc::now()?;
    let days = sntp::days_from_civil(t.year as i64, t.month as u32, t.day as u32);
    let secs = days * 86_400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64
        - crate::ui::board_clock_ahead_of_utc() as i64 * 3600;
    let (y, mo, d, h, mi, s) = sntp::civil(u64::try_from(secs).ok()?);
    Some(y as u64 * 10_000_000_000 + mo as u64 * 100_000_000 + d as u64 * 1_000_000 + h as u64 * 10_000 + mi as u64 * 100 + s as u64)
}

/// An open TLS link.
pub struct Link<'b> {
    io: TcpIo,
    tls: Tls<'b>,
    /// What the handshake took (DNS, TCP, TLS), in ms, for the log.
    pub times: (u64, u64, u64),
}

impl Link<'_> {
    pub fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.tls.send(&mut self.io, data).map_err(|e| format!("TLS trimitere: {:?}", e))
    }
    /// `send` with its own time limit (P6-491).
    pub fn send_within(&mut self, data: &[u8], timeout_ms: u64) -> Result<(), String> {
        self.io.send_ms = timeout_ms;
        let r = self.send(data);
        self.io.send_ms = SEND_MS;
        r
    }
    /// P6-491: what arrived, waiting up to `wait_ms`: `Ok(None)` = nothing yet, `Ok(Some(empty))` = the server closed the
    /// link. It waits on the TCP connection and only then reads one whole record, so a wait that ends early never leaves
    /// a record cut in half. Do not mix it with `recv`, which may leave a part of a record behind.
    pub fn poll(&mut self, wait_ms: u64) -> Result<Option<Vec<u8>>, String> {
        if !tcp::readable(self.io.id, wait_ms) {
            return Ok(None);
        }
        self.io.read_ms = RECORD_MS;
        let mut out = vec![0u8; MAX_PLAIN];
        let got = self.tls.recv_record(&mut self.io, &mut out).map_err(|e| format!("TLS primire: {:?}", e))?;
        Ok(got.map(|n| {
            out.truncate(n);
            out
        }))
    }
    /// Up to `out.len()` bytes; 0 = the server closed the link.
    #[cfg_attr(not(feature = "test-https-nucleu"), allow(dead_code))]
    pub fn recv(&mut self, out: &mut [u8]) -> Result<usize, String> {
        self.tls.recv(&mut self.io, out).map_err(|e| format!("TLS primire: {:?}", e))
    }
    #[cfg_attr(not(feature = "test-https-nucleu"), allow(dead_code))]
    /// How long a read may wait (ms) before the link counts as dead.
    pub fn set_read_ms(&mut self, ms: u64) {
        self.io.read_ms = ms;
    }
}

fn ms_since(start: u64) -> u64 {
    use crate::arch::x86_64::apic;
    (apic::ticks() - start) * 1000 / apic::HZ
}

/// Why a TLS link could not be opened, in words for the log (never the address).
pub fn error_text(e: &cyber_tls::Error) -> String {
    match e {
        cyber_tls::Error::Certificate(x509::Error::UnknownIssuer) => String::from("radacina necunoscuta (nicio radacina potrivita in /etc/certs)"),
        cyber_tls::Error::Certificate(c) => format!("certificat refuzat: {:?}", c),
        other => format!("{:?}", other),
    }
}

/// Opens TLS 1.3 to `host`:`port` (at `address` when given — the name must still match the certificate), runs `f` on
/// the link, then closes it. Errors are words for the log.
pub fn with_tls<R>(host: &str, address: Option<Ipv4>, port: u16, f: impl FnOnce(&mut Link) -> R) -> Result<R, String> {
    use crate::arch::x86_64::apic;
    let now = utc_now().ok_or_else(|| String::from("ceasul nu e disponibil"))?;
    let start = apic::ticks();
    let ip = match address {
        Some(ip) => ip,
        None => dns::resolve(host).map(|(ip, _)| ip).map_err(|e| format!("DNS: {}", e.message()))?,
    };
    let dns_ms = ms_since(start);
    let start = apic::ticks();
    let id = tcp::connect(ip, port, CONNECT_MS).map_err(|e| format!("TCP: {}", e.message()))?;
    let tcp_ms = ms_since(start);
    let mut random = [0u8; 64];
    crate::random::fill(&mut random);
    let mut buf: Vec<u8> = vec![0; MIN_BUFFER];
    let mut io = TcpIo { id, read_ms: HANDSHAKE_READ_MS, send_ms: SEND_MS };
    let start = apic::ticks();
    let tls = match Tls::connect(&mut io, host, &mut EtcCerts, now, &random, &mut buf) {
        Ok(t) => t,
        Err(e) => {
            tcp::close(id, 1000);
            return Err(format!("TLS refuzat: {}", error_text(&e)));
        }
    };
    let tls_ms = ms_since(start);
    io.read_ms = READ_MS_DEFAULT;
    let mut link = Link { io, tls, times: (dns_ms, tcp_ms, tls_ms) };
    let r = f(&mut link);
    let _ = link.tls.close(&mut link.io);
    tcp::close(id, 1000);
    Ok(r)
}

/// The kernel's own TLS against the scenario's OpenSSL server (tools/before-https-nucleu.sh, 10.0.2.2:18443, the test
/// root added to /etc/certs by the caller): a page read whole, then a wrong name refused.
#[cfg(feature = "test-https-nucleu")]
pub fn self_test() {
    let addr = Some([10, 0, 2, 2]);
    let r = with_tls("test.cyber.local", addr, 18443, |link| {
        crate::info!("tls nucleu: TLS 1.3 cu test.cyber.local (certificat verificat)");
        link.set_read_ms(10_000);
        link.send(b"GET /pagina HTTP/1.0\r\nHost: test.cyber.local\r\n\r\n")?;
        let mut page = Vec::new();
        let mut chunk = vec![0u8; 4096];
        loop {
            match link.recv(&mut chunk)? {
                0 => break,
                n => page.extend_from_slice(&chunk[..n]),
            }
        }
        Ok::<Vec<u8>, String>(page)
    });
    match r {
        Ok(Ok(page)) => {
            let text = String::from_utf8_lossy(&page);
            let end = text.contains("Sfarsit pagina HTTPS.");
            crate::info!("tls nucleu: {} octeti primiti; sfarsitul paginii {}", page.len(), if end { "primit" } else { "LIPSA" });
        }
        Ok(Err(e)) | Err(e) => crate::warn!("tls nucleu: {}", e),
    }
    match with_tls("alt.cyber.local", addr, 18443, |_| ()) {
        Ok(()) => crate::warn!("tls nucleu: numele gresit a fost PRIMIT"),
        Err(e) => crate::info!("tls nucleu: nume gresit: {}", e),
    }
    let now = utc_now().unwrap_or(0);
    crate::info!("tls nucleu: ora UTC {} (an {})", if now > 2026_00_00_000000 { "plauzibila" } else { "GRESITA" }, now / 10_000_000_000);
}
