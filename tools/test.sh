#!/usr/bin/env bash
# Automated headless tests: every scenario from tests/scenarios.txt is built and booted in QEMU.
#   tools/test.sh                 all scenarios
#   tools/test.sh boot log        only the named scenarios
#   tools/test.sh --no-build ...  reuse existing ISOs
#   CYBER_NET=1 tools/test.sh    also the scenarios marked `internet` (real web sites)
#   tools/test.sh --stress        5-minute stability test (tests/stress.txt), not run on every push
#   tools/test.sh --lungi [name]  scenarios too long for a CI part (tests/lungi.txt; P6-435 h), by hand or on TUF on request
#   tools/test.sh --shard K/N     only part K of N (CI runs the parts in parallel, P6-67); P6-156: parts of about the same
#                                 duration (tools/shard.py + tests/durate-ci.txt), else every N-th scenario
#   tools/test.sh --treapta T     P6-414: only the scenarios of a CI tier: oficiala = all but tests/istoric.txt, istoric = only
#                                 those; toate (default) = every scenario, as before. Combines with --shard (CI).
# Exit code: 0 = all passed, 1 = at least one failed.
set -uo pipefail
# P6-348 (C-181, TUF report): the same sort order and messages as on GitHub, whatever the system language.
export LC_ALL=C.UTF-8
source "$(dirname "${BASH_SOURCE[0]}")/qemu-common.sh"

BUILD_FIRST=1
SCENARIOS="$ROOT/tests/scenarios.txt"
TIMEOUT=60
ONLY=()
SHARD_K=1; SHARD_N=1
TIER=toate
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
    arg="${args[i]}"
    case "$arg" in
        --shard) i=$((i+1)); arg="--shard=${args[i]:-}" ;;
        --treapta) i=$((i+1)); arg="--treapta=${args[i]:-}" ;;
    esac
    case "$arg" in
        --shard=*)
            v="${arg#--shard=}"
            if [[ ! "$v" =~ ^([0-9]+)/([0-9]+)$ ]] || (( BASH_REMATCH[1] < 1 || BASH_REMATCH[1] > BASH_REMATCH[2] )); then
                echo "--shard cere K/N cu 1 <= K <= N (primit: '$v')" >&2; exit 2
            fi
            SHARD_K="${BASH_REMATCH[1]}"; SHARD_N="${BASH_REMATCH[2]}" ;;
        --treapta=*)
            TIER="${arg#--treapta=}"
            [[ "$TIER" =~ ^(oficiala|istoric|toate)$ ]] || { echo "--treapta cere oficiala, istoric sau toate (primit: '$TIER')" >&2; exit 2; } ;;
        --no-build) BUILD_FIRST=0 ;;
        --stress) SCENARIOS="$ROOT/tests/stress.txt"; TIMEOUT=420 ;;
        # P6-435 h: scenarios too long for a CI part (100 min), run by hand or on TUF on request.
        --lungi) SCENARIOS="$ROOT/tests/lungi.txt" ;;
        -*) echo "Opțiune necunoscută: $arg" >&2; exit 2 ;;
        *) ONLY+=("$arg") ;;
    esac
done

