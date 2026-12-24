#!/usr/bin/env bash
# After scenario `auto-randuri` (P6-510): the stick refused every write right after the steps of a long run. The rows must
# be whole on the own disk, the list must have reached its REZULTAT, and the next boot must put them on the stick.
set -uo pipefail
IMG="${1:?disk image}"
source "$(dirname "${BASH_SOURCE[0]}")/qemu-common.sh"
STICK="${STICK_IMG:?stick image}"
BLOCAT="${BLOCAT:-}"   # set by after-auto-randuri-blocat.sh (P6-512)
W="$BUILD/auto-randuri${BLOCAT:+-blocat}.tmp"; rm -rf "$W"; mkdir -p "$W"
t="[after-auto-randuri${BLOCAT:+-blocat}]"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
die() { echo "$t EȘUAT: $*"; exit 1; }
names() { m mdir -b -i "$1@@1M" ::/raport 2>/dev/null | sed 's#.*/##' | tr -d '\r' | grep . ; }
get() { m mcopy -n -i "$1@@1M" "::/raport/$2" "$3"; }

# 1. After the first boot.
d="$(names "$IMG")"
rows="$(grep -E '^ciclu-auto-[0-9]{8}-[0-9]{4}-randuri-513\.txt$' <<<"$d")"; signs="${rows%.txt}-semne.txt"; cpu="${rows/-randuri-/-procesorul-}"
[[ -n "$rows" ]] || die "rândurile nu sunt pe discul propriu: $d"
grep -qx "$signs" <<<"$d" || die "semnele nu sunt pe discul propriu: $d"
grep -qx "$cpu" <<<"$d" || die "rândurile procesorului nu sunt separat pe discul propriu: $d"
# P6-609 (R4-2): the rows so far of the run before it (stopped with an error after its second checkpoint) stay on the disk.
early=""
if [[ -z "$BLOCAT" ]]; then
    early="$(grep -E -- '-randuri-513-pe-parcurs(-[0-9]+)?\.txt$' <<<"$d" | head -1)"
    [[ -n "$early" ]] || die "fișierul pe parcurs al rulării dinainte nu e pe discul propriu: $d"
    get "$IMG" "$early" "$W/early" || die "nu pot citi $early"
    [[ "$(grep -c 'rularea dinainte (oprita cu o eroare): pas-lung ' "$W/early")" == 2000 ]] || die "rularea dinainte: $(grep -c 'rularea dinainte' "$W/early") rânduri din 2000"
    grep -qv 'rularea dinainte' "$W/early" && die "rularea de acum a scris în fișierul rulării dinainte"
fi
grep -q 'copiat$' <<<"$d" && die "fișierele sunt trecute drept copiate, dar stick-ul a refuzat"
names "$STICK" | grep -qE '(randuri|procesorul)-513' && die "stick-ul trebuia să refuze scrierile"
get "$IMG" "$rows" "$W/rows" && get "$IMG" "$signs" "$W/signs" && get "$IMG" "$cpu" "$W/cpu" || die "nu pot citi fișierele de pe disc"
[[ "$(grep -c 'pas-lung ' "$W/rows")" == 5010 ]] || die "rânduri lipsă: $(grep -c 'pas-lung ' "$W/rows") din 5010"
grep -q 'pas-lung 50100: ' "$W/rows" || die "ultimul rând lipsește"
# P6-534: the rows file is over what gh-trimite sends whole (1 MiB), the processor's file under it, with every row unchanged.
(( $(stat -c %s "$W/rows") > 1048576 )) || die "fișierul rândurilor nu trece de 1 MiB: $(stat -c %s "$W/rows")"
(( $(stat -c %s "$W/cpu") < 1048576 )) || die "fișierul procesorului trece de 1 MiB"
[[ "$(grep -c 'procesorul in pasul ' "$W/cpu")" == 675 ]] || die "rândurile procesorului: $(grep -c 'procesorul in pasul ' "$W/cpu") din 675"
tail -1 "$W/cpu" | grep -q 'procesorul in pasul 66480 ' || die "ultimul pas lipsește din fișierul procesorului"
cmp -s <(grep 'procesorul in pas' "$W/rows") "$W/cpu" || die "rândurile procesorului diferă de cele din fișierul întreg"
wants=("urmeaza copia pe stick" "copia pe stick NU s-a scris" "eliberez memoria pasilor" "memoria pasilor eliberata" "testul s-a intors (rezultat lant: toti pasii au trecut")
[[ -n "$BLOCAT" ]] && wants=("urmeaza copia pe stick" "alt fir: discul propriu raspunde, desi stick-ul e blocat")
for want in "${wants[@]}"; do
    grep -qF "$want" "$W/signs" || { cat "$W/signs"; die "semnele nu au: $want"; }
