#!/usr/bin/env bash
# P6-TUF-117 (C-203, 3.4 "the OS updates itself and goes back if the new version fails"): the update chain over REAL
# boots of the normal build, one boot after another on the same disk image (written, not a snapshot), the way the
# workstation will live through an update. What `actualizeaza` leaves on the disk after a download is put there from
# outside (mtools), so the bench tests what happens at boot, on the medium the OS boots from:
#   1. version A boots normally (no marker);
#   2. "version B" is put in place the way `actualizeaza` does it: A kept in boot/vechi/, VERSIUNE = B,
#      boot/incercare.txt = "de-incercat B" -> B's first boot is a trial, confirmed after 60 s; the marker is gone;
#   3. "version C" that never confirmed (marker "in-incercare C", as after a hang or a power cut in its first boot)
#      -> at boot the old files come back from boot/vechi/, boot/revenit.txt and boot/picata.txt are written, restart;
#   4. the next boot is the old version again, normal, with the desktop.
# The image is booted as the only disk: on USB (the stick, as today) and on SATA (the Kingston SSD of the workstation).
#
#   tools/banc-actualizare.sh                 build (tools/build.sh --usb) + the chain on usb and sata
#   tools/banc-actualizare.sh --fara-build    the image already in build/ (cyber-universe-usb.img)
#   tools/banc-actualizare.sh ... --doar usb  only one medium (usb | sata | nvme)
#   tools/banc-actualizare.sh ... --marime MiB    the boot partition's size (default 512; 0 = the 128 MiB image as built,
#                                                 too small for a return: it needs a third copy of kernel + initrd)
#   tools/banc-actualizare.sh ... --kingston      the disk as `instaleaza-os` leaves the workstation's Kingston SSD (P6-552):
#                                                 a Microsoft-reserved partition, then the data partition (CYBERDATE) with
#                                                 the OS next to Kronos's data; the data must stay untouched by the chain;
#                                                 then (P6-553) the cases our starter (pornitor/) is for: a version that does
#                                                 not start at all, an update cut half-way, a lost file -> the old copy starts
#   tools/banc-actualizare.sh ... --jurnale DIR   keep every boot's serial log (and the disk images) in DIR
#
# Exit code 0 = the chain passes on every medium asked. The result of each medium is printed on its own line.
set -uo pipefail
export MTOOLS_SKIP_CHECK=1
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMG="$ROOT/build/cyber-universe-usb.img"
BUILD=1 BUSES=(usb sata) KEEP="" SIZE=512 KING=0 OFF=1M
while (( $# )); do
    case "$1" in
        --fara-build) BUILD=0 ;;
        --doar) BUSES=("$2"); shift ;;
        --jurnale) KEEP="$2"; shift ;;
        --marime) SIZE="$2"; shift ;;
        --kingston) KING=1 OFF=17M ;;
        *) echo "[banc-actualizare] opțiune necunoscută: $1"; exit 2 ;;
    esac
    shift
done
if (( BUILD )); then
    "$ROOT/tools/build.sh" --usb > "$ROOT/build/banc-actualizare-build.log" 2>&1 \
        || { tail -20 "$ROOT/build/banc-actualizare-build.log"; echo "[banc-actualizare] EȘUAT: build"; exit 1; }
fi
if (( KING )); then "$ROOT/tools/pornitor.sh" --test > /dev/null 2>&1 || { echo "[banc-actualizare] EȘUAT: testele pornitorului (tools/pornitor.sh --test)"; exit 1; }; fi
[[ -f "$IMG" ]] || { echo "[banc-actualizare] EȘUAT: lipsește $IMG"; exit 1; }
for t in mcopy mtype mdir mmd; do command -v "$t" > /dev/null || { echo "[banc-actualizare] EȘUAT: lipsește $t (mtools)"; exit 1; }; done
if [[ -n "$KEEP" ]]; then mkdir -p "$KEEP" && W="$(cd "$KEEP" && pwd)"; else W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT; fi

# The disk image's ESP (the first partition, at 1 MiB, as tools/build.sh --usb makes it).
put() { printf '%s' "$2" > "$W/put"; mcopy -o -i "$D@@$OFF" "$W/put" "::/$1"; }
get() { mtype -i "$D@@$OFF" "::/$1" 2> /dev/null; }
has() { mdir -b -i "$D@@$OFF" "::/$1" > /dev/null 2>&1; }
boot() { # boot <step> <seconds> --astept ... : one real boot of $D on $BUS, written
    local step="$1" secs="$2"; shift 2
    "$ROOT/tools/porneste-de-pe-disc.sh" "$D" --"$BUS" --scrie --secunde "$secs" --jurnal "$W/$BUS-$step.log" --nu "PANIC" "$@" \
        > "$W/$BUS-$step.out" 2>&1 || { sed 's/^/    /' "$W/$BUS-$step.out" | tail -15; return 1; }
}

