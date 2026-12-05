# P6-TUF-61 — Înregistrarea audio (coada #59 a laboratorului TUF), doar în QEMU deocamdată

## Scop
Sunet de la microfon (sau de la intrarea de linie) salvat ca WAV, prin placa HD Audio de la #22 / P6-TUF-24.
Încercat doar în mașina virtuală până se verifică OS-ul pe laptop.

## Pași
1. `kernel/src/drivers/hda.rs`:
   - drumul de intrare: un pin cu intrare (microfon întâi, apoi linie, apoi aux) până la un ADC, prin mixere / selectoare
     (căutare în adâncime, cel mult 5 noduri); pornit (D0), selectat, amplificatoarele de intrare la 0 dB, pinul cu
     intrarea activă, ADC-ului i se spune formatul (48 kHz, 16 biți, stereo) și eticheta 2;
   - primul flux de intrare (0x80) cu inel propriu de 128 KiB în 4 bucăți; inelul e umplut cu 0xA5 înainte de pornire
     și după fiecare citire, ca o placă ce nu scrie să nu treacă drept liniște;
   - `record_start` / `record_update` (poziția LPIB) / `record_read` (copiază ce s-a prins, sare peste ce s-a scris peste
     dacă programul a întârziat, numără depășirile) / `record_stop`; firul de urmărire oprește singur o înregistrare
     pe care nimeni n-o mai citește 2 s;
   - `sunet` arată și intrarea.
2. `SYS_AUDIO` operațiile 7 (pornește), 8 (citește), 9 (oprește): doar programele sistemului; un modul instalat primește
   `E_DENIED` chiar dacă are dreptul `sunet`. Jurnalul scrie cine a pornit înregistrarea.
3. `user/src/bin/inregistrare.rs`: fereastra (Pornește / Oprește, ceasul, bara de nivel) și terminalul
   (`inregistrare <secunde> [fisier.wav]`); sunetul merge întâi într-un fișier ascuns `.<nume>.tmp`, apoi WAV-ul se
   scrie cu antetul cu mărimile finale și sunetul copiat după el; nu scrie peste un fișier existent; cel mult 10 minute.
4. Lansator: „Înregistrare audio”. Ajutor: `inregistrare.txt`.

## Fișiere
`kernel/src/drivers/hda.rs`, `kernel/src/syscall/mod.rs`, `kernel/src/main.rs`, `kernel/Cargo.toml`, `user/src/lib.rs`,
`user/src/bin/{inregistrare.rs,lansator.rs}`, `boot/initrd/ajutor/inregistrare.txt`, `tests/scenarios.txt`.

## Test
Scenariul `inregistrare` (QEMU `intel-hda` + `hda-micro`, `-audiodev none`: microfonul dă liniște): drumul pin 0x05
(microfon) -> ADC 0x04; `inregistrare 2 /disk/proba.wav` = WAV corect de ~2 s (382 384 octeți), sub 1 % octeți 0xA5
(deci placa a scris tot sunetul), fișierul temporar șters; fișier existent și 0 secunde refuzate; fereastra
înregistrează ~2 s și salvează `inregistrari/inregistrare-001.wav` (captura `inregistrare.png`); o înregistrare
necitită se oprește singură. Trec și `sunet`, `player`, `video`, `dispozitive` (`hda-duplex`: găsește intrarea de
linie), `lansator`, `ajutor`, `f1`.

## Riscuri
- În QEMU microfonul dă doar liniște: se verifică drumul, ritmul (48 000 de cadre pe secundă) și scrierea de către
  placă, nu un sunet adevărat. Pe laptop (codec Realtek) trebuie verificat cu centrul: pinul de microfon intern poate
  cere VRef sau un amplificator de câștig.
- Un program care citește prea rar pierde sunet (depășirile se numără și apar în jurnal).

## Surse
Specificația publică Intel High Definition Audio 1.0a (fluxuri de intrare, verbele de amplificator și pin);
formatul RIFF / WAV. Cod scris de la zero.