done
rep="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null | tr -d '\r' | grep -E '/raport-' | head -1)"
[[ -n "$BLOCAT" ]] || grep -qF "REZULTAT TEST PLACA: rezultat lant: toti pasii au trecut" < <(m mtype -i "$IMG@@1M" "::${rep#::}") || die "lista nu a ajuns la REZULTAT"

# 2. The next boot, with another list (the same build, disk and stick; the stick writes again). After a cut list
# (BLOCAT) the same list is still there: it is noted INTRERUPT and not run, but the rows are copied.
expects=(--expect "randuri ramase pe discul propriu, copiate acum pe stick (P6-510): /usb/raport/")
if [[ -z "$BLOCAT" ]]; then
    printf 'ceas 5\nuptime\n' > "$W/teste.txt"
    m mcopy -o -i "$IMG@@1M" "$W/teste.txt" ::/auto/teste.txt || die "lista a doua"
    expects+=(--expect "auto: [1/1] uptime")
else
    expects+=(--expect "auto: rularea trecuta a fost INTRERUPTA")
fi
find_ovmf || exit 1
iso="$BUILD/cyber-universe-test-test-auto.iso"
export DISK_IMG="$IMG"
mapfile -t all < <(qemu_args "$iso"); args=(); skip=0
for a in "${all[@]}"; do
    if (( skip )); then skip=0; continue; fi
    if [[ "$a" == -cdrom ]]; then skip=1; continue; fi
    args+=("$a")
done
args+=(-device qemu-xhci -drive "if=none,id=stk,format=raw,snapshot=off,file=$STICK" -device usb-storage,drive=stk)
python3 "$ROOT/tools/qemutest.py" --iso "$iso" --log "$W/serial-2.log" --timeout 120 --expect-exit reset \
    "${expects[@]}" --expect "auto: repornesc" \
    -- "${args[@]}" || die "a doua pornire"
for f in "$rows" "$signs" "$cpu" ${early:+"$early"}; do
    get "$STICK" "$f" "$W/stick" 2>/dev/null || die "$f nu a ajuns pe stick"
    get "$IMG" "$f" "$W/disk"; cmp -s "$W/stick" "$W/disk" || die "$f diferă pe stick"
    names "$IMG" | grep -qx "${f%.txt}.copiat" || die "$f nu e trecut drept copiat"
    rm -f "$W/stick" "$W/disk"
done
reps="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null | tr -d '\r' | grep -E '/raport-')"
found=0; while read -r r; do m mtype -i "$IMG@@1M" "::${r#::}" | grep -qF "inainte de lista: randuri ramase pe discul propriu, copiate acum" && found=1; done <<<"$reps"
[[ -n "$BLOCAT" ]] || (( found )) || die "raportul celei de-a doua liste nu spune de copiere"
[[ -n "$BLOCAT" ]] && { echo "$t ok: stick-ul blocat nu a oprit discul propriu; 5010 rânduri întregi, copiate pe stick la pornirea următoare"; exit 0; }
echo "$t ok: 5010 rânduri întregi pe discul propriu cu stick-ul blocat, 675 ale procesorului și separat, lista la REZULTAT, copiate pe stick la pornirea următoare"
