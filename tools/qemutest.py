#!/usr/bin/env python3
"""Headless QEMU test runner for Cyber Universe OS.

Boots the test ISO, watches the serial output for the expected lines, optionally takes a
screenshot, then acknowledges the kernel (one byte on COM1) so it exits QEMU through
isa-debug-exit.

Exit codes: 0 = pass, 1 = fail (missing text, kernel failure, timeout or QEMU error).
"""
import argparse
import os
import resource
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zlib

QEMU_SUCCESS = 33  # isa-debug-exit: (0x10 << 1) | 1
QEMU_FAILED = 35   # isa-debug-exit: (0x11 << 1) | 1
QEMU_RESET = 0     # -no-reboot: a machine reset (or triple fault) makes QEMU exit normally
READY = "TEST READY"


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    parts, pos = [], 0
    while len(parts) < 4:  # magic, width, height, maxval (comments not produced by QEMU)
        while data[pos:pos + 1].isspace():
            pos += 1
        start = pos
        while not data[pos:pos + 1].isspace():
            pos += 1
        parts.append(data[start:pos])
    pos += 1
    if parts[0] != b"P6":
        raise ValueError("unexpected screenshot format")
    w, h = int(parts[1]), int(parts[2])
    if len(data) - pos < w * h * 3:
        raise ValueError(f"incomplete screenshot ({len(data) - pos} of {w * h * 3} pixel bytes)")
    return w, h, data[pos:pos + w * h * 3]


def ppm_complete(path):
    """True once QEMU has written the whole screendump (header + every pixel).

    QEMU writes the file while the monitor answers; on a loaded CI machine the first non-empty
    size can be only the header and the top rows (CI 656 `calculator`: a uniform screen).
    """
    try:
        read_ppm(path)
        return True
    except (OSError, ValueError, IndexError):
        return False


def write_png(path, w, h, rgb):
    raw = b"".join(b"\x00" + rgb[y * w * 3:(y + 1) * w * 3] for y in range(h))

    def chunk(tag, body):
        return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def check_screen(ppm, png_out):
    try:
        w, h, rgb = read_ppm(ppm)
    except (OSError, ValueError, IndexError) as e:
        return False, f"captura nu s-a putut citi intreaga: {e}"
    colors = {rgb[i:i + 3] for i in range(0, len(rgb), 3 * 97)}  # sample
    if png_out:
        os.makedirs(os.path.dirname(png_out) or ".", exist_ok=True)
        write_png(png_out, w, h, rgb)
    if len(colors) < 2:
        return False, f"ecran uniform ({w}x{h}), nimic desenat"
    return True, f"ecran {w}x{h}, {len(colors)} culori in esantion"