find_ovmf || exit 1
mkdir -p "$BUILD"
trim() { local s="$1"; s="${s#"${s%%[![:space:]]*}"}"; echo "${s%"${s##*[![:space:]]}"}"; }

passed=0; failed=0; skipped=0; failed_names=()
# P6-156: the names of this part, balanced by the measured CI durations; empty = fall back to every N-th scenario.
SHARD_NAMES=""
if (( SHARD_N > 1 )) && [[ "$SCENARIOS" == "$ROOT/tests/scenarios.txt" ]]; then
    SHARD_NAMES="$(python3 "$ROOT/tools/shard.py" "$SHARD_K/$SHARD_N" --treapta "$TIER" "$SCENARIOS" "$ROOT/tests/durate-ci.txt" 2>/dev/null | tr '\n' ' ')"
fi
# P6-414: the names of the tier (empty TIER_NAMES with a tier other than `toate` = stop: never run the wrong set silently).
TIER_NAMES=""
if [[ "$TIER" != toate ]]; then
    [[ "$SCENARIOS" == "$ROOT/tests/scenarios.txt" ]] || { echo "--treapta merge doar cu tests/scenarios.txt" >&2; exit 2; }
    TIER_NAMES="$(python3 "$ROOT/tools/shard.py" --nume --treapta "$TIER" "$SCENARIOS" 2>/dev/null | tr '\n' ' ')"
    [[ -n "$TIER_NAMES" ]] || { echo "treapta '$TIER': nicio lista de scenarii (tools/shard.py --nume)" >&2; exit 2; }
    if (( SHARD_N > 1 )) && [[ -z "$SHARD_NAMES" ]]; then
        echo "treapta '$TIER': impartirea pe parti a esuat (tools/shard.py)" >&2; exit 2
    fi
fi
# P6-476: the texts that name the Cyber-GPU revision follow kernel/Cargo.toml (read here apart from kernel/build.rs).
CYBER_GPU_REV="$(sed -n 's/^nvidia-ga104 = .*rev = "\([0-9a-f]\{7\}\)[0-9a-f]*".*/\1/p' "$ROOT/kernel/Cargo.toml")"
[[ -n "$CYBER_GPU_REV" ]] || { echo "kernel/Cargo.toml: lipseste rev-ul cyber-gpu" >&2; exit 2; }
index=0
while IFS='|' read -r name features ending expects screenshot qextra; do
    name="$(trim "$name")"
    [[ -z "$name" || "$name" == \#* ]] && continue
    if [[ -n "$TIER_NAMES" ]] && [[ " $TIER_NAMES" != *" $name "* ]]; then continue; fi
    index=$((index+1))
    if [[ -n "$SHARD_NAMES" ]]; then
        [[ " $SHARD_NAMES" == *" $name "* ]] || continue
    else
        (( (index - 1) % SHARD_N == SHARD_K - 1 )) || continue
    fi
    if (( ${#ONLY[@]} )) && [[ ! " ${ONLY[*]} " == *" $name "* ]]; then continue; fi
    features="$(trim "$features")"; ending="$(trim "$ending")"
    expects="$(trim "$expects")"; screenshot="$(trim "${screenshot:-}")"; qextra="$(trim "${qextra:-}")"

    echo "== scenariu: $name"
    # `internet` in the QEMU column: the scenario talks to real web sites; it runs only with CYBER_NET=1 (CI).
    if [[ "$qextra" =~ (^|[[:space:]])internet($|[[:space:]]) ]]; then
        if [[ "${CYBER_NET:-}" != "1" ]]; then
            echo "[test] sarit: are nevoie de internet (CYBER_NET=1)"; skipped=$((skipped+1)); continue
        fi
        qextra="${qextra/internet/}"
    fi
    build_args=(--test); [[ -n "$features" ]] && build_args+=(--features "$features")
    iso="$BUILD/cyber-universe-test.iso"
    [[ -n "$features" ]] && iso="$BUILD/cyber-universe-test-$(echo "$features" | tr ',' '-').iso"
    if (( BUILD_FIRST )); then
        # P6-348 (C-181, TUF report point 4): CYBER_BUILD_LOCKS=DIR:M = at most M builds at once across parallel copies
        # (tools/candidat.sh), so a laptop running many QEMU does not overheat and the guests' clocks do not fall behind.
        build_cmd=("$ROOT/tools/build.sh" "${build_args[@]}")
        if [[ "${CYBER_BUILD_LOCKS:-}" == *:* ]]; then
            lockdir="${CYBER_BUILD_LOCKS%:*}"; nlocks="${CYBER_BUILD_LOCKS##*:}"
            build_cmd=(bash -c 'd=$1; n=$2; shift 2; while :; do for ((j = 0; j < n; j++)); do
                exec 9>"$d/build-$j.lock"; if flock -n 9; then "$@"; exit $?; fi; exec 9>&-; done; sleep 2; done' \
                _ "$lockdir" "$nlocks" "${build_cmd[@]}")
        fi
        if ! "${build_cmd[@]}" > "$BUILD/build-$name.log" 2>&1; then
            echo "[test] build eșuat:"; tail -30 "$BUILD/build-$name.log"
            failed=$((failed+1)); failed_names+=("$name"); continue
        fi
    fi

    # disk=NAME: the test disk is a fresh copy (build/NAME) marked for writing (fat32::WRITE_MARKER),
    # attached without snapshot; tools/after-<scenario>.sh then checks it.
    DISK_IMG=""
    if [[ "$qextra" =~ (^|[[:space:]])disk=([^[:space:]]+) ]]; then
        DISK_IMG="$BUILD/${BASH_REMATCH[2]}"
        disk_name="${BASH_REMATCH[2]}"
        qextra="${qextra/disk=${BASH_REMATCH[2]}/}"
        cp "$BUILD/disk.img" "$DISK_IMG"
        # P6-699: disk-mb=N = the same files on a bigger FAT32 disk of N MiB (the 38 MiB test disk is too small for a
        # whole copy aside, which keeps 64 MiB free).
        if [[ "$qextra" =~ (^|[[:space:]])disk-mb=([0-9]+) ]]; then
            mb="${BASH_REMATCH[2]}"; qextra="${qextra/disk-mb=$mb/}"
            rm -rf "$BUILD/disk-mb" && mkdir -p "$BUILD/disk-mb"
            MTOOLS_SKIP_CHECK=1 mcopy -s -n -i "$BUILD/disk.img@@1M" "::/*" "$BUILD/disk-mb/" </dev/null 2>/dev/null
            rm -f "$DISK_IMG" && truncate -s "$((mb + 2))M" "$DISK_IMG"
            printf 'label: gpt\nstart=2048, size=%sM, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' "$mb" | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$DISK_IMG"
            PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERDISK --offset 2048 "$DISK_IMG" $((mb * 1024)) >/dev/null 2>&1
            MTOOLS_SKIP_CHECK=1 mcopy -s -i "$DISK_IMG@@1M" "$BUILD/disk-mb"/* ::/
        fi
        echo "scriere permisa" > "$BUILD/cyber.rw"
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$BUILD/cyber.rw" ::/cyber.rw
        # tests/disk/<name>/ (if it exists) holds extra files for this disk, e.g. saved settings.
        # P6-TUF-95: links to folders (the K.G.B. test files of office/kgb, not copied twice) are followed: mcopy
        # skips them, so the folder goes through a copy with the links resolved first.
        extra="$ROOT/tests/disk/${disk_name%.img}"
        if [[ -d "$extra" ]]; then
            if [[ -n "$(find "$extra" -type l -print -quit)" ]]; then
                rm -rf "$BUILD/disk-extra" && cp -rL "$extra" "$BUILD/disk-extra" && extra="$BUILD/disk-extra"
            fi
            MTOOLS_SKIP_CHECK=1 mcopy -o -s -i "$DISK_IMG@@1M" "$extra"/* ::/
        fi
    fi
    # sata=NAME (P6-394): the SATA disk is build/NAME itself (made by build.sh for this scenario), not a copy of the
    # test disk; attached without snapshot so tools/after-<scenario>.sh can look at it.
    if [[ "$qextra" =~ (^|[[:space:]])sata=([^[:space:]]+) ]]; then
        DISK_IMG="$BUILD/${BASH_REMATCH[2]}"
        qextra="${qextra/sata=${BASH_REMATCH[2]}/}"
    fi
    export DISK_IMG
    # porneste-sata (P6-551): the firmware starts from the SATA disk, not from the CD.
    SATA_BOOT=0
    if [[ "$qextra" =~ (^|[[:space:]])porneste-sata([[:space:]]|$) ]]; then SATA_BOOT=1; qextra="${qextra/porneste-sata/}"; fi
    # stick=NAME (P6-TUF-81): also a USB stick, a fresh copy of the test disk with cyber.rw (build/NAME), attached
    # without snapshot so tools/after-<scenario>.sh can look at it.
    STICK_IMG=""
    if [[ "$qextra" =~ (^|[[:space:]])stick=([^[:space:]]+) ]]; then
        STICK_IMG="$BUILD/${BASH_REMATCH[2]}"
        qextra="${qextra/stick=${BASH_REMATCH[2]}/}"
        cp "$BUILD/disk.img" "$STICK_IMG"
        echo "scriere permisa" > "$BUILD/cyber.rw"
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" "$BUILD/cyber.rw" ::/cyber.rw
        # P6-423: tests/disk/<name>/ (if it exists) holds extra files for the stick too, as for disk=.
        extra="$ROOT/tests/disk/${BASH_REMATCH[2]%.img}"
        if [[ -d "$extra" ]]; then
            MTOOLS_SKIP_CHECK=1 mcopy -o -s -i "$STICK_IMG@@1M" "$extra"/* ::/
        fi
        # P6-765: tools/stick-<scenario>.sh (if it exists) shapes the fresh stick before QEMU starts (e.g. a cut rename).
        if [[ -x "$ROOT/tools/stick-$name.sh" ]]; then
            "$ROOT/tools/stick-$name.sh" "$STICK_IMG" || echo "[test] stick-$name.sh a esuat"
        fi
        # P6-423: put in front, so a `keys=` at the end (cut off below with everything after it) does not take it away.
        qextra=" -device qemu-xhci -drive if=none,id=stk,format=raw,snapshot=off,file=$STICK_IMG -device usb-storage,drive=stk $qextra"
    fi
    export STICK_IMG
    # timeout=N: this scenario needs longer than the default (e.g. the whole simulated GPU chain, P6-56).
    stimeout="$TIMEOUT"
    if [[ "$qextra" =~ (^|[[:space:]])timeout=([0-9]+) ]]; then
        stimeout="${BASH_REMATCH[2]}"
        qextra="${qextra/timeout=${BASH_REMATCH[2]}/}"
    fi
    mapfile -t ARGS < <(qemu_args "$iso")
    QARGS=(); skip=0
    for a in "${ARGS[@]}"; do
        if (( skip )); then skip=0; continue; fi
        if [[ "$a" == "-cdrom" ]]; then skip=1; continue; fi
        (( SATA_BOOT )) && [[ "$a" == ide-hd,drive=sata0,* ]] && a="$a,bootindex=0"
        QARGS+=("$a")
    done
    keys=""
    if [[ "$qextra" == *keys=* ]]; then keys="${qextra#*keys=}"; qextra="${qextra%%keys=*}"; fi
    mon=""
    if [[ "$qextra" == *mon=* ]]; then mon="${qextra#*mon=}"; qextra="${qextra%%mon=*}"; fi
    qextra="${qextra//\{BUILD\}/$BUILD}"   # {BUILD} = the build directory (for disk images)
    expects="${expects//\{CYBER_GPU_REV\}/$CYBER_GPU_REV}"   # P6-476: the rev pinned in kernel/Cargo.toml
    # shellcheck disable=SC2206
    [[ -n "$qextra" ]] && QARGS+=($qextra)
    PY=(--iso "$iso" --log "$BUILD/serial-$name.log" --timeout "$stimeout" --expect-exit "$ending")
    IFS=$'\n' read -r -d '' -a lines < <(echo "$expects" | sed 's/;;/\n/g' && printf '\0')
    for l in "${lines[@]}"; do l="$(trim "$l")"; [[ -n "$l" ]] && PY+=(--expect "$l"); done
    if [[ "$screenshot" == *@* ]]; then   # file@line: take it when the kernel prints that line
        PY+=(--screenshot "$ROOT/${screenshot%%@*}" --screenshot-when "${screenshot#*@}")
    elif [[ -n "$screenshot" ]]; then
        PY+=(--screenshot "$ROOT/$screenshot")
    fi
    [[ -n "$keys" ]] && PY+=(--keys "$keys")
    [[ -n "$mon" ]] && PY+=(--monitor "$mon")

    ok=0
    helper=""
    if [[ -x "$ROOT/tools/before-$name.sh" ]]; then   # a helper the scenario talks to (e.g. a test DNS server)
        "$ROOT/tools/before-$name.sh" & helper=$!
        sleep 0.5
    fi
    python3 "$ROOT/tools/qemutest.py" "${PY[@]}" -- "${QARGS[@]}" && ok=1
    # P6-509: `# asteapta: N` in before-<scenario>.sh = the helper ends by itself: it gets up to N s after QEMU ended
    # (a loaded machine would otherwise kill it before its last line). The others are servers and are stopped at once.
    if [[ -n "$helper" ]]; then
        grace="$(sed -n 's/^# asteapta: \([0-9][0-9]*\).*/\1/p' "$ROOT/tools/before-$name.sh")"
        for (( i = 0; i < ${grace:-0} * 10; i++ )); do kill -0 "$helper" 2>/dev/null || break; sleep 0.1; done
    fi
    if [[ -n "$helper" ]]; then kill "$helper" 2>/dev/null; wait "$helper" 2>/dev/null; fi
    if (( ok )) && [[ -x "$ROOT/tools/after-$name.sh" ]]; then
        "$ROOT/tools/after-$name.sh" "$DISK_IMG" || ok=0
    fi
    if (( ok )); then
        passed=$((passed+1))
    else
        failed=$((failed+1)); failed_names+=("$name")
    fi
done < "$SCENARIOS"

(( SHARD_N > 1 )) && echo "== partea $SHARD_K/$SHARD_N din scenarii$([[ -n "$SHARD_NAMES" ]] && echo " (impartite dupa durata, tools/shard.py)")"
[[ "$TIER" != toate ]] && echo "== treapta CI: $TIER (tests/istoric.txt, P6-414)"
echo "== rezultat: $passed trecute, $failed eșuate${failed_names:+ (${failed_names[*]})}$( (( skipped )) && echo ", $skipped sarite (fara internet)")"
(( failed == 0 && passed > 0 ))
