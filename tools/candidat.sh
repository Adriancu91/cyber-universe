#!/usr/bin/env bash
# P6-348 (C-177 / C-181, plan docs/plans/P6-332.md): a "board candidate" on the TUF laptop — the board's safety set
# (tests/set-placa.txt + the scenarios of the changed option) run in parallel copies of the repo, then the release files.
# Publishing (`--publica`) makes a GitHub PRERELEASE `cand-NNNx`, never an `os-NNN` (the full CI keeps giving those).
#
#   tools/candidat.sh                         the tip of origin/main, 6 QEMU at once, at most 2 builds at once
#   tools/candidat.sh --commit SHA            another commit (it must be on GitHub)
#   tools/candidat.sh --extra a,b             more scenarios (besides `scenariu-placa: <name>` lines in the commit message)
#   tools/candidat.sh --locuri 8 --constructii 3
#   tools/candidat.sh --doar-candidat         do nothing unless the commit message has `[candidat]` (for the timer)
#   tools/candidat.sh --set FILE              another list instead of tests/set-placa.txt (a quick check of the script)
#   tools/candidat.sh --publica               on success: `gh release create cand-NNNx --prerelease` (needs `gh` signed in)
#
# Work folder: $CYBER_CANDIDAT_DIR (default ~/cyber-candidat): `repo/` (a clone), `s1..sN/` (one copy per place, kept
# between runs so the builds stay warm), `candidat.log`. Exit code 0 = candidate good, 1 = something failed, 2 = usage.
set -uo pipefail
export LC_ALL=C.UTF-8

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
URL="${CYBER_CANDIDAT_URL:-$(git -C "$HERE" remote get-url origin)}"
WORK="${CYBER_CANDIDAT_DIR:-$HOME/cyber-candidat}"
COMMIT=""; EXTRA=""; SETFILE="$HERE/tests/set-placa.txt"; SLOTS=6; BUILDS=2; ONLY_TAGGED=0; PUBLISH=0
while (( $# )); do
    case "$1" in
        --commit) COMMIT="${2:-}"; shift ;;
        --extra) EXTRA="${2:-}"; shift ;;
        --locuri) SLOTS="${2:-}"; shift ;;
        --constructii) BUILDS="${2:-}"; shift ;;
        --set) SETFILE="$(realpath "${2:-}")"; shift ;;
        --doar-candidat) ONLY_TAGGED=1 ;;
        --publica) PUBLISH=1 ;;
        -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
        *) echo "candidat: optiune necunoscuta: $1" >&2; exit 2 ;;
    esac
    shift
done
[[ "$SLOTS" =~ ^[1-9][0-9]*$ && "$BUILDS" =~ ^[1-9][0-9]*$ ]] || { echo "candidat: --locuri / --constructii = numere >= 1" >&2; exit 2; }

mkdir -p "$WORK/locks"
LOG="$WORK/candidat.log"
# One candidate at a time (the timer may fire while one still runs).
exec 8>"$WORK/locks/candidat.lock"
flock -n 8 || { echo "candidat: alt candidat ruleaza deja"; exit 0; }
say() { echo "[candidat $(date +%H:%M:%S)] $*" | tee -a "$LOG"; }

# 1. A clean clone, the commit asked for.
if [[ -d "$WORK/repo/.git" ]]; then
    git -C "$WORK/repo" fetch -q origin || { say "git fetch a picat"; exit 1; }
else
    git clone -q "$URL" "$WORK/repo" || { say "git clone a picat"; exit 1; }
fi
SHA="$(git -C "$WORK/repo" rev-parse "${COMMIT:-origin/main}^{commit}" 2>/dev/null)" || { say "commit necunoscut: ${COMMIT:-origin/main}"; exit 1; }
MSG="$(git -C "$WORK/repo" log -1 --format=%B "$SHA")"
if (( ONLY_TAGGED )) && [[ "$MSG" != *"[candidat]"* ]]; then
    echo "candidat: ${SHA:0:7} nu are [candidat] in mesaj: nimic de facut"; exit 0
fi
if [[ -f "$WORK/ultimul-bun" && "$(cat "$WORK/ultimul-bun")" == "$SHA" && $ONLY_TAGGED == 1 ]]; then
    echo "candidat: ${SHA:0:7} are deja un candidat"; exit 0
fi
: > "$LOG"
T0=$(date +%s)
say "commit ${SHA:0:12} — $(echo "$MSG" | head -1)"

