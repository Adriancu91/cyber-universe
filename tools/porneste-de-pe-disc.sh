#!/usr/bin/env bash
# P6-TUF-116 (C-203, the bench for 3.4 / 3.5): boots a disk image in QEMU as the machine's ONLY disk (no ISO, no stick),
# the way the workstation will boot from its Kingston SSD, and checks the serial output.
#
#   tools/porneste-de-pe-disc.sh IMAGINE [--sata | --nvme | --usb] [--secunde N] [--scrie] [--stick IMG]
#                                [--astept TEXT]... [--nu TEXT]... [--jurnal FISIER]
#
#   --sata / --nvme  how the disk is attached (default: --sata, like the Kingston SSD of the workstation)
#   --usb            the image as the only USB stick instead (the way the OS boots today), to compare with the SSD
#   --secunde N      at most N seconds for every --astept line (default 90)
#   --scrie          the image is written to (default: snapshot, the image stays as it was)
#   --stick IMG      a USB stick next to the disk (snapshot), e.g. to compare with the boot from the stick
#   --astept TEXT    a line that must appear (in order does not matter); without any: "boot: pornit de pe disc"
#   --nu TEXT        a line that must NOT appear before the end (e.g. "PANIC")
#   --jurnal FISIER  where the serial output goes (default: a temporary file, printed on failure)
#
# Exit code 0 = every --astept line came, no --nu line. QEMU is stopped as soon as the last line comes.
# Needs: qemu-system-x86_64, OVMF (tools/env-check.sh --install). The ports lock is not needed: no network.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$ROOT/tools/qemu-common.sh"
die() { echo "[porneste-de-pe-disc] EȘUAT: $*" >&2; exit 1; }

IMG="" BUS=sata SECS=90 SNAP=on STICK="" LOG=""
want=() never=()
while (( $# )); do
    case "$1" in
        --sata) BUS=sata ;;
        --nvme) BUS=nvme ;;
        --usb) BUS=usb ;;
        --secunde) SECS="$2"; shift ;;
        --scrie) SNAP=off ;;
        --stick) STICK="$2"; shift ;;
        --astept) want+=("$2"); shift ;;
        --nu) never+=("$2"); shift ;;
        --jurnal) LOG="$2"; shift ;;
        -*) die "opțiune necunoscută: $1" ;;
        *) IMG="$1" ;;
    esac
    shift
done
[[ -f "$IMG" ]] || die "imaginea lipsește: ${IMG:-(nedată)}"
(( ${#want[@]} )) || want=("boot: pornit de pe disc")
find_ovmf || exit 1

W="$(mktemp -d)"; trap 'kill "$qpid" 2>/dev/null; rm -rf "$W"' EXIT
[[ -n "$LOG" ]] || LOG="$W/serial.log"
: > "$LOG"
cp "$OVMF_VARS_TEMPLATE" "$W/vars.fd"
args=(-machine q35 -m 2G -smp 2 -display none -no-reboot -nic none -serial "file:$LOG"
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" -drive "if=pflash,format=raw,file=$W/vars.fd"
    -drive "if=none,id=ssd,format=raw,snapshot=$SNAP,file=$IMG")
[[ -w /dev/kvm ]] && args+=(-enable-kvm -cpu host)
if [[ $BUS == nvme ]]; then
    args+=(-device nvme,serial=kingston-ssd,drive=ssd)
elif [[ $BUS == usb ]]; then
    args+=(-device qemu-xhci -device usb-storage,drive=ssd)
else
    args+=(-device ahci,id=sata -device ide-hd,drive=ssd,bus=sata.0,model=KINGSTON-SA400)
fi
[[ -n "$STICK" ]] && args+=(-device qemu-xhci -drive "if=none,id=stk,format=raw,snapshot=on,file=$STICK" -device usb-storage,drive=stk)

qemu-system-x86_64 "${args[@]}" > "$W/qemu.txt" 2>&1 & qpid=$!
deadline=$(( $(date +%s) + SECS ))
missing=("${want[@]}")
while :; do
    left=()
    for t in "${missing[@]}"; do grep -aqF -- "$t" "$LOG" || left+=("$t"); done
    missing=("${left[@]+"${left[@]}"}")
    for t in "${never[@]+"${never[@]}"}"; do
        grep -aqF -- "$t" "$LOG" && { tail -n 30 "$LOG" | tr -d '\033' >&2; die "a apărut: $t"; }
    done
    (( ${#missing[@]} == 0 )) && break
    kill -0 "$qpid" 2>/dev/null || { cat "$W/qemu.txt" >&2; tail -n 30 "$LOG" | tr -d '\033' >&2; die "QEMU s-a oprit înainte de: ${missing[0]}"; }
    (( $(date +%s) < deadline )) || { tail -n 30 "$LOG" | tr -d '\033' >&2; die "după $SECS s lipsește: ${missing[0]}"; }
    sleep 0.5
done
kill "$qpid" 2>/dev/null; wait "$qpid" 2>/dev/null
echo "[porneste-de-pe-disc] ok ($BUS): ${#want[@]} rânduri văzute, pornit doar de pe $(basename "$IMG")"
