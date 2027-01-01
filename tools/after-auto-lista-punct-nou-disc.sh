#!/usr/bin/env bash
# After scenario `auto-lista-punct-nou-disc` (P6-756, RO55-1 of e25-revizie-os): list A after a cut copy aside (a `.nou`
# left, `punct-deoparte` said NU), then the NU forgotten in memory (as after a restart): `punct-nou` looked on the disk and
# refused; the checkpoint and the `.nou` are untouched, no copy and no agreement written.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-punct-nou-disc]"
SHA=b1c288c4d0c51aa041fb8b9244ab0f9ab9aab9d3dc2054d516fa0dbc3345d8ce
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
m mcopy -n -i "$IMG@@1M" ::/antrenare/punct-513/punct.ck "$tmp/punct.ck" </dev/null || { echo "$t EȘUAT: punct.ck lipsește"; exit 1; }
[[ "$(sha256sum < "$tmp/punct.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: punct.ck s-a schimbat"; exit 1; }
files="$(m mdir -/ -b -i "$IMG@@1M" ::/antrenare 2>/dev/null)"
echo "$files" | grep -q 'punct-513-pas117064.ck.nou' || { echo "$t EȘUAT: .nou-ul a dispărut"; exit 1; }
echo "$files" | grep -q 'punct-513-pas117064.ck$' && { echo "$t EȘUAT: o copie s-a scris"; exit 1; }
echo "$files" | grep -q 'acord-punct-nou.txt' && { echo "$t EȘUAT: un acord s-a scris"; exit 1; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
rap="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rap#::}" 2>/dev/null)"
grep -qF "antrenare punct-nou: REFUZAT (RO55-1)" <<<"$text" || { echo "$t EȘUAT: raportul nu spune REFUZAT (RO55-1)"; exit 1; }
grep -q "ACORD scris" <<<"$text" && { echo "$t EȘUAT: acordul a fost scris"; exit 1; }
echo "$t ok: copia a spus NU (.nou rămas), semnul uitat, punct-nou REFUZAT după disc (RO55-1), punct.ck neatins ($SHA), nicio copie, niciun acord"