# 2. The scenarios: the fixed set + the changed option, longest first (tests/durate-ci.txt).
mapfile -t SET < <(grep -v '^[[:space:]]*#' "$SETFILE" | sed '/^[[:space:]]*$/d')
mapfile -t MORE < <( { echo "$MSG" | sed -n 's/^scenariu-placa:[[:space:]]*//p'; echo "$EXTRA" | tr ',' '\n'; } | tr ' ' '\n' | sed '/^$/d')
mapfile -t ALL < <(printf '%s\n' "${SET[@]}" "${MORE[@]}" | awk '!seen[$0]++')
SCEN="$(git -C "$WORK/repo" show "$SHA:tests/scenarios.txt")"
DURS="$(git -C "$WORK/repo" show "$SHA:tests/durate-ci.txt" 2>/dev/null)"
for n in "${ALL[@]}"; do
    grep -q "^$n[[:space:]]*|" <<< "$SCEN" || { say "scenariul $n nu exista in commit"; exit 1; }
done
mapfile -t ALL < <(for n in "${ALL[@]}"; do
    d=$(awk -v n="$n" '$1 == n {print $2}' <<< "$DURS")
    echo "${d:-60} $n"
done | sort -rn | awk '{print $2}')
say "setul: ${#ALL[@]} scenarii (${ALL[*]}), $SLOTS locuri, cel mult $BUILDS constructii odata"

# 3. One copy per place (kept between runs: `build/` stays warm), checked out at the commit.
for ((i = 1; i <= SLOTS; i++)); do
    s="$WORK/s$i"
    [[ -d "$s/.git" ]] || git clone -q "$WORK/repo" "$s" || { say "copia s$i nu s-a putut face"; exit 1; }
    git -C "$s" fetch -q "$WORK/repo" "$SHA" && git -C "$s" checkout -q --force "$SHA" || { say "copia s$i nu a ajuns la commit"; exit 1; }
done

# 4. The stick builds (the same commands as CI's `stick` part), in s1, under the build locks.
build_locked() {
    while :; do
        for ((j = 0; j < BUILDS; j++)); do
            exec 9>"$WORK/locks/build-$j.lock"
            if flock -n 9; then "$@"; local r=$?; exec 9>&-; return $r; fi
            exec 9>&-
        done
        sleep 2
    done
}
(
    cd "$WORK/s1" && build_locked tools/build.sh --usb > "$WORK/s1/build-usb.log" 2>&1 \
        && build_locked tools/build.sh --gpu-scrie --usb > "$WORK/s1/build-gpu-scrie.log" 2>&1
) || { say "constructia stick-ului a picat (s1/build-*.log)"; exit 1; }
say "stick construit (normal + gpu-scrie)"

