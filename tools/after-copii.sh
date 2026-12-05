#!/usr/bin/env bash
# After the `copii` scenario (P6-TUF-41): the newest copy is taken off the test disk, opened on the host with
# tools/copii-deschide.py and the test key, and read with `tar`: the table of contents first, GATA.txt last, the
# files byte for byte, nothing from the black list; a wrong key is refused.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMG="$1"
T="$ROOT/build/copii-gazda"
fail() { echo "[after-copii] $1"; exit 1; }
rm -rf "$T"; mkdir -p "$T/x"
name="$(grep -ao 'COPII: ultima copie-[0-9-]*\.cc' "$ROOT/build/serial-copii.log" | tail -1 | sed 's/COPII: ultima //')"
[[ -n "$name" ]] || fail "nu gasesc numele ultimei copii in jurnalul serial"
MTOOLS_SKIP_CHECK=1 mcopy -i "$IMG@@1M" "::/copii/$name" "$T/$name"
printf 'cheie-de-test-copii-cyber-universe-0123456789' > "$T/copii.cheie"
printf 'alta-cheie-alta-cheie-alta-cheie-00' > "$T/alta.cheie"
python3 "$ROOT/tools/copii-deschide.py" "$T/$name" "$T/alta.cheie" "$T/rau.tar" >/dev/null && fail "cheia gresita a deschis copia"
[[ ! -e "$T/rau.tar" && ! -e "$T/rau.tar.nou" ]] || fail "cheia gresita a lasat un fisier"
python3 "$ROOT/tools/copii-deschide.py" "$T/$name" "$T/copii.cheie" "$T/copie.tar" || fail "copia nu se deschide pe gazda"
list="$(tar -tf "$T/copie.tar")"
[[ "$(head -1 <<<"$list")" == "CUPRINS.txt" ]] || fail "primul fisier nu e CUPRINS.txt"
[[ "$(tail -1 <<<"$list")" == "GATA.txt" ]] || fail "ultimul fisier nu e GATA.txt"
grep -qE 'firmware|claude\.cheie|github\.token|cyber\.rw|\.cheie$' <<<"$list" && fail "un fisier de pe lista neagra e in copie"
tar -xf "$T/copie.tar" -C "$T/x"
[[ "$(cat "$T/x/documente/a.txt")" == "varianta buna" ]] || fail "a.txt altfel"
[[ "$(cat "$T/x/documente/nume cu spatii ăîș.txt")" == "diacritice: ăîșțâ" ]] || fail "numele cu diacritice"
[[ "$(stat -c %s "$T/x/documente/mare.bin")" == "1048576" ]] || fail "mare.bin altfel"
[[ "$(cat "$T/x/documente/adanc/mai adanc/jos.txt")" == "jos de tot" ]] || fail "fisierul adanc"
[[ -f "$T/x/seif.cus" ]] || fail "seiful nu e in copia de pe stick"
( cd "$T/x" && grep -v '^#' CUPRINS.txt | while read -r sum size path; do
    [[ "$(sha256sum "$path" | cut -d' ' -f1)" == "$sum" ]] || { echo "suma $path"; exit 1; }
  done ) || fail "sumele din CUPRINS.txt nu se potrivesc pe gazda"
echo "[after-copii] $name: deschisa pe gazda cu cheia de test, $(wc -l <<<"$list") fisiere in tar, sumele bune, lista neagra respectata, cheia gresita refuzata"
