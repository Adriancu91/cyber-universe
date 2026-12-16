#!/usr/bin/env bash
# P6-TUF-98: checks the disk the `email-fereastra` scenario wrote to (argument: the disk image): fsck.fat clean; the
# attachment saved from the window (/primite) has the very bytes tools/email-test-server.py put in; the answer the window
# sent (/email/scrisoare-4.eml) answers message 3 (In-Reply-To, "Re:", the quoted text); the new message
# (/email/scrisoare-5.eml) has the To, subject, text and attachment typed in the window; the draft given up was kept.
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-email-fereastra] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
mcopy -n -i "$IMG@@1M" "::/primite/poză factură.png" "$TMP/a.png" || fail "lipsește /primite/poză factură.png"
mcopy -n -i "$IMG@@1M" "::/email/scrisoare-4.eml" "$TMP/4.eml" || fail "lipsește /email/scrisoare-4.eml"
mcopy -n -i "$IMG@@1M" "::/email/scrisoare-5.eml" "$TMP/5.eml" || fail "lipsește /email/scrisoare-5.eml"
mcopy -n -i "$IMG@@1M" "::/email/ciorne/ciorna-001.txt" "$TMP/c.txt" || fail "lipsește /email/ciorne/ciorna-001.txt"
python3 -I - "$TMP" <<'PY' || fail "fișierele scrise de OS nu sunt cele așteptate"
import sys, email, email.policy
t = sys.argv[1]
want = bytes((i * 7 + 3) % 256 for i in range(3000))  # = png_bytes() in tools/email-test-server.py
assert open(f"{t}/a.png", "rb").read() == want, "a.png: alți octeți decât cei trimiși"

def message(name):
    m = email.message_from_bytes(open(f"{t}/{name}", "rb").read(), policy=email.policy.default)
    assert all(not p.defects for p in m.walk()), [p.defects for p in m.walk()]
    assert m["From"].addresses[0].addr_spec == "proba@cyber.local" and m["From"].addresses[0].display_name == "Proba Cyber", m["From"]
    assert m["Date"].datetime is not None and m["Message-ID"].endswith("@cyber.local>")
    return m, m.get_body(("plain",)).get_content().replace("\r\n", "\n")

m, text = message("4.eml")
assert str(m["Subject"]) == "Re: Factură", m["Subject"]
assert m["To"].addresses[0].addr_spec == "birou@exemplu.ro", m["To"]
assert m["In-Reply-To"] == "<3@exemplu.ro>" and m["References"] == "<3@exemplu.ro>", (m["In-Reply-To"], m["References"])
assert text.startswith("Mulțumesc, am primit factura.\n\n") and " a scris:\n> " in text, repr(text)
assert not list(m.iter_attachments())

m, text = message("5.eml")
assert str(m["Subject"]) == "Probă nouă", m["Subject"]
assert m["To"].addresses[0].addr_spec == "ana@exemplu.ro" and m["To"].addresses[0].display_name == "Ana Pop", m["To"]
assert m["In-Reply-To"] is None
assert text.rstrip("\n") == "Salut!\n.punct la inceput de rand\nA treia linie", repr(text)
atts = list(m.iter_attachments())
assert len(atts) == 1 and atts[0].get_filename() == "poză factură.png" and atts[0].get_payload(decode=True) == want

assert open(f"{t}/c.txt", encoding="utf-8").read() == "Catre: ciorna@exemplu.ro\nSubiect: \nAtasamente: \n\n\n"
PY
echo "[after-email-fereastra] fsck.fat curat; atașamentul salvat din fereastră = octeții serverului; răspunsul (In-Reply-To, Re:, citatul) și scrisoarea nouă (cu atașament) citite de Python fără defecte; ciorna păstrată"