# 5. The scenarios, each on a free place; a scenario with a helper on fixed ports (tools/before-<name>.sh) holds the
# `ports` lock so two of them never run together.
declare -A RUNNING=()   # place -> pid
declare -A NAMEOF=()    # pid -> scenario
FAILED=(); PASSED=()
reap() {
    local pid st
    for slot in "${!RUNNING[@]}"; do
        pid="${RUNNING[$slot]}"
        if ! kill -0 "$pid" 2>/dev/null; then
            wait "$pid"; st=$?
            if (( st == 0 )); then PASSED+=("${NAMEOF[$pid]}"); say "TRECE ${NAMEOF[$pid]} (s$slot)"
            else FAILED+=("${NAMEOF[$pid]}"); say "PICA  ${NAMEOF[$pid]} (s$slot, jurnal: s$slot/test-${NAMEOF[$pid]}.log)"; fi
            unset "RUNNING[$slot]"
        fi
    done
}
for n in "${ALL[@]}"; do
    while (( ${#RUNNING[@]} >= SLOTS )); do reap; sleep 1; done
    for ((i = 1; i <= SLOTS; i++)); do [[ -z "${RUNNING[$i]:-}" ]] && break; done
    (
        cd "$WORK/s$i" || exit 1
        export CYBER_BUILD_LOCKS="$WORK/locks:$BUILDS"
        if [[ -x "tools/before-$n.sh" ]]; then
            exec 7>"$WORK/locks/ports.lock"; flock 7
        fi
        tools/test.sh "$n" > "test-$n.log" 2>&1
    ) &
    RUNNING[$i]=$!; NAMEOF[$!]="$n"
done
while (( ${#RUNNING[@]} )); do reap; sleep 1; done

# 6. The rows of the newest session (as CI's step P6-256) and the release files.
if ! (cd "$WORK/s1" && tools/verifica-rand.py --din docs/STATE.md --ultima-sesiune) >> "$LOG" 2>&1; then
    FAILED+=("verifica-rand")
fi
if (( ${#FAILED[@]} == 0 )); then
    (cd "$WORK/s1" && tools/release-files.sh) >> "$LOG" 2>&1 || FAILED+=("release-files")
fi
DUR=$(( $(date +%s) - T0 ))
if (( ${#FAILED[@]} )); then
    say "CANDIDAT PICAT: ${SHA:0:7} — ${FAILED[*]} (dupa $((DUR / 60)) min $((DUR % 60)) s)"
    exit 1
fi
REL="$WORK/s1/build/release"
{
    echo "candidat de placa, NU Release; CI-ul complet urmeaza"
    echo "commit $SHA"
    echo "data $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "durata ${DUR} s, $SLOTS locuri, $BUILDS constructii odata"
    echo "teste trecute: ${PASSED[*]} verifica-rand"
} > "$REL/CANDIDAT"
(cd "$REL" && sha256sum CANDIDAT >> SHA256SUMS)
echo "$SHA" > "$WORK/ultimul-bun"
say "CANDIDAT BUN: ${SHA:0:7}, ${#PASSED[@]} scenarii in $((DUR / 60)) min $((DUR % 60)) s; fisierele in $REL"

# 7. Publishing (only when asked): cand-<last os number><letter>, a prerelease; the newest 3 candidates kept, plus those
# with a probe still waiting (P6-412).
if (( PUBLISH )); then
    repo="$(echo "$URL" | sed -E 's#(git@github.com:|https://github.com/)##; s#\.git$##')"
    last=$(gh api "repos/$repo/releases?per_page=50" --jq '[.[].tag_name | select(startswith("os-")) | ltrimstr("os-") | tonumber] | max')
    hub="${CYBER_HUB_REPO:-Adriancu91/Cyber-hub}"
    # P6-485: the letter after the last one ever used (the releases + the hub's table of candidates), not the first free
    # one: `cand-708a` was given again after the old one had been deleted, two versions under one name.
    tag=$({ gh api "repos/$repo/releases?per_page=100" --jq '.[].tag_name'
            gh api "repos/$hub/contents/laborator-tuf/teste-os.md" -H "Accept: application/vnd.github.raw"
          } 2>> "$LOG" | "$HERE/tools/candidati-de-sters.py" --nume "$last") || { say "publicarea cand-$last a picat: niciun nume"; exit 1; }
    gh release create "$tag" --repo "$repo" --target "$SHA" --prerelease --title "$tag (candidat de placa)" \
        --notes "Candidat de placa, NU Release: setul de siguranta al placii a trecut pe TUF (${#PASSED[@]} scenarii, ${DUR} s). CI-ul complet urmeaza; os-NNN il inlocuieste." \
        "$REL"/* >> "$LOG" 2>&1 || { say "publicarea $tag a picat"; exit 1; }
    say "publicat $tag"
    # P6-412 (C191-3, SG-3): a candidate whose probe still waits is never deleted. Kept: the newest 3, every `cand-` in
    # docs/RELEASES_PASTRATE.md, every candidate of an open `CERERE DE PROBĂ` in the hub state. The choice is made by
    # tools/candidati-de-sters.py; if the hub state or the list cannot be read, nothing is deleted.
    # P6-TUF-120: also kept, the candidates the board queue needs (placa/coada-os.md + coada-os-stare.md in the hub): the one
    # the board last started, the newest row's, every unfinished row's. On 23 Dec `cand-801d` was deleted under a running board.
    # P6-485: newest PUBLISHED first, whatever order GitHub lists them in (on 15 Dec the candidate just published was
    # gone minutes later, while two older ones and a draft stayed); a draft takes no place among the 3 and is never deleted here.
    keep_dir="$(mktemp -d)"
    if gh api "repos/$hub/contents/stare/cyber-universe.md" -H "Accept: application/vnd.github.raw" > "$keep_dir/stare.md" 2>> "$LOG" \
        && gh api "repos/$hub/contents/placa/coada-os.md" -H "Accept: application/vnd.github.raw" > "$keep_dir/coada.md" 2>> "$LOG" \
        && gh api "repos/$hub/contents/placa/coada-os-stare.md" -H "Accept: application/vnd.github.raw" > "$keep_dir/coada-stare.md" 2>> "$LOG" \
        && git -C "$WORK/repo" show "origin/main:docs/RELEASES_PASTRATE.md" > "$keep_dir/pastrate.md" 2>> "$LOG" \
        && gh api "repos/$repo/releases?per_page=100" \
            --jq '[.[] | select(.draft | not) | select(.tag_name | startswith("cand-"))] | sort_by(.published_at) | reverse | .[] | "\(.tag_name) \(.target_commitish)"' > "$keep_dir/cand.txt" 2>> "$LOG"; then
        "$HERE/tools/candidati-de-sters.py" --stare "$keep_dir/stare.md" --pastrate "$keep_dir/pastrate.md" \
            --coada "$keep_dir/coada.md" --coada-stare "$keep_dir/coada-stare.md" < "$keep_dir/cand.txt" |
            while read -r old; do gh release delete "$old" --repo "$repo" --yes --cleanup-tag >> "$LOG" 2>&1 && say "sters $old (nu e printre ultimii 3, nici pastrat, nici cu proba in asteptare)"; done
    else
        say "starea din hub / coada placii / lista pastrata / lista candidatilor nu s-a putut citi: nu sterg niciun candidat"
    fi
    rm -rf "$keep_dir"
fi
exit 0
