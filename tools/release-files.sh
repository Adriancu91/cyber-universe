#!/usr/bin/env bash
# Gathers the files of a release (P6-07) in build/release/: the files of variant B of docs/USB.md (flat names), the
# whole stick image, VERSIUNE (the commit) and SHA256SUMS. Run after `tools/build.sh --usb`.
#   tools/release-files.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/build/iso-normal"
OUT="$ROOT/build/release"
rm -rf "$OUT" && mkdir -p "$OUT"
cp "$SRC/EFI/BOOT/BOOTX64.EFI" "$SRC/boot/kernel" "$SRC/boot/initrd.tar" "$SRC/boot/limine/limine.conf" \
   "$SRC/boot/limine/limine-uefi-cd.bin" "$OUT/"
cp "$ROOT/build/cyber-universe-usb.img" "$OUT/"
# The write marker (P6-08): copied to the stick's root (variant B), it lets /bin/actualizeaza update the stick.
printf 'Cyber Universe: sistemul poate scrie pe acest stick (comanda actualizeaza).\n' > "$OUT/cyber.rw"
{
    echo "commit $(git -C "$ROOT" rev-parse HEAD)"
    echo "data $(date -u +%Y-%m-%dT%H:%M:%SZ)"
} > "$OUT/VERSIUNE"
# P6-40 (C-52): the normal kernel must not be able to write to a graphics card (no `gpu-scrie` adapters inside).
if grep -q "gardul Bus Master" "$OUT/kernel"; then
    echo "[release] EROARE: nucleul normal contine adaptoarele gpu-scrie"; exit 1
fi
FILES=(BOOTX64.EFI kernel initrd.tar limine.conf limine-uefi-cd.bin cyber.rw cyber-universe-usb.img VERSIUNE)
# P6-41 (C-53): the Windows script of the automatic loop, next to the files it copies.
cp "$ROOT/tools/windows/bucla-automata.ps1" "$OUT/"
FILES+=(bucla-automata.ps1)
# The TEST STICK of the I6 window (`tools/build.sh --gpu-scrie --usb`), when built: its kernel and its whole image.
GS="$ROOT/build/iso-gpu-scrie/boot/kernel"
if [[ -f "$GS" && -f "$ROOT/build/cyber-universe-gpu-scrie-usb.img" ]]; then
    grep -q "gardul Bus Master" "$GS" || { echo "[release] EROARE: nucleul gpu-scrie nu are adaptoarele"; exit 1; }
    cp "$GS" "$OUT/kernel-gpu-scrie"
    cp "$ROOT/build/cyber-universe-gpu-scrie-usb.img" "$OUT/"
    FILES+=(kernel-gpu-scrie cyber-universe-gpu-scrie-usb.img)
    # P6-84 (C-114): the single test stick without Rufus: every file of the test image's FAT partition + VERSIUNE, to be
    # copied over the root of a large FAT32 stick (variant B); Adrian adds firmware/, kronos/ and github.token once.
    ONE="$(mktemp -d)"
    MTOOLS_SKIP_CHECK=1 mcopy -s -i "$ROOT/build/cyber-universe-gpu-scrie-usb.img@@1M" ::/ "$ONE/"
    cp "$OUT/VERSIUNE" "$ONE/VERSIUNE"
    cp "$ROOT/tools/windows/STICK-TEST-CITESTE.txt" "$ONE/CITESTE.txt"
    [[ -f "$ONE/EFI/BOOT/BOOTX64.EFI" && -f "$ONE/boot/kernel" && -f "$ONE/cyber.rw" ]] || { echo "[release] EROARE: stick-test-complet incomplet"; exit 1; }
    cmp -s "$ONE/boot/kernel" "$GS" || { echo "[release] EROARE: stick-test-complet nu are nucleul gpu-scrie"; exit 1; }
    ( cd "$ONE" && zip -q -X -r "$OUT/stick-test-complet.zip" . )
    rm -rf "$ONE"
    FILES+=(stick-test-complet.zip)
fi
# P6-TUF-25: the manifest of the release (versiune = the number of the os-<N> tag; fel from the commit message:
# [securitate] or [mare], otherwise mica) and the signature over SHA256SUMS, when the CI has the signing key.
if [[ -n "${VERSIUNE_OS:-}" ]]; then
    FEL="mica"
    [[ "${MESAJ_COMMIT:-}" == *"[mare]"* ]] && FEL="mare"
    [[ "${MESAJ_COMMIT:-}" == *"[securitate]"* ]] && FEL="securitate"
    NOTE="$(printf '%s' "${MESAJ_COMMIT:-}" | head -n1 | tr -d '"\\' | cut -c1-120)"
    # P6-550: what changed since the last official release, from the titles of the code commits (a nightly run has no commit
    # message of its own). Only words: `fel` still comes from the last commit's message alone, so what installs by itself
    # ([securitate]) is never widened here; without them the release is made all the same.
    SCHIMBARI="$(python3 "$ROOT/tools/ce-s-a-schimbat.py" || true)"
    [[ -n "$NOTE" || -z "$SCHIMBARI" ]] || NOTE="$(printf '%s' "$SCHIMBARI" | cut -c1-120)"
    printf 'versiune = %s\nfel = "%s"\nminim = 0\nnote = "%s"\nschimbari = "%s"\n' "$VERSIUNE_OS" "$FEL" "$NOTE" "$SCHIMBARI" > "$OUT/ACTUALIZARE.toml"
    FILES+=(ACTUALIZARE.toml)
fi
( cd "$OUT" && sha256sum "${FILES[@]}" > SHA256SUMS )
if [[ -n "${CHEIE_SEMNARE_ACTUALIZARI:-}" ]]; then
    KEYF="$(mktemp)"; trap 'rm -f "$KEYF"' EXIT
    printf '%s\n' "$CHEIE_SEMNARE_ACTUALIZARI" > "$KEYF"
    openssl dgst -sha256 -sign "$KEYF" -out "$OUT/SHA256SUMS.sig" "$OUT/SHA256SUMS"
    rm -f "$KEYF"
    echo "[release] SHA256SUMS semnat"
    # P6-573: the signature must check out with the public key the OS carries (boot/initrd/etc/cheie-actualizari.pub),
    # otherwise every OS would refuse this release: a secret and a key that do not match stop the release here.
    PUBF="$ROOT/boot/initrd/etc/cheie-actualizari.pub"
    if [[ -f "$PUBF" ]]; then
        PEMF="$(mktemp)"
        python3 "$ROOT/tools/cheie-pem.py" "$PUBF" > "$PEMF"
        if ! openssl dgst -sha256 -verify "$PEMF" -signature "$OUT/SHA256SUMS.sig" "$OUT/SHA256SUMS" > /dev/null; then
            rm -f "$PEMF"
            echo "[release] EROARE: semnatura nu se potriveste cu cheia publica din OS ($PUBF)"; exit 1
        fi
        rm -f "$PEMF"
        echo "[release] semnatura verificata cu cheia publica din OS"
    fi
else
    echo "[release] atentie: fara cheia de semnare (secretul CHEIE_SEMNARE_ACTUALIZARI), versiunea nu e semnata"
fi
echo "[release] $(ls "$OUT" | wc -l) fisiere in build/release/"
