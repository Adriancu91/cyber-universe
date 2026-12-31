#!/usr/bin/env bash
# Builds the kernel and a UEFI-bootable ISO.
#   tools/build.sh           -> build/cyber-universe.iso
#   tools/build.sh --test    -> build/cyber-universe-test.iso (kernel built with the `qemu-test` feature)
#   tools/build.sh --usb     -> also build/cyber-universe-usb.img, to write on a USB stick (docs/USB.md)
#   tools/build.sh --gpu-scrie --usb
#                            -> build/cyber-universe-gpu-scrie{.iso,-usb.img}: the TEST STICK of the I6 window (P6-40, C-52),
#                               whose `gpu i6 --scrie` may write to the graphics card (only with Adrian, after `DA`)
#   tools/build.sh --test --features "test-panic"
#                            -> build/cyber-universe-test-test-panic.iso (extra scenario features)
set -euo pipefail
# P6-348 (C-181, TUF report): the same file order everywhere (the shell sorts `*` by the system language).
export LC_ALL=C.UTF-8

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD="$ROOT/build"

LIMINE_VERSION="v12.9.4"   # docs/DECISIONS.md, D-004a
LIMINE_SHA256="847334bc4bc142de996fbd132806b89ed73ac9ab34dbc1e90cfebf1fcc68c2b1"
LIMINE_URL="https://github.com/limine-bootloader/limine/releases/download/${LIMINE_VERSION}/limine-binary.tar.gz"

MODE="normal"
USB=0
FEATURES=()
ISO_NAME="cyber-universe.iso"
EXTRA_FEATURES=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --test) MODE="test"; shift ;;
        --usb) USB=1; shift ;;
        --features) EXTRA_FEATURES="$2"; shift 2 ;;
        --gpu-scrie) MODE="gpu-scrie"; shift ;;
        *) echo "Opțiune necunoscută: $1" >&2; exit 2 ;;
    esac
done
if [[ "$MODE" == "gpu-scrie" ]]; then
    FEATURES=(--features "gpu-scrie")
    ISO_NAME="cyber-universe-gpu-scrie.iso"
elif [[ "$MODE" == "test" ]]; then
    FEATURES=(--features "qemu-test${EXTRA_FEATURES:+,$EXTRA_FEATURES}")
    ISO_NAME="cyber-universe-test.iso"
    if [[ -n "$EXTRA_FEATURES" ]]; then
        SUFFIX="$(echo "$EXTRA_FEATURES" | tr ',' '-')"
        MODE="test-$SUFFIX"
        ISO_NAME="cyber-universe-test-$SUFFIX.iso"
    fi
fi

mkdir -p "$BUILD"

# 1. Limine (downloaded once, verified by checksum)
LIMINE_DIR="$BUILD/limine-$LIMINE_VERSION"
if [[ ! -f "$LIMINE_DIR/BOOTX64.EFI" ]]; then
    echo "[build] Descarc Limine $LIMINE_VERSION..."
    TMP="$BUILD/limine-download.tar.gz"
    curl -fsSL -o "$TMP" "$LIMINE_URL"
    echo "$LIMINE_SHA256  $TMP" | sha256sum -c --quiet - || { echo "[build] EROARE: suma SHA-256 Limine nu corespunde"; exit 1; }
    rm -rf "$LIMINE_DIR" && mkdir -p "$LIMINE_DIR"
    tar -xzf "$TMP" -C "$LIMINE_DIR" --strip-components=1
    rm -f "$TMP"
fi

# 2. Kernel
echo "[build] Construiesc nucleul ($MODE)..."
( cd "$ROOT/kernel" && cargo build --release "${FEATURES[@]}" --target-dir "$BUILD/target-$MODE" )
KERNEL="$BUILD/target-$MODE/x86_64-unknown-none/release/cyber_kernel"

# 2b. User programs (user/src/bin/*.rs), put in the initrd
echo "[build] Construiesc programele utilizator..."
( cd "$ROOT/user" && cargo build --release --target-dir "$BUILD/target-user" )
USER_BIN="$BUILD/target-user/x86_64-cyber-user/release"
# P6-TUF-86: the office programs built on K.G.B. crates (office/, its own Cargo settings), also put in /bin.
echo "[build] Construiesc programele office (K.G.B.)..."
( cd "$ROOT/office/kgb-proba" && cargo build --release --target-dir "$BUILD/target-office" )
OFFICE_BIN="$BUILD/target-office/x86_64-cyber-user/release"
OFFICE_PROGRAMS=(kgb-proba)
# P6-TUF-89 (D-018): the programs built with Rust's real std (std-cyber/, tools/std-cyber.sh).
# P6-505: the big proofs (kgb-std, calc-std, pdf-std: 25 MB of typst) only in the image of their own scenario. The root
# is copied from the initrd into memory at every start, and nothing else starts them.
STD_PROGRAMS=(hello-std)
for p in kgb-std calc-std pdf-std office-std; do
    if [[ ",$EXTRA_FEATURES," == *",test-$p,"* ]]; then STD_PROGRAMS+=("$p"); fi
    # P6-TUF-122: the sheets round trip (scenario `foi`) runs office-std's `foi` mode, not its tests.
    if [[ $p == office-std && ",$EXTRA_FEATURES," == *",test-foi,"* ]]; then STD_PROGRAMS+=("$p"); fi
