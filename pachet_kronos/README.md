# pachet_kronos

**Ce face:** pachetul de antrenare al lui Kronos fără Python: tragerea ferestrelor (aceleași trageri ca `unelte/pachet_os.py`), `ferestre.bin` (KFE1 v1), `FORMAT.md`, `SHA256SUMS`, JSON-ul rețetei; și restul lanțului de date (tokenizerul W2, bucățile, bz2, XML, wikitext...).
**De unde:** scris de sesiunea `e25-pachete` a Echipei 25, în hub `echipa-25/e25-pachete/pachet_kronos/` (formatul: `FORMAT.md` de acolo). Aici e doar `Cargo.toml` + `src/` fără `src/bin/`, adus de `echipa-25/e25-integrator/legari/pachet/aduce.sh` cu suma verificată; **testele și datele lor de aur rămân în hub** (câțiva MB).
**De ce depinde:** de nimic (`no_std + alloc`).
**Cine îl folosește:** `antrenare pachet-refa <dosar> <harta.json>` (`kernel/src/shell/antrenare_pachet_refa.rs`).
**Cum se testează:** în hub, `cd echipa-25/e25-pachete/pachet_kronos && cargo test --release`; în OS, scenariul `antrenare-pachet-refa`.
**Nu se schimbă aici:** o schimbare se face în hub și se aduce din nou cu `aduce.sh`.
