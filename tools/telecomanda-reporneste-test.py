#!/usr/bin/env python3
"""The phone's side of the scenario `telecomanda-reporneste` (P6-496, PLAN-OS 2.6): through QEMU's port forward, `stare`
with view only, `reporneste` refused without control, then control with the one-time password (the test build writes it
on the serial port) and `reporneste` accepted: the answer arrives, then the machine restarts (the scenario's `reset`).
P6-509: the last answer is read 2 s late, as on a slow phone; the OS must wait for our `gata` before the restart.
  telecomanda-reporneste-test.py <key file> <log file> <serial log>"""
import importlib.util
import os
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("telecomanda_client", os.path.join(HERE, "telecomanda-client.py"))
tc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tc)


def main():
    key_file, log_file, serial = sys.argv[1:4]
    with open(key_file, "rb") as f:
        key = f.read().strip()
    log = open(log_file, "w", buffering=1)
    ch = tc.connect("127.0.0.1", 12324, key, 90)

    def ask(line, want, wait=30, late=0):
        """Sends the line; the next `TXT ` answer with `want` (the frames meanwhile are not used), read `late` s later."""
        ch.sendall(line.encode() + b"\n")
        time.sleep(late)
        end = time.time() + wait
        while time.time() < end:
            try:
                m = tc.read_msg(ch, 2)
            except tc.socket.timeout:
                continue
            if m.startswith(b"TXT ") and want in m.decode("utf-8", "replace"):
                log.write(f"OK      {line.split()[0]}: {m[4:].decode('utf-8', 'replace')}\n")
                return
        log.write(f"ESUAT   {line.split()[0]}: nu a venit {want!r}\n")
        sys.exit(1)

    ask("stare", "STARE: pornit de ")
    ask("reporneste", "CONTROL REFUZAT")
    ask("control", "parola unica e pe ecranul")
    code = ""
    end = time.time() + 20
    while time.time() < end and not code:
        with open(serial, errors="replace") as f:
            for row in f:
                if "test: telecomanda: parola de test " in row:
                    code = row.split("parola de test ", 1)[1].strip()[:8]
        time.sleep(0.3)
    ask("parola " + code, "CONTROL OK")
    ask("reporneste", "REPORNESC", late=2)
    ch.sendall(b"gata\n")
    log.write("CLIENT: TOATE VERIFICARILE AU TRECUT\n")


main()