# The image with a boot partition of $SIZE MiB: the same files, the same label (as tools/build.sh --usb, bigger).
fresh() {
    if (( KING )); then
        (( SIZE > 0 )) || SIZE=512
        rm -rf "$W/esp" && mkdir -p "$W/esp" && mcopy -s -i "$IMG@@1M" ::/EFI ::/boot ::/cyber.rw "$W/esp/" || return 1
        rm -f "$D" && truncate -s $(( SIZE + 18 ))M "$D"
        printf 'label: gpt\nstart=2048, size=16M, type=E3C9E316-0B5C-4DB8-817D-F92DF00215AE\nstart=34816, size=%sM, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' "$SIZE" \
            | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$D" || return 1
        PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERDATE --offset 34816 "$D" $(( SIZE * 1024 )) > /dev/null 2>&1 || return 1
        mmd -i "$D@@$OFF" ::/antrenare && printf 'datele lui Kronos\n' > "$W/date.txt" && mcopy -i "$D@@$OFF" "$W/date.txt" ::/antrenare/date.txt || return 1
        # P6-553: the first program is ours, Limine is EFI/cyber/limine.efi (as `instaleaza-os` puts them).
        mkdir -p "$W/esp/EFI/cyber" && mv "$W/esp/EFI/BOOT/BOOTX64.EFI" "$W/esp/EFI/cyber/limine.efi" || return 1
        tar -xOf "$W/esp/boot/initrd.tar" etc/pornitor.efi > "$W/esp/EFI/BOOT/BOOTX64.EFI" || return 1
        mcopy -s -i "$D@@$OFF" "$W/esp/EFI" "$W/esp/boot" "$W/esp/cyber.rw" ::/
        return
    fi
    if (( SIZE == 0 )); then cp "$IMG" "$D"; return; fi
    rm -rf "$W/esp" && mkdir -p "$W/esp" && mcopy -s -i "$IMG@@1M" ::/EFI ::/boot ::/cyber.rw "$W/esp/" || return 1
    rm -f "$D" && truncate -s $(( SIZE + 2 ))M "$D"
    printf 'label: gpt\nstart=2048, size=%sM, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="CYBER UNIVERSE"\n' "$SIZE" \
        | PATH="$PATH:/usr/sbin:/sbin" sfdisk -q "$D" || return 1
    PATH="$PATH:/usr/sbin:/sbin" mkfs.fat -F 32 -s 1 -n CYBERUNIV --offset 2048 "$D" $(( SIZE * 1024 )) > /dev/null 2>&1 || return 1
    mcopy -s -i "$D@@1M" "$W/esp/EFI" "$W/esp/boot" "$W/esp/cyber.rw" ::/
}