done
"$ROOT/tools/std-cyber.sh" "${STD_PROGRAMS[@]}"
# P6-553: the starter of the OS's own disk, put there by `instaleaza-os` (/etc/pornitor.efi in the initrd).
echo "[build] Construiesc pornitorul..."
"$ROOT/tools/pornitor.sh"
PROGRAMS=()
# Programs named mod_* belong to modules (modules/*/module.toml), not to /bin.
for src in "$ROOT"/user/src/bin/*.rs; do
    name="$(basename "$src" .rs)"
    [[ "$name" == mod_* ]] || PROGRAMS+=("$name")
done

# 3. ISO tree
ISO_ROOT="$BUILD/iso-$MODE"
rm -rf "$ISO_ROOT"
mkdir -p "$ISO_ROOT/boot/limine" "$ISO_ROOT/EFI/BOOT"
cp "$KERNEL" "$ISO_ROOT/boot/kernel"
cp "$ROOT/boot/limine/limine.conf" "$ISO_ROOT/boot/limine/"
# initrd: the root file system (ramfs) = boot/initrd/ + the programs in /bin, as a ustar archive
INITRD_ROOT="$BUILD/initrd-$MODE"
rm -rf "$INITRD_ROOT" && mkdir -p "$INITRD_ROOT/bin"
cp -r "$ROOT/boot/initrd/." "$INITRD_ROOT/"
for p in "${PROGRAMS[@]}"; do cp "$USER_BIN/$p" "$INITRD_ROOT/bin/$p"; done
for p in "${OFFICE_PROGRAMS[@]}"; do cp "$OFFICE_BIN/$p" "$INITRD_ROOT/bin/$p"; done
for p in "${STD_PROGRAMS[@]}"; do cp "$BUILD/std-cyber/bin/$p" "$INITRD_ROOT/bin/$p"; done
cp "$BUILD/pornitor.efi" "$INITRD_ROOT/etc/pornitor.efi"
# Trusted web roots (tools/roots.py, Mozilla list) -> /etc/certs, looked up by name by /bin/fetch.
mkdir -p "$INITRD_ROOT/etc/certs"
# P6-TUF-25: the `update` (and P6-TUF-26 `magazin`) scenario's OS trusts the TEST signing key of tools/update-test-server.py (never a real build).
if [[ ",$EXTRA_FEATURES," == *",test-update,"* || ",$EXTRA_FEATURES," == *",test-magazin,"* ]]; then
    python3 "$ROOT/tools/update-test-server.py" --cheie > "$INITRD_ROOT/etc/cheie-actualizari.pub"
fi
cp "$ROOT"/boot/certs/*.[0-9] "$INITRD_ROOT/etc/certs/"
( cd "$INITRD_ROOT" && tar --format=ustar --owner=0 --group=0 --sort=name -cf "$ISO_ROOT/boot/initrd.tar" * )
echo "    module_path: boot():/boot/initrd.tar" >> "$ISO_ROOT/boot/limine/limine.conf"

# Test disk build/disk.img: GPT, one FAT32 partition = boot/disk/ + a 100 KiB file and its checksum.
# QEMU attaches it as a SATA disk (AHCI driver, /disk). Builds with the `test-disk` feature also carry it
# inside the ISO (read from memory); the normal build does not, because Limine needs ~13 s in QEMU
# without acceleration to load 40 MiB.
DISK_ROOT="$BUILD/disk-$MODE"
rm -rf "$DISK_ROOT" && mkdir -p "$DISK_ROOT"
cp -r "$ROOT/boot/disk/." "$DISK_ROOT/"
# Module packages (modules/<name>/ -> pachete/<name>.cum) for the module manager tests.
mkdir -p "$DISK_ROOT/pachete"
for m in "$ROOT"/modules/*/; do
    "$ROOT/tools/mkmodule.sh" "$m" "$USER_BIN" "$DISK_ROOT/pachete/$(basename "$m").cum"
