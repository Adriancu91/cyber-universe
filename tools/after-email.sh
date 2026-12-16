#!/usr/bin/env bash
# P6-TUF-97: checks the disk the `email` scenario wrote to (argument: the disk image): fsck.fat clean; the attachment
# /bin/email saved from message 3 (/primite) and the same attachment after a trip through SMTP and IMAP (/inapoi) are
# the very bytes tools/email-test-server.py put in; the message saved as /email/4.eml is one Python's e-mail parser
# reads without defects, with the subject, the text and the attachment the OS sent.
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-email] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
mcopy -n -i "$IMG@@1M" "::/primite/poză factură.png" "$TMP/a.png" || fail "lipsește /primite/poză factură.png"
mcopy -n -i "$IMG@@1M" "::/inapoi/poză factură.png" "$TMP/b.png" || fail "lipsește /inapoi/poză factură.png"
mcopy -n -i "$IMG@@1M" "::/email/4.eml" "$TMP/4.eml" || fail "lipsește /email/4.eml"
mcopy -n -i "$IMG@@1M" "::/email/scrisoare.txt" "$TMP/s.txt" || fail "lipsește /email/scrisoare.txt"
python3 -I - "$TMP" "$(dirname "$0")" <<'PY' || fail "fișierele scrise de OS nu sunt cele așteptate"
import sys, email, email.policy
t = sys.argv[1]
want = bytes((i * 7 + 3) % 256 for i in range(3000))  # = png_bytes() in tools/email-test-server.py
for f in ("a.png", "b.png"):
    d = open(f"{t}/{f}", "rb").read()
    assert d == want, f"{f}: {len(d)} octeti, alții decât cei trimiși"
raw = open(f"{t}/4.eml", "rb").read()
m = email.message_from_bytes(raw, policy=email.policy.default)
assert all(not p.defects for p in m.walk()), [p.defects for p in m.walk()]
assert str(m["Subject"]) == "Poză din OS — ședință", m["Subject"]
assert m["From"].addresses[0].addr_spec == "proba@cyber.local" and m["From"].addresses[0].display_name == "Proba Cyber", m["From"]
assert m["To"].addresses[0].addr_spec == "ana@exemplu.ro", m["To"]
text = m.get_body(("plain",)).get_content().replace("\r\n", "\n")
assert text == open(f"{t}/s.txt", encoding="utf-8").read(), repr(text)
atts = list(m.iter_attachments())
assert len(atts) == 1 and atts[0].get_filename() == "poză factură.png" and atts[0].get_payload(decode=True) == want
assert m["Date"].datetime is not None and m["Message-ID"].endswith("@cyber.local>")
PY
echo "[after-email] fsck.fat curat; atașamentul salvat de OS = octeții serverului (și după drumul SMTP → IMAP); 4.eml citit de Python fără defecte"