chain() {
    D="$W/disc-$BUS.img"
    fresh || { echo "imaginea de $SIZE MiB nu s-a putut face"; return 1; }
    put VERSIUNE $'os-A\n' || return 1
    # 1. version A, a normal boot
    boot 1-A 120 --astept "versiune: pornit cu os-A" --astept "desktop: pornit" || {
        if grep -aq "desktop: pornit" "$W/$BUS-1-A.log" && grep -aq "stick-ul nu e montat (/usb)" "$W/$BUS-1-A.log"; then
            echo "pasul 1: A pornește până la desktop, dar fără stick OS-ul nu-și citește versiunea: VERSIUNE și boot/incercare.txt le caută doar pe /usb, deci pe $BUS nu e nici actualizare, nici revenire"
        else echo "pasul 1: versiunea A nu pornește"; fi
        return 1; }
    # 2. B put in place as `actualizeaza` does: A kept, B on trial
    mmd -D s -i "$D@@$OFF" ::/boot/vechi 2> /dev/null
    mcopy -o -i "$D@@$OFF" "::/boot/kernel" "$W/k" && mcopy -o -i "$D@@$OFF" "$W/k" ::/boot/vechi/kernel || return 1
    mcopy -o -i "$D@@$OFF" "::/boot/initrd.tar" "$W/i" && mcopy -o -i "$D@@$OFF" "$W/i" ::/boot/vechi/initrd.tar || return 1
    put boot/vechi/VERSIUNE $'os-A\n' && put VERSIUNE $'os-B\n' && put boot/incercare.txt $'de-incercat\nos-B\n' || return 1
    boot 2-B 180 --astept "versiune: pornit cu os-B" --astept "actualizare: prima pornire a versiunii os-B" \
        --astept "actualizare: versiunea os-B confirmata" \
        || { echo "pasul 2: versiunea B nu e luată ca încercare sau nu se confirmă (marcajul: $(get boot/incercare.txt | head -1))"; return 1; }
    has boot/incercare.txt && { echo "pasul 2: marcajul a rămas după confirmare"; return 1; }
    # 3. C never confirmed (a hang / a power cut in its first boot): back to the old files
    put boot/vechi/VERSIUNE $'os-B\n' && put VERSIUNE $'os-C\n' && put boot/incercare.txt $'in-incercare\nos-C\n' || return 1
    boot 3-C 120 --astept "actualizare: versiunea os-C nu s-a confirmat; am pus la loc versiunea veche" \
        || { echo "pasul 3: revenirea nu a pornit $(grep -aom1 'revenirea la versiunea veche a esuat: .*' "$W/$BUS-3-C.log")"; return 1; }
    [[ "$(get VERSIUNE | head -1)" == os-B ]] || { echo "pasul 3: VERSIUNE e '$(get VERSIUNE | head -1)', nu os-B"; return 1; }
    [[ "$(get boot/picata.txt | head -1)" == os-C ]] || { echo "pasul 3: boot/picata.txt nu spune os-C"; return 1; }
    get boot/revenit.txt | grep -q "os-C nu a ajuns la confirmare" || { echo "pasul 3: lipsește boot/revenit.txt"; return 1; }
    has boot/incercare.txt && { echo "pasul 3: marcajul a rămas după revenire"; return 1; }
    cmp -s "$W/k" <(mtype -i "$D@@$OFF" ::/boot/kernel) || { echo "pasul 3: boot/kernel nu e cel vechi"; return 1; }
    # 4. the old version again, a normal boot
    boot 4-B 120 --astept "versiune: pornit cu os-B" --astept "desktop: pornit" || { echo "pasul 4: versiunea veche nu mai pornește"; return 1; }
    grep -aq "actualizare:" "$W/$BUS-4-B.log" && { echo "pasul 4: s-a mai atins actualizarea: $(grep -a 'actualizare:' "$W/$BUS-4-B.log" | head -1)"; return 1; }
    if (( KING )); then
        slots || return 1
        [[ "$(get antrenare/date.txt)" == "datele lui Kronos" ]] || { echo "datele lui Kronos de pe partiție s-au schimbat"; return 1; }
        PATH="$PATH:/usr/sbin:/sbin" sfdisk -d "$D" 2> /dev/null | grep -c '^/' | grep -qx 2 || { echo "tabela de partiții s-a schimbat"; return 1; }
    fi
    echo "ok"
}

