#!/usr/bin/env bash
# After scenario `auto-lista-noaptea-2-copie-nu` (P6-743, RO84-2 of e25-revizie-os): the night-2 list (no `antrenare punct-nou`)
# after a cut copy aside: `punct-deoparte` said NU (a `.nou` left), so the row reading the package did not run; the checkpoint
# and the `.nou` are untouched, no copy and no agreement written.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-noaptea-2-copie-nu]"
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
grep -qF "NU A RULAT: \`antrenare punct-deoparte\` de mai sus a spus NU" <<<"$text" || { echo "$t EȘUAT: raportul nu spune NU A RULAT (RO84-2)"; exit 1; }
grep -q "rezultat lant" <<<"$text" && { echo "$t EȘUAT: rândul plăcii a rulat"; exit 1; }
echo "$t ok: copia a spus NU (.nou rămas), rândul pachetului NU A RULAT, punct.ck neatins ($SHA), nicio copie, niciun acord"
