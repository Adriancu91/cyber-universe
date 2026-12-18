#!/usr/bin/env bash
# P6-TUF-116 (C-203, 3.5 "the OS installed on the Kingston SSD, booting from it"): the QEMU bench for the boot from
# the SSD, before the OS writes anything on the real disk. The normal build (not the test kernel), its stick image
# used as the machine's only disk, on SATA (like the Kingston SA400 of the workstation) and on NVMe:
#   - UEFI starts Limine from the disk, Limine starts the kernel ("boot: pornit de pe disc");
#   - the kernel finds its own partition and may write on it (cyber.rw: "discul propriu, scriere permisa");
#   - the desktop comes up, with no panic.
# What the OS still says it misses without a stick is printed at the end (today: the settings and keys live on /usb).
#
#   tools/banc-ssd.sh            build (tools/build.sh --usb) + both boots
#   tools/banc-ssd.sh --fara-build   the image already in build/ (cyber-universe-usb.img)
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMG="$ROOT/build/cyber-universe-usb.img"
die() { echo "[banc-ssd] EȘUAT: $*"; exit 1; }
if [[ "${1:-}" != "--fara-build" ]]; then
    "$ROOT/tools/build.sh" --usb > "$ROOT/build/banc-ssd-build.log" 2>&1 || { tail -20 "$ROOT/build/banc-ssd-build.log"; die "build"; }
fi
[[ -f "$IMG" ]] || die "lipsește $IMG"
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
expect=(--astept "boot: pornit de pe disc" --astept "discul propriu, scriere permisa" --astept "desktop: pornit" --nu "PANIC")
for bus in sata nvme; do
    "$ROOT/tools/porneste-de-pe-disc.sh" "$IMG" --$bus --secunde 120 --jurnal "$W/$bus.log" "${expect[@]}" || die "pornirea de pe $bus"
done
echo "[banc-ssd] fără stick, OS-ul spune:"
grep -ahE "WARN|ERR" "$W/sata.log" | sed 's/^\[[^]]*\] */  /' | sort -u
echo "[banc-ssd] ok: imaginea normală pornește singură de pe SSD (SATA și NVMe), cu discul propriu montat și desktopul"