# P6-553 (C-203 point 4, "the other copy starts by itself"): what only the own disk with our starter can do.
slots() {
    # What `actualizeaza` keeps next to the old kernel on such a disk: its Limine and the configuration that starts it.
    mcopy -o -i "$D@@$OFF" ::/EFI/cyber/limine.efi "$W/l" && mcopy -o -i "$D@@$OFF" "$W/l" ::/boot/vechi/limine.efi || return 1
    put boot/vechi/limine.conf "$(get boot/limine/limine.conf | sed '/^\/Windows/,$d; s#boot():/boot/#boot():/boot/vechi/#')"$'\n' || return 1
    # 5. D does not start at all (its kernel is garbage): one try; Limine stops with an error, the starter's clock restarts
    #    the computer (2 minutes; QEMU ends at a restart)
    head -c 300000 /dev/urandom > "$W/bad" && mcopy -o -i "$D@@$OFF" "$W/bad" ::/boot/kernel || return 1
    put VERSIUNE $'os-D\n' && put boot/incercare.txt $'de-incercat\nos-D\n' || return 1
    boot 5-D 200 --astept "pornitor: versiune noua, in incercare" --astept "pornitor: versiunea pornita nu a preluat calculatorul; repornesc" \
        || { echo "pasul 5: versiunea stricată nu duce la repornire"; return 1; }
    get boot/pornitor.txt | grep -q "^noua os-D" || { echo "pasul 5: boot/pornitor.txt: '$(get boot/pornitor.txt)'"; return 1; }
    # 6. the next start is the old copy, which puts its files back and restarts
    boot 6-D 120 --astept "pornitor: versiunea noua nu a pornit; pornesc versiunea veche" --astept "boot: pornita copia pastrata (boot/vechi/)" \
        --astept "versiune: pornit cu os-B" --astept "am pus la loc versiunea veche" || { echo "pasul 6: copia veche nu pornește singură"; return 1; }
    back 6 os-B || return 1
    [[ "$(get boot/picata.txt | head -1)" == os-D ]] && get boot/revenit.txt | grep -q "os-D nu a pornit deloc" \
        || { echo "pasul 6: boot/picata.txt / boot/revenit.txt"; return 1; }
    boot 7-B 120 --astept "versiune: pornit cu os-B" --astept "desktop: pornit" || { echo "pasul 7: versiunea veche nu mai pornește"; return 1; }
    grep -aq "copia pastrata" "$W/$BUS-7-B.log" && { echo "pasul 7: pornește încă din boot/vechi/"; return 1; }
    # 8. an update cut half-way: the new kernel in place, the initrd and Limine still under their `.vechi` names
    mcopy -o -i "$D@@$OFF" "$W/bad" ::/boot/kernel && put VERSIUNE $'os-B\n' && put boot/incercare.txt $'se-pune\nos-E\n' || return 1
    mren -i "$D@@$OFF" ::/boot/initrd.tar ::/boot/initrd.tar.vechi && mren -i "$D@@$OFF" ::/EFI/cyber/limine.efi ::/EFI/cyber/limine.efi.vechi || return 1
    boot 8-E 120 --astept "boot: pornita copia pastrata (boot/vechi/)" --astept "EFI/cyber/limine.efi pus la loc din copia veche" \
        --astept "am pus la loc versiunea veche" || { echo "pasul 8: actualizarea tăiată la jumătate nu se întoarce"; return 1; }
    back 8 os-B || return 1
    [[ "$(get boot/picata.txt | head -1)" == os-D ]] || { echo "pasul 8: os-E e socotită picată"; return 1; }
    boot 9-B 120 --astept "versiune: pornit cu os-B" --astept "desktop: pornit" || { echo "pasul 9: după actualizarea tăiată nu mai pornește"; return 1; }
    # 10. without a marker, a disk whose version lost a file still starts
    mdel -i "$D@@$OFF" ::/boot/initrd.tar && boot 10-B 120 --astept "boot: pornita copia pastrata (boot/vechi/)" --astept "desktop: pornit" \
        || { echo "pasul 10: fără boot/initrd.tar nu pornește copia veche"; return 1; }
}

# back <step> <version>: the old files are in boot/ again, the marks are gone.
back() {
    [[ "$(get VERSIUNE | head -1)" == "$2" ]] || { echo "pasul $1: VERSIUNE e '$(get VERSIUNE | head -1)', nu $2"; return 1; }
    cmp -s "$W/k" <(mtype -i "$D@@$OFF" ::/boot/kernel) || { echo "pasul $1: boot/kernel nu e cel vechi"; return 1; }
    cmp -s "$W/i" <(mtype -i "$D@@$OFF" ::/boot/initrd.tar) || { echo "pasul $1: boot/initrd.tar nu e cel vechi"; return 1; }
    has boot/incercare.txt && { echo "pasul $1: marcajul a rămas"; return 1; }
    has boot/pornitor.txt && { echo "pasul $1: boot/pornitor.txt a rămas"; return 1; }
    has EFI/cyber/limine.efi || { echo "pasul $1: lipsește Limine"; return 1; }
}

rc=0
for BUS in "${BUSES[@]}"; do
    t0=$(date +%s)
    out="$(chain)"; r=$?
    if (( r == 0 )); then
        echo "[banc-actualizare] $BUS$( (( KING )) && echo ' (Kingston: OS-ul pe partiția de date)'): TRECE (A, încercarea B confirmată, C neconfirmată -> înapoi la B, B$( (( KING )) && echo "; D stricată, E tăiată, fișier lipsă -> copia veche singură"); $(( $(date +%s) - t0 )) s)"
    else
        echo "[banc-actualizare] $BUS: PICĂ — ${out##*$'\n'}"
        printf '%s\n' "$out" | tail -4 | head -3 | sed 's/^ */    /'
        rc=1
    fi
done
exit $rc
