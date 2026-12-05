#!/usr/bin/env bash
# P6-TUF-03 (B): Cyber Universe OS in QEMU on TUF, for the panel's buttons and the Kronos chat (on the processor; the
# video card of the workstation is never touched). Everything it keeps is in ~/.local/share/cyber-panou/os/:
#   cyber-universe.iso   the OS (a copy: the working copy changes branch)
#   stick.img            its stick (FAT32, 1 GiB): cyber.rw, hub/panou.conf, hub/panou.cheie, hub/panou-comenzi.cheie, hub/sinc.cheie, hub/copii.cheie,
#                        hub/panou-la-pornire, kronos/<model>.kgr
#   serial.log           what the OS writes (rotated at start)
#   tools/panou/os-qemu.sh pregateste [iso]   makes the folder, the stick and the keys (the keys only if missing;
#                                             the panel's copies in ~/.config/cyber-panou/, mode 600)
#   tools/panou/os-qemu.sh model <fisier.kgr> <sha256>   checks the SHA-256 and copies the model onto the stick
#   tools/panou/os-qemu.sh porneste           runs the OS (the systemd service cyber-os-qemu calls this)
# No key, password or address is ever written to the repo.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
# From the repo (tools/panou/) or from the installed copy (~/.local/share/cyber-panou/, next to qemu-common.sh).
if [[ -f "$HERE/qemu-common.sh" ]]; then COMMON="$HERE/qemu-common.sh"; ROOT="$HERE"; else ROOT="$(cd "$HERE/../.." && pwd)"; COMMON="$ROOT/tools/qemu-common.sh"; fi
DATA="$HOME/.local/share/cyber-panou/os"
CONF="$HOME/.config/cyber-panou"
STICK="$DATA/stick.img"
PORT_OS="${PORT_OS:-8766}"
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"

key() {  # a key of 48 random bytes, made once, kept in ~/.config/cyber-panou/ (600)
    local f="$CONF/$1"
    if [[ ! -s "$f" ]]; then
        mkdir -p "$CONF" && chmod 700 "$CONF"
        ( umask 077 && head -c 48 /dev/urandom > "$f" )
        echo "[os-qemu] cheie noua: $f"
    fi
}

case "${1:-}" in
    pregateste)
        ISO="${2:-$ROOT/build/cyber-universe.iso}"
        [[ -f "$ISO" ]] || { echo "[os-qemu] lipseste $ISO (tools/build.sh)"; exit 1; }
        mkdir -p "$DATA"
        cp "$ISO" "$DATA/cyber-universe.iso"
        key panou.cheie
        key panou-comenzi.cheie
        key sinc.cheie   # P6-TUF-35: the sync's own key
        key copii.cheie  # P6-TUF-41: the backups' own key (the OS's copies on its stick and on TUF)
        if [[ ! -f "$STICK" ]]; then
            truncate -s 1G "$STICK"
            mkfs.fat -F 32 -n CYBERQEMU "$STICK" >/dev/null
            mmd -i "$STICK" ::/hub ::/kronos
            echo "[os-qemu] stick nou: $STICK"
        fi
        TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
        printf 'Cyber Universe: OS-ul din QEMU de pe TUF (panoul)\n' > "$TMP/cyber.rw"
        # QEMU's user network: the host (TUF) is 10.0.2.2 for the guest; the panel takes states on 127.0.0.1:$PORT_OS.
        printf 'adresa = 10.0.2.2:%s\n' "$PORT_OS" > "$TMP/panou.conf"
        printf '2\n' > "$TMP/panou-la-pornire"
        mcopy -o -i "$STICK" "$TMP/cyber.rw" ::/cyber.rw
        mcopy -o -i "$STICK" "$TMP/panou.conf" "$TMP/panou-la-pornire" "$CONF/panou.cheie" "$CONF/panou-comenzi.cheie" "$CONF/sinc.cheie" "$CONF/copii.cheie" ::/hub/
        mmd -i "$STICK" ::/sincron 2>/dev/null || true
        echo "[os-qemu] gata: $DATA (stick cu hub/panou.conf, cheile, panou-la-pornire)"
        ;;
    model)
        f="${2:?fisierul .kgr}"; want="${3:?suma SHA-256 asteptata}"
        got="$(sha256sum "$f" | cut -d' ' -f1)"
        [[ "$got" == "$want"* ]] || { echo "[os-qemu] SHA-256 gresit: $got (astept $want…); nu copiez"; exit 1; }
        mcopy -o -i "$STICK" "$f" "::/kronos/$(basename "$f")"
        echo "[os-qemu] modelul $(basename "$f") verificat ($got) si pus pe stick"
        ;;
    porneste)
        [[ -f "$DATA/cyber-universe.iso" && -f "$STICK" ]] || { echo "[os-qemu] intai: os-qemu.sh pregateste"; exit 1; }
        source "$COMMON"
        find_ovmf
        cp "$OVMF_VARS_TEMPLATE" "$DATA/vars.fd"
        [[ -f "$DATA/serial.log" ]] && mv -f "$DATA/serial.log" "$DATA/serial.log.1"
        KVM=(); [[ -w /dev/kvm ]] && KVM=(-enable-kvm -cpu host)
        exec qemu-system-x86_64 -M q35 -m 4G -smp 8 "${KVM[@]}" -display none -no-reboot \
            -drive "if=pflash,unit=0,format=raw,file=$OVMF_CODE,readonly=on" \
            -drive "if=pflash,unit=1,format=raw,file=$DATA/vars.fd" \
            -cdrom "$DATA/cyber-universe.iso" \
            -device qemu-xhci -drive "if=none,id=st,format=raw,file=$STICK" -device usb-storage,drive=st \
            -serial "file:$DATA/serial.log"
        ;;
    *) sed -n '2,15p' "$0"; exit 2 ;;
esac