def reason_line(how, found, wanted, text, quiet_s):
    """P6-480: one line saying how a failed run ended, printed before the missing texts.

    The TUF note (hub, laborator-tuf/ci/nota-rosu.sh) keeps the first 4 lines of a failure that contain "lipseste",
    "PANIC", "a iesit" or "timp": with the end of the run printed last, 4 missing texts pushed it out of the note. The
    processor time QEMU got tells a starved machine (little of it, high load) from a kernel that waits for ever.
    """
    lines = [x.strip() for x in text.splitlines() if x.strip()]
    panic = next((x for x in lines if "PANIC" in x), None)
    last = panic or (lines[-1] if lines else "nimic pe serial")
    used = resource.getrusage(resource.RUSAGE_CHILDREN)  # QEMU is the only child and has been waited for
    return (f"MOTIV: {how}; texte gasite {found} din {wanted}; {'panica' if panic else 'ultimul rand'}: {last[:160]!r}; "
            f"liniste pe serial {quiet_s:.0f}s; QEMU a avut {used.ru_utime + used.ru_stime:.0f}s de procesor; "
            f"incarcarea {os.getloadavg()[0]:.1f} pe {os.cpu_count()} nuclee")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--iso", required=True)
    ap.add_argument("--expect", action="append", default=[], help="text that must appear on serial (in order)")
    ap.add_argument("--timeout", type=float, default=60)
    ap.add_argument("--screenshot", help="save a PNG of the screen at TEST READY and check it is not blank")
    ap.add_argument("--screenshot-when", help="take the screenshot when the kernel prints this line instead")
    ap.add_argument("--log", default="build/serial.log")
    ap.add_argument("--keys", help="QEMU key names to type (space-separated) once the kernel prints --keys-when")
    ap.add_argument("--keys-when", default="TASTATURA: astept taste")
    ap.add_argument("--monitor", help="QEMU monitor commands to send at --keys-when, separated by ',' (':' = space, '~' = comma, pauza=N)")
    ap.add_argument("--expect-exit", choices=["success", "failed", "reset"], default="success",
                    help="how the kernel must end: success (code 33), a reported failure (code 35) "
                         "or a machine reset (QEMU runs with -no-reboot, so a reset ends it with code 0)")
    ap.add_argument("qemu_args", nargs=argparse.REMAINDER)
    a = ap.parse_args()

    qemu_args = [x for x in a.qemu_args if x != "--"]
    tmp = tempfile.mkdtemp(prefix="cutest-")
    mon_path = os.path.join(tmp, "monitor.sock")
    cmd = ["qemu-system-x86_64", *qemu_args, "-cdrom", a.iso,
           "-display", "none", "-serial", "stdio",
           "-device", "isa-debug-exit,iobase=0xf4,iosize=0x04",
           "-monitor", f"unix:{mon_path},server,nowait"]

    os.makedirs(os.path.dirname(a.log) or ".", exist_ok=True)
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, bufsize=0)
    os.set_blocking(proc.stdout.fileno(), False)

    out = b""
    # P6-399: the serial output also goes, as it comes, to <log>.live (a helper may wait for a line in it).
    live = open(a.log + ".live", "wb")
    started = last_output = time.time()
    deadline = started + a.timeout
    acked = False
    keys_sent = not (a.keys or a.monitor)
    pending = []
    next_at = 0.0
    wait_from = None
    sent_len = None  # P6-348: the serial text length when the last key was sent
    mon_sock = None
    screen_msg = None
    screen_ok = True
    shot = False
    while time.time() < deadline and proc.poll() is None:
        try:
            chunk = proc.stdout.read(4096)
        except BlockingIOError:
            chunk = None
        if chunk:
            out += chunk
            live.write(chunk)
            live.flush()
            last_output = time.time()
        elif not acked:
            time.sleep(0.05)
        text = out.decode("utf-8", "replace").replace("\r", "")
        if not keys_sent and a.keys_when in text:
            # `pauza=N` in --keys (P6-56): wait N seconds before the next key, still reading the serial port, so a
            # long command does not get the following keys while it runs (the kernel's key buffer is small).
            # `asteapta=TEXT` (P6-163): hold the next keys until TEXT ('~' = space) is on the serial port — for a long
            # command whose length depends on the machine (a fixed pause can end too early on a slow CI runner).
            pending = [k if k.startswith(("pauza=", "asteapta=")) else f"sendkey {k}" for k in (a.keys or "").split()]
            # Monitor commands: ':' = space, '~' = a literal comma (device_add usb-mouse~id=m1), `pauza=N` as in --keys.
            pending += [c if c.startswith("pauza=") else c.replace(":", " ").replace("~", ",")
                        for c in (a.monitor or "").split(",") if c]
            next_at = time.time()
            keys_sent = True
            mon_sock = socket.socket(socket.AF_UNIX)  # kept open until the end (closing it early drops the last key)
            mon_sock.connect(mon_path)
        if pending and pending[0].startswith("asteapta=") and time.time() >= next_at:
            # Only output that came after the key before the token was sent counts (an earlier run may have printed
            # it). P6-348 (C-181, TUF report): not "after the token became the next one" — with KVM a short command can
            # print TEXT before the loop gets here, and the wait then never ended.
            if wait_from is None:
                wait_from = sent_len if sent_len is not None else len(text)
            if pending[0].split("=", 1)[1].replace("~", " ") in text[wait_from:]:
                pending.pop(0)
                wait_from = None
                next_at = time.time() + 1.0
        elif pending and time.time() >= next_at:
            c = pending.pop(0)
            if c.startswith("pauza="):
                next_at = max(next_at, time.time()) + float(c.split("=", 1)[1])
                deadline += float(c.split("=", 1)[1])
            else:
                sent_len = len(text)
                mon_sock.sendall(f"{c}\n".encode())
                next_at += 0.15  # the same cadence as before (one key every 0.15 s), not slowed by the read loop

        if a.screenshot and not shot and (a.screenshot_when or READY) in text:
            shot = True
            ppm = os.path.join(tmp, "screen.ppm")
            # QEMU serves one monitor client at a time: reuse the key connection when it is open.
            s = mon_sock
            if s is None:
                s = socket.socket(socket.AF_UNIX)
                s.connect(mon_path)
            s.sendall(f"screendump {ppm}\n".encode())
            for _ in range(200):  # up to 10 s for the whole file, not just its first bytes
                if os.path.exists(ppm) and ppm_complete(ppm):
                    break
                time.sleep(0.05)
            if s is not mon_sock:
                s.close()
            screen_ok, screen_msg = check_screen(ppm, a.screenshot)
        if not acked and READY in text:
            proc.stdin.write(b"k")  # acknowledge -> kernel exits QEMU
            acked = True
        if acked:
            time.sleep(0.05)

    timed_out = proc.poll() is None
    ended = time.time()
    if timed_out:
        proc.kill()
    try:
        rest = proc.stdout.read()
        if rest:
            out += rest
    except (BlockingIOError, TypeError):
        pass
    code = proc.wait()
    live.close()
    text = out.decode("utf-8", "replace").replace("\r", "")
    with open(a.log, "w") as f:
        f.write(text)

    problems = []
    pos = 0
    for e in a.expect:
        i = text.find(e, pos)
        if i < 0:
            problems.append(f"lipseste textul: {e!r}")
        else:
            pos = i + len(e)
    wanted = {"success": QEMU_SUCCESS, "failed": QEMU_FAILED, "reset": QEMU_RESET}[a.expect_exit]
    if timed_out:
        how = f"timp depasit, oprit dupa {ended - started:.0f}s"
    elif code != wanted:
        names = {QEMU_SUCCESS: "succes (33)", QEMU_FAILED: "esec raportat de nucleu (35)", QEMU_RESET: "resetare (0)"}
        how = f"QEMU a iesit cu {names.get(code, f'codul {code}')} dupa {ended - started:.0f}s, asteptat {names[wanted]}"
    else:
        how = None
    if screen_msg:
        print(f"[test] captura: {screen_msg}")
        if not screen_ok:
            problems.append(screen_msg)

    if how or problems:
        found = len(a.expect) - sum(x.startswith("lipseste textul") for x in problems)
        how = how or f"QEMU a iesit cum trebuia dupa {ended - started:.0f}s"
        problems.insert(0, reason_line(how, found, len(a.expect), text, ended - last_output))
        print("[test] ESUAT:\n  - " + "\n  - ".join(problems))
        print("[test] ultimele linii de pe serial:")
        for line in text.strip().splitlines()[-15:]:
            print("   | " + line)
        return 1
    print(f"[test] TRECUT ({len(a.expect)} verificari, cod QEMU {code})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