done
# P6-TUF-27: the test module of the `drepturi-aplicatii` scenario (and its version 2 that asks for more), only on that disk.
if [[ ",$EXTRA_FEATURES," == *",test-drepturi,"* ]]; then
    for m in "$ROOT"/tests/modules/*/; do
        "$ROOT/tools/mkmodule.sh" "$m" "$USER_BIN" "$DISK_ROOT/pachete/$(basename "$m").cum"
    done
fi
python3 - "$DISK_ROOT/docs" <<'PY'
import os, sys
os.makedirs(sys.argv[1], exist_ok=True)  # boot/disk/docs/ is empty in git, so it may not exist
data = bytes(((i * 7) ^ (i >> 8)) & 0xFF for i in range(100 * 1024))
h = 0xcbf29ce484222325  # FNV-1a 64
for b in data:
    h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
open(sys.argv[1] + "/mare.bin", "wb").write(data)
open(sys.argv[1] + "/mare.fnv", "w").write(f"{h:016x}\n")
PY
# P6-27/P6-28: the tiny KGR1 model (tools/kgr-mini.py) only on the disks of the Kronos engine scenarios, so the other
# scenarios keep listing the same files.
if [[ ",$EXTRA_FEATURES," == *",test-kronos-"* ]]; then
    mkdir -p "$DISK_ROOT/kronos" && cp "$ROOT"/tests/kronos/* "$DISK_ROOT/kronos/"
    # P6-450 (C-198 step 1.5): the fixed places of `kronos --note-kronos <dosar>` (NOTE_FILES), filled with the two small
    # exam texts: romana = validare, validare_web, validare; examen_bpb = validare; cod / fabule = validare_web;
    # numere = validare. `note-lipsa` has no fabule (the whole line of notes must be refused).
    for d in note note-lipsa; do
        n="$DISK_ROOT/kronos/$d"
        mkdir -p "$n/validare/1" "$n/validare/2" "$n/validare/3" "$n/examen_bpb" "$n/martori/cod" "$n/martori/numere" "$n/martori/fabule"
        cp "$ROOT/tests/kronos/validare.txt" "$n/validare/1/validare_curata.txt"
        cp "$ROOT/tests/kronos/validare_web.txt" "$n/validare/2/validare_curata.txt"
        cp "$ROOT/tests/kronos/validare.txt" "$n/validare/3/validare_curata.txt"
        cp "$ROOT/tests/kronos/validare.txt" "$n/examen_bpb/validare.txt"
        cp "$ROOT/tests/kronos/validare_web.txt" "$n/martori/cod/validare.txt"
        cp "$ROOT/tests/kronos/validare.txt" "$n/martori/numere/validare.txt"
        if [[ $d == note ]]; then cp "$ROOT/tests/kronos/validare_web.txt" "$n/martori/fabule/validare.txt"; fi
    done
    # P6-38 (C-46): which model `kronos` picks: copies of the tiny model under the names of the real ones (their
    # built-in SHA-256 must refuse them), with an earlier name (a.kgr) that must not win.
    # P6-60 (C-82): #513 before #477 before #459.
    mkdir -p "$DISK_ROOT/kronos-513" "$DISK_ROOT/kronos-477" "$DISK_ROOT/kronos-459"
    for f in a.kgr kronos_459_q8_0.kgr kronos_477_q8_0.kgr kronos_513_q8_0.kgr; do cp "$ROOT/tests/kronos/mini-q8.kgr" "$DISK_ROOT/kronos-513/$f"; done
    for f in a.kgr kronos_459_q8_0.kgr kronos_477_q8_0.kgr; do cp "$ROOT/tests/kronos/mini-q8.kgr" "$DISK_ROOT/kronos-477/$f"; done
    for f in a.kgr kronos_459_q8_0.kgr; do cp "$ROOT/tests/kronos/mini-q8.kgr" "$DISK_ROOT/kronos-459/$f"; done
    # P6-387: `kronos-rezumat` opens Kronos from the editor (Ctrl+R) without --model, so it takes "the first .kgr" of
    # /disk/kronos, and mcopy -s copies in the host's readdir order (ext4 hash order differs between machines): on the
    # CI runner of run 616 that was mini-f32.kgr (no real tokenizer) instead of mic_q8_0.kgr. Only one model there.
    # P6-734: the same for kronos-fereastra (its "Modele Kronos" launcher and "Rezuma un document" start Kronos without
    # --model): on the CI runner of run 53020147699 mini-f32.kgr came first, Kronos did not start, the list never came.
    if [[ ",$EXTRA_FEATURES," == *",test-kronos-rezumat,"* || ",$EXTRA_FEATURES," == *",test-kronos-fereastra,"* ]]; then
        find "$DISK_ROOT/kronos" -maxdepth 1 -iname '*.kgr' ! -name 'mic_q8_0.kgr' -delete
    fi
fi
# P6-481 (C-198 step 1.5): a disk as the workstation's for `run kronos ... --note-kronos` (scenario kronos-note-mare,
# `sata=note-mare.img`): a model with #513's real sizes and file size (374 MiB, tools/kgr-mare.py) and the seven texts in
# their fixed places; `examen_bpb` is longer than two whole windows of 512 tokens, the others are short.
if [[ ",$EXTRA_FEATURES," == *",test-kronos-note-mare,"* ]]; then
    BIG="$BUILD/note-mare.img"; BIGDIR="$BUILD/note-mare"
    rm -rf "$BIG" "$BIGDIR" && mkdir -p "$BIGDIR/antrenare/punct-513"
    # P6-642 (C-210 A5): with test-kronos-note-mare-16 the model has the shape of #513 grown with --mareste-16 (16 x 768,
    # 482 MiB) and all 16 layers are computed (tests/lungi.txt, ~40 min without KVM); the disk grows with it.
    NM_IN_FILE=12; NM_LAYERS="${CYBER_NOTE_MARE_STRATURI:-1}"; NM_DISK=420
    if [[ ",$EXTRA_FEATURES," == *",test-kronos-note-mare-16,"* ]]; then NM_IN_FILE=16; NM_LAYERS=16; NM_DISK=560; fi
    python3 "$ROOT/tools/kgr-mare.py" "$ROOT/tests/kronos/mic_f32.kgr" "$BIGDIR/antrenare/punct-513/model_513_pas_481.kgr" "$NM_LAYERS" "$NM_IN_FILE"
    for d in validare/1 validare/2 validare/3 examen_bpb martori/cod martori/numere martori/fabule; do mkdir -p "$BIGDIR/antrenare/$d"; done
    for i in 1 2 3; do cp "$ROOT/tests/kronos/validare_web.txt" "$BIGDIR/antrenare/validare/$i/validare_curata.txt"; done
    for d in cod numere fabule; do cp "$ROOT/tests/kronos/validare_web.txt" "$BIGDIR/antrenare/martori/$d/validare.txt"; done
    for i in 1 2 3 4; do cat "$ROOT/tests/kronos/validare.txt"; done > "$BIGDIR/antrenare/examen_bpb/validare.txt"
    echo "scriere permisa" > "$BIGDIR/cyber.rw"
    truncate -s "${NM_DISK}M" "$BIG"
    printf 'label: gpt\nstart=2048, size=%dM, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' $((NM_DISK - 2)) | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$BIG"
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 8 -n CYBERDATE --offset 2048 "$BIG" $(((NM_DISK - 2) * 1024)) >/dev/null 2>&1
    MTOOLS_SKIP_CHECK=1 mcopy -s -i "$BIG@@1M" "$BIGDIR"/* ::/
    rm -rf "$BIGDIR"
fi
# P6-62 (C-83): I14 in `gpu lant --sim` reads Kronos's tiny control model (random weights, hub vectori/) from the disk.
if [[ ",$EXTRA_FEATURES," == *",test-gpu-sim,"* ]]; then
    mkdir -p "$DISK_ROOT/kronos" && cp "$ROOT/tests/kronos/mic_q8_0.kgr" "$DISK_ROOT/kronos/"
    # P6-122 (C-158 point 3): the same tiny model with 24 layers (as many as #651), for `kronos-gpu-24`.
    python3 "$ROOT/tools/kgr-straturi.py" "$ROOT/tests/kronos/mic_q8_0.kgr" "$DISK_ROOT/kronos/mic24_q8_0.kgr" 24 >/dev/null
    # P6-121 (C-161 point 3): Kronos's golden step (hub integrare/kronos/pas_de_aur_mic/, S132) for `antrenare proba`,
    # taken from the cyber-gpu commit the kernel is built with (gpu-compute's tests/date/pas_de_aur_mic/, 3.4 MB).
    GC_DIR="$(cd "$ROOT/kernel" && cargo metadata --format-version 1 2>/dev/null | python3 -c 'import json,sys; d=json.load(sys.stdin); print(next(p["manifest_path"] for p in d["packages"] if p["name"]=="gpu-compute").rsplit("/",1)[0])' 2>/dev/null)"
    if [[ -n "$GC_DIR" && -f "$GC_DIR/tests/date/pas_de_aur_mic/reteta.json" ]]; then
        mkdir -p "$DISK_ROOT/antrenare" && cp -r "$GC_DIR/tests/date/pas_de_aur_mic" "$DISK_ROOT/antrenare/"
    else
        echo "[build] ATENTIE: pasul de aur (gpu-compute tests/date/pas_de_aur_mic) negasit; antrenare proba nu va avea date" >&2
    fi
fi
DISK="$BUILD/disk.img"
rm -f "$DISK" && truncate -s 40M "$DISK"
printf 'label: gpt\nstart=2048, size=38M, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$DISK"
PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERDISK --offset 2048 "$DISK" $((38 * 1024)) >/dev/null 2>&1
MTOOLS_SKIP_CHECK=1 mcopy -s -i "$DISK@@1M" "$DISK_ROOT"/* ::/
# The same files on a disk without a partition table ("superfloppy", as Windows sometimes formats sticks): usb-floppy.
FLOPPY="$BUILD/floppy.img"
rm -f "$FLOPPY" && truncate -s 40M "$FLOPPY"
PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERSTICK "$FLOPPY" >/dev/null 2>&1
MTOOLS_SKIP_CHECK=1 mcopy -s -i "$FLOPPY" "$DISK_ROOT"/* ::/
# A "Release stick" for usb-pick: the same files + cyber.rw + VERSIUNE (the OS must pick it among several disks).
PICK="$BUILD/stick-pick.img"
cp "$FLOPPY" "$PICK"
echo "scriere permisa" > "$BUILD/cyber.rw.pick" && echo "test usb-pick" > "$BUILD/VERSIUNE.pick"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$PICK" "$BUILD/cyber.rw.pick" ::/cyber.rw
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$PICK" "$BUILD/VERSIUNE.pick" ::/VERSIUNE
# P6-61 (C-84): a test stick whose settings say "ro" (scenario layout-boot-usb: the stick's settings are applied at start-up).
SETSTICK="$BUILD/stick-setari.img"
cp "$PICK" "$SETSTICK"
MTOOLS_SKIP_CHECK=1 mmd -i "$SETSTICK" ::/config
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$SETSTICK" "$ROOT/tests/disk/layoutboot/config/settings.toml" ::/config/settings.toml
# C-74: a "normal stick" next to the test stick, with the NVIDIA firmware folder (here one stand-in file, NOT an NVIDIA
# file) and cyber.rw: the OS mounts it read-only at /usb2 and reads the firmware from it (scenario usb-fw).
FWSTICK="$BUILD/stick-fw.img"
cp "$FLOPPY" "$FWSTICK"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$FWSTICK" "$BUILD/cyber.rw.pick" ::/cyber.rw
MTOOLS_SKIP_CHECK=1 mmd -i "$FWSTICK" ::/firmware ::/firmware/nvidia ::/firmware/nvidia/ga102 ::/firmware/nvidia/ga102/gsp
echo "proba C-74, NU fisierul NVIDIA" > "$BUILD/booter_load.proba"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$FWSTICK" "$BUILD/booter_load.proba" ::/firmware/nvidia/ga102/gsp/booter_load-570.144.bin
# P6-569: a small package asked for by name, only on this stick and only for the scenario pornire-ssd (found at /usb2);
# other builds may already have an /antrenare folder on the stick.
if [[ ",$EXTRA_FEATURES," == *",test-pornire-ssd,"* ]]; then
    MTOOLS_SKIP_CHECK=1 mmd -i "$FWSTICK" ::/antrenare ::/antrenare/pachete ::/antrenare/pachete/S569_proba
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$FWSTICK" "$ROOT"/tests/disk/copiaza-pachet-stick/antrenare/stricat/* ::/antrenare/pachete/S569_proba/
fi
# P6-100 (C-148 point 5): an "own disk" like the workstation's (scenario disc-propriu, attached as NVMe): GPT with an
# EFI FAT32 partition WITHOUT cyber.rw first, then a FAT32 data partition WITH cyber.rw and kronos/ (the tiny model under
# the name of #513), then a Linux partition. The OS must mount the second one at /disk.
if [[ ",$EXTRA_FEATURES," == *",test-disc-propriu,"* || ",$EXTRA_FEATURES," == *",test-discuri,"* ]]; then
    OWN="$BUILD/disc-propriu.img"
    rm -f "$OWN" && truncate -s 80M "$OWN"
    printf 'label: gpt\nstart=2048, size=34M, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\nstart=71680, size=38M, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\nstart=149504, size=4M, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4\n' \
        | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$OWN"
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n EFIPROBA --offset 2048 "$OWN" $((34 * 1024)) >/dev/null 2>&1
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERDATE --offset 71680 "$OWN" $((38 * 1024)) >/dev/null 2>&1
    echo "partitia EFI de proba, fara cyber.rw" > "$BUILD/efi.txt.own"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$OWN@@1M" "$BUILD/efi.txt.own" ::/efi.txt
    echo "scriere permisa" > "$BUILD/cyber.rw.own"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$OWN@@$((71680 * 512))" "$BUILD/cyber.rw.own" ::/cyber.rw
    MTOOLS_SKIP_CHECK=1 mmd -i "$OWN@@$((71680 * 512))" ::/kronos
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$OWN@@$((71680 * 512))" "$ROOT/tests/kronos/mini-q8.kgr" ::/kronos/kronos_513_q8_0.kgr
fi
# P6-365 (C-184): the workstation's SSD after Adrian shrinks C: (scenario pregateste-disc, attached as NVMe), as a sparse
# file: GPT with an EFI FAT32 partition, an "NTFS" partition (Windows: an NTFS boot sector at the start and its copy at the
# end, data after it), an EMPTY basic-data partition of "100 GB" as Windows makes it = 100 000 000 000 bytes
# rounded down to 1 MiB, ~93.1 GiB (the new one, no letter, not formatted; C-184: minimum 90 GiB) and a
# small empty one (50 MiB). Only the third may be prepared.
if [[ ",$EXTRA_FEATURES," == *",test-pregatire,"* || ",$EXTRA_FEATURES," == *",test-pregatire-semnat,"* ]]; then
    PREP="$BUILD/disc-pregatire.img"
    rm -f "$PREP" && truncate -s $(( 210124800 * 512 )) "$PREP"
    printf 'label: gpt\nstart=2048, size=69632, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\nstart=71680, size=131072, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\nstart=202752, size=195311616, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\nstart=209920000, size=102400, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' \
        | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$PREP"
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n EFIPROBA --offset 2048 "$PREP" $((34 * 1024)) >/dev/null 2>&1
    python3 - "$PREP" <<'PY3'
import os, sys
with open(sys.argv[1], "r+b") as f:
    start, count = 71680, 131072
    boot = bytearray(512)
    boot[0:3] = b"\xebR\x90"; boot[3:11] = b"NTFS    "; boot[510:512] = b"\x55\xaa"
    f.seek(start * 512); f.write(boot)
    f.seek((start + 1) * 512); f.write(os.urandom(4 * 1024 * 1024))
    f.seek((start + count - 1) * 512); f.write(boot)
PY3
fi
# P6-394 (C-184, 7 Dec 09:18): Adrian's SATA SSD (Kingston SV300S37A240G, 468 862 128 sectors) as diskpart left it
# (`clean` zeroes the first and last MiB, `convert gpt`, one partition): a 16 MiB Microsoft-reserved partition, then ONE
# basic-data partition to the end, RAW. Old data of the Acer's Windows stays where `clean` did not reach: an old NTFS
# boot sector at sector 2048 (inside the reserved one now) and old file contents inside the new partition (no file
# system signature at its start: Windows shows it RAW). Sparse; scenario pregateste-disc-sata (attached as the SATA disk).
if [[ ",$EXTRA_FEATURES," == *",test-pregatire-sata,"* || ",$EXTRA_FEATURES," == *",test-pregatire-semnat,"* ]]; then
    KING="$BUILD/disc-sata-kingston.img"
    rm -f "$KING" && truncate -s $(( 468862128 * 512 )) "$KING"
    python3 - "$KING" <<'PY4'
import random, sys
rng = random.Random(394)
with open(sys.argv[1], "r+b") as f:
    old = bytearray(512)
    old[0:3] = b"\xebR\x90"; old[3:11] = b"NTFS    "; old[510:512] = b"\x55\xaa"
    f.seek(2048 * 512); f.write(old)
    junk = bytearray(rng.getrandbits(8) for _ in range(1024 * 1024))
    junk[0:512] = bytes(512)  # Windows shows the new partition RAW: no boot sector at its start
    f.seek(34816 * 512); f.write(junk)
    f.seek(200_000_000 * 512); f.write(junk[512:])
PY4
    printf 'label: gpt\nfirst-lba: 34\nstart=34, size=32768, type=E3C9E316-0B5C-4DB8-817D-F92DF00215AE\nstart=34816, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' \
        | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$KING"
fi
# P6-83 (C-113): a 64 GiB stick like Adrian's Kingston (FAT32 from Windows: 32 KiB clusters, ~2 million of them, FAT
# of ~16 MB), as a sparse file (a few MB on disk). FSInfo's "next free" hint points at the last cluster, so the first
# allocations land more than 4 GiB into the disk and then wrap to the start of the FAT (scenario fat-mare).
if [[ ",$EXTRA_FEATURES," == *",test-fat-mare,"* ]]; then
    BIG="$BUILD/fat-mare.img"
    rm -f "$BIG" && truncate -s 64G "$BIG"
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 64 -S 512 -n CYBER-UNIV "$BIG" >/dev/null
    echo "scriere permisa" > "$BUILD/cyber.rw.mare"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$BIG" "$BUILD/cyber.rw.mare" ::/cyber.rw
    python3 - "$BIG" <<'PY2'
import struct, sys
with open(sys.argv[1], "r+b") as f:
    bs = f.read(512)
    spc, reserved, fats = bs[13], struct.unpack_from("<H", bs, 14)[0], bs[16]
    total, fat_size = struct.unpack_from("<I", bs, 32)[0], struct.unpack_from("<I", bs, 36)[0]
    fsinfo = struct.unpack_from("<H", bs, 48)[0]
    clusters = (total - reserved - fats * fat_size) // spc
    f.seek(fsinfo * 512 + 492)
    f.write(struct.pack("<I", clusters + 1))  # the last cluster (clusters are numbered from 2)
PY2
fi
if [[ ",$EXTRA_FEATURES," == *",test-disk,"* ]]; then
    cp "$DISK" "$ISO_ROOT/boot/disk.img"
    echo "    module_path: boot():/boot/disk.img" >> "$ISO_ROOT/boot/limine/limine.conf"
fi
# P6-102 (C-152 point 2): the second entry, Windows (Limine sets the firmware's BootNext to "Windows Boot Manager" and
# restarts). It goes last, after the module_path lines of the first entry; `porneste` in the OS changes default_entry.
printf '\n/Windows\n    protocol: efi_boot_entry\n    entry: Windows Boot Manager\n' >> "$ISO_ROOT/boot/limine/limine.conf"
cp "$LIMINE_DIR/limine-uefi-cd.bin" "$ISO_ROOT/boot/limine/"
cp "$LIMINE_DIR/BOOTX64.EFI" "$ISO_ROOT/EFI/BOOT/"

# 4. ISO image (UEFI only, see D-003)
xorriso -as mkisofs -R -r -J \
    --efi-boot boot/limine/limine-uefi-cd.bin \
    -efi-boot-part --efi-boot-image --protective-msdos-label \
    "$ISO_ROOT" -o "$BUILD/$ISO_NAME" 2>/dev/null

echo "[build] Gata: build/$ISO_NAME ($(du -h "$BUILD/$ISO_NAME" | cut -f1))"

# 5. USB stick image (UEFI): GPT with one EFI system partition (FAT32) holding the same files as the ISO.
if (( USB )) || [[ ",$EXTRA_FEATURES," == *",test-usb,"* ]]; then
    USB_IMG="$BUILD/${ISO_NAME%.iso}-usb.img"
    # 128 MiB: the gpu-scrie ISO passed 62 MiB on 8 Dec 2026 and no longer fit the old 64 MiB image ("Disk full").
    rm -f "$USB_IMG" && truncate -s 128M "$USB_IMG"
    printf 'label: gpt\nstart=2048, size=126M, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="CYBER UNIVERSE"\n' \
        | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$USB_IMG"
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERUNIV --offset 2048 "$USB_IMG" $((126 * 1024)) >/dev/null 2>&1
    MTOOLS_SKIP_CHECK=1 mcopy -s -i "$USB_IMG@@1M" "$ISO_ROOT/EFI" "$ISO_ROOT/boot" ::/
    # The marker that lets the OS write on its own stick (kernel/src/fs/fat32.rs), needed by /bin/actualizeaza (P6-08).
    printf 'Cyber Universe: sistemul poate scrie pe acest stick (comanda actualizeaza).\n' > "$BUILD/cyber.rw.stick"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$USB_IMG@@1M" "$BUILD/cyber.rw.stick" ::/cyber.rw
    # P6-62 (C-83): the test stick carries the tiny control model for I14 (/usb/kronos/mic_q8_0.kgr, 840 KB, random
    # weights from Kronos's control vectors; NOT an NVIDIA file).
    if [[ "$MODE" == "gpu-scrie" ]]; then
        MTOOLS_SKIP_CHECK=1 mmd -i "$USB_IMG@@1M" ::/kronos 2>/dev/null || true
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$USB_IMG@@1M" "$ROOT/tests/kronos/mic_q8_0.kgr" ::/kronos/mic_q8_0.kgr
    fi
    # P6-84 (C-114): the "single test stick": every file of this image copied onto the 64 GiB FAT32 stick (as Adrian
    # does with the stick-test-complet archive); scenario stick-complet boots from it and writes the journal.
    if [[ ",$EXTRA_FEATURES," == *",test-fat-mare,"* ]]; then
        ONE="$(mktemp -d)"
        MTOOLS_SKIP_CHECK=1 mcopy -s -i "$USB_IMG@@1M" ::/EFI ::/boot "$ONE/"
        MTOOLS_SKIP_CHECK=1 mcopy -s -i "$BUILD/fat-mare.img" "$ONE/EFI" "$ONE/boot" ::/
        rm -rf "$ONE"
    fi
    # P6-551 (C-203): the own disk with the OS on it, two copies and the data (scenario pornire-ssd, attached as the SATA
    # disk): A (bootable, VERSIUNE os-A), B (only its marks: the firmware must not start it), the data partition.
    if [[ ",$EXTRA_FEATURES," == *",test-pornire-ssd,"* ]]; then
        SSD="$BUILD/pornire-ssd.img"
        rm -f "$SSD" && truncate -s 208M "$SSD"
        printf 'label: gpt\nstart=2048, size=126M, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\nstart=260096, size=38M, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\nstart=337920, size=38M, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' \
            | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$SSD"
        dd if="$USB_IMG" of="$SSD" bs=1M skip=1 seek=1 count=126 conv=notrunc status=none
        for p in "260096 CYBER-B" "337920 CYBERDATE"; do
            PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n "${p#* }" --offset "${p% *}" "$SSD" $((38 * 1024)) >/dev/null 2>&1
            MTOOLS_SKIP_CHECK=1 mcopy -o -i "$SSD@@$((${p% *} * 512))" "$BUILD/cyber.rw.stick" ::/cyber.rw
        done
        echo "os-A" > "$BUILD/v.ssd" && MTOOLS_SKIP_CHECK=1 mcopy -o -i "$SSD@@1M" "$BUILD/v.ssd" ::/VERSIUNE
        echo "os-B" > "$BUILD/v.ssd" && MTOOLS_SKIP_CHECK=1 mcopy -o -i "$SSD@@$((260096 * 512))" "$BUILD/v.ssd" ::/VERSIUNE
        echo "date" > "$BUILD/v.ssd" && MTOOLS_SKIP_CHECK=1 mcopy -o -i "$SSD@@$((337920 * 512))" "$BUILD/v.ssd" ::/date-a-si-b.txt
    fi
    # P6-552 (C-203): the stick that installs itself (with a version, settings and a pretend token) and the workstation's
    # SATA disk in small: a Microsoft-reserved partition, then the data partition (scenario instaleaza-os).
    if [[ ",$EXTRA_FEATURES," == *",test-instaleaza,"* ]]; then
        INST="$BUILD/instaleaza-stick.img"; cp "$USB_IMG" "$INST"
        echo "os-551 proba" > "$BUILD/v.inst" && MTOOLS_SKIP_CHECK=1 mcopy -o -i "$INST@@1M" "$BUILD/v.inst" ::/VERSIUNE
        echo "token de proba, nu e adevarat" > "$BUILD/v.inst" && MTOOLS_SKIP_CHECK=1 mcopy -o -i "$INST@@1M" "$BUILD/v.inst" ::/github.token
        MTOOLS_SKIP_CHECK=1 mmd -i "$INST@@1M" ::/config
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$INST@@1M" "$ROOT/tests/disk/layoutboot/config/settings.toml" ::/config/settings.toml
        DATE="$BUILD/instaleaza-disc.img"
        rm -f "$DATE" && truncate -s 420M "$DATE"
        printf 'label: gpt\nstart=2048, size=16M, type=E3C9E316-0B5C-4DB8-817D-F92DF00215AE\nstart=34816, size=400M, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' \
            | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$DATE"
        PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERDATE --offset 34816 "$DATE" $((400 * 1024)) >/dev/null 2>&1
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DATE@@17M" "$BUILD/cyber.rw.stick" ::/cyber.rw
        MTOOLS_SKIP_CHECK=1 mmd -i "$DATE@@17M" ::/antrenare
        echo "datele lui Kronos" > "$BUILD/v.inst" && MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DATE@@17M" "$BUILD/v.inst" ::/antrenare/date.txt
    fi
    echo "[build] Gata: build/$(basename "$USB_IMG") (de scris pe stick, vezi docs/USB.md)"
fi
