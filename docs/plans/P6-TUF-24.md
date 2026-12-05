# P6-TUF-24 — Player audio / video (coada #22 a Laboratorului TUF) — PLAN

## Scop
Sunetul pe TUF (difuzoarele și căștile laptopului) și un player pentru fișierele obișnuite fără probleme de brevete:
WAV, FLAC și Ogg/Vorbis la audio; la video, întâi filmele MJPEG (fiecare cadru e o poză JPEG, pe care o știm deja
decoda), apoi un format modern. Fără sunet nu există player, deci prima treaptă e driverul.

## Pași (trepte)
1. **Driverul de sunet Intel HDA** (nucleu, `kernel/src/drivers/hda.rs`): placa de sunet a laptopului e un controler
   Intel High Definition Audio cu un codec Realtek; QEMU are același tip de placă (`intel-hda` + `hda-output`).
   - pornirea controlerului: reset, cozile de comenzi CORB / RIRB, găsirea codecurilor;
   - drumul prin codec: convertorul DAC, mixerul, pinul de ieșire (difuzor sau căști, după `pin default config`); amplificatoarele pornite, volumul pus;
   - un flux de ieșire: PCM pe 16 biți, stereo, 48 kHz (și 44,1 kHz), lista de bucăți (BDL) în memorie fizică continuă, un inel din care se cântă;
   - un apel de sistem `SYS_AUDIO_WRITE` (bucăți PCM, așteaptă când inelul e plin) și volumul în Setări.
   Doar citire și scrieri în placa de sunet; nimic în placa video.
2. **Player audio v1** (`user/src/bin/player.rs`):
   - **WAV:** PCM 8, 16 și 24 de biți, mono sau stereo, orice frecvență, convertită la 48 kHz;
   - fereastra: Play / Pauză (spațiu), înainte / înapoi 5 s (săgeți), volum (+/-), bara de timp, lista din dosar (n / p);
   - linia de comandă: `player <fisier>` și `player info <fisier>`.
3. **FLAC** (fără pierderi, format deschis, decodor mic) și **Ogg/Vorbis** (format deschis; decodorul e cel mai mare pas audio: MDCT, coduri Huffman, floor / residue).
4. **Video v1:** AVI cu MJPEG (cadrele prin `jpeg.rs`), sincronizat cu sunetul PCM din același fișier.
5. **Video v2 (opțional, plan separat):** WebM cu VP8, sau AV1 doar dacă procesorul ține pasul fără placa video.

## Fișiere
`kernel/src/drivers/hda.rs` (+ README), `kernel/src/syscall/mod.rs`, `user/src/lib.rs`, `user/src/wav.rs`, `user/src/flac.rs`,
`user/src/vorbis.rs`, `user/src/bin/player.rs`, `kernel/src/main.rs` (teste), `tests/scenarios.txt`, `tools/test.sh`
(placa de sunet a QEMU în scenariile de sunet), `user/README.md`, intrare în lansator.

## Test
- **Oracolul audio:** QEMU are o ieșire de sunet care scrie într-un fișier WAV (`-audiodev wav,path=…`). Scenariul cântă un WAV cunoscut (un ton de 440 Hz și un „bip” la început), iar `tools/after-player.sh` compară cu Python fișierul scris de QEMU cu originalul. Se verifică:
  - frecvența, cu FFT;
  - amplitudinea;
  - durata, la ±2%.
- Driverul: în jurnal, codecul găsit (id-ul vendor / device), drumul DAC → pin ales și fluxul pornit / oprit fără erori.
- FLAC și Vorbis: eșantioanele decodate identic cu `flac -d` / `oggdec`, sau cu Python, pe calculatorul de lucru (FLAC bit cu bit; Vorbis la ±1 LSB).
- Pe TUF (placa reală): un singur test cu Adrian de față, „se aude tonul?”. Cer asta separat, la momentul lui.

## Riscuri
- Codecul real Realtek poate cere pași în plus față de QEMU, de exemplu un amplificator extern pornit printr-un pin GPIO
  sau prin verbe proprii (EAPD). Driverul citește întâi tot graful codecului și îl scrie în jurnal; dacă nu se aude, ajustarea se face după acel jurnal.
- DMA-ul plăcii de sunet scrie și citește memoria fizică: bucățile vin din alocatorul de cadre, cu paza DMA existentă.
- Vorbis și video sunt mari; fiecare are treapta lui și nu blochează restul.
- Brevete: WAV / FLAC / Vorbis / MJPEG sunt libere. MP3 (brevete expirate în 2017) și H.264 (încă cu brevete) nu intră
  fără decizia lui Adrian.

## Surse
Specificația publică Intel High Definition Audio (rev. 1.0a); specificațiile publice FLAC (RFC 9639), Vorbis I (Xiph.org),
Ogg (RFC 3533), RIFF/WAVE (documentația Microsoft), AVI / MJPEG (documentația Microsoft OpenDML). Driverele altor sisteme
nu sunt citite ca cod (Linux e GPL). Codul e scris de la zero.

## Stare
- 2026-12-05: pasul 1 (driverul HDA + `/bin/sunet`) gata pe `wip/tuf-sunet`. Scenariul `sunet` trece: tonul de 440 Hz ajunge identic în WAV-ul scris de QEMU. Condițiile centrului sunt respectate: pornit la boot doar în mașina virtuală, pe hardware real doar cu `sunet porneste`, refuzat cu test de placă pe stick. Placa reală e neîncercată.
- 2026-12-05: pasul 2 (playerul WAV, `/bin/player`) gata pe `wip/tuf-player`. Scenariul `player` trece: trei fișiere cu formate diferite (16 biți stereo 48 kHz; 8 biți mono 44,1 kHz; 24 biți mono 22,05 kHz) se aud exact în WAV-ul scris de QEMU. Urmează FLAC.
- 2026-12-05: pasul 3a (FLAC) gata pe `wip/tuf-flac`. 6 fișiere FLAC făcute cu `flac` în setări diferite (fix, LPC 32, stereo decorelat, biți pierduți, 8/16/24 biți) sunt decodate de OS bit cu bit ca `flac -d`; fișierul stricat e refuzat prin CRC. Urmează Ogg/Vorbis.
- 2026-12-05: pasul 3b (Ogg Vorbis) gata pe `wip/tuf-vorbis`. 4 fișiere făcute cu `oggenc` (calități -1 / 0 / 3 / 8; 8–48 kHz; mono și stereo cuplat; blocuri scurte și lungi alternate) sunt decodate de OS la cel mult ±1 față de `oggdec`, cu același număr de eșantioane; o pagină stricată e refuzată prin CRC. Urmează video MJPEG (pasul 4).
- 2026-12-05: pasul 4 (video v1: AVI MJPEG + PCM, `/bin/video`) gata pe `wip/tuf-video`. Cadrele OS-ului sunt la cel mult 3 față de PIL (medie 0,14), inclusiv cele fără tabele Huffman. Sunetul filmului ajunge exact în WAV-ul QEMU (523 Hz, 2,000 s). Pasul 5 (WebM / VP8 sau AV1) rămâne opțional, cu plan separat.
