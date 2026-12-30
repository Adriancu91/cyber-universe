#!/usr/bin/env bash
# After scenario `auto-lista-noaptea-1-fara-loc` (P6-699): the same list on a disk without room for the copy aside: no copy,
# no agreement, the checkpoint untouched (variant A does not silently become B, T54-1).
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-noaptea-1-fara-loc]"
SHA=b1c288c4d0c51aa041fb8b9244ab0f9ab9aab9d3dc2054d516fa0dbc3345d8ce
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
m mcopy -n -i "$IMG@@1M" ::/antrenare/punct-513/punct.ck "$tmp/punct.ck" </dev/null || { echo "$t EȘUAT: punct.ck lipsește"; exit 1; }
[[ "$(sha256sum < "$tmp/punct.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: punct.ck s-a schimbat"; exit 1; }
files="$(m mdir -/ -b -i "$IMG@@1M" ::/antrenare 2>/dev/null)"
echo "$files" | grep -q 'acord-punct-nou.txt' && { echo "$t EȘUAT: acordul s-a scris fără copie"; exit 1; }
echo "$files" | grep -q 'punct-513-pas117064' && { echo "$t EȘUAT: o copie (sau un .nou) a rămas"; exit 1; }
echo "$t ok: fără loc: nicio copie, niciun acord, punct.ck neatins ($SHA)"
