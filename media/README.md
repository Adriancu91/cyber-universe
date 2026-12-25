# `cyber_media` — decodarea sunetelor și a filmelor

Biblioteca navigatorului care face din octeții unui fișier eșantioane de sunet (și, mai târziu, cadre de film). Doar calcul: scoaterea pe placa de sunet și pe ecran e a sesiunii OS. `no_std` + `alloc`, fără dependențe, fără `unsafe`; nu cade pe niciun fișier, oricât de stricat, și nu cere mai multă memorie decât îi dă `Limit`.

## Ce știe acum
- **JPEG** (ITU-T T.81, JFIF): decodorul de bază, extins pe 8 biți și progresiv (Huffman), 1 / 3 / 4 componente (gri, YCbCr, RGB, CMYK și YCCK cu marcajul Adobe), orice eșantionare, intervale de repornire; codorul de bază (4:2:0, calitatea 0–1) pentru `<canvas>`. Nu știe: codarea aritmetică, 12 biți, fără pierderi (rare pe web).
- **FLAC** (RFC 9639), și în Ogg (10.1): tot formatul — 4 până la 32 de biți, 1–8 canale, canalele legate (stânga/diferență, mijloc/diferență), blocuri de mărime fixă sau schimbătoare, biții „irosiți”, sumele de control. Un cadru stricat e sărit și se caută următorul.
- **Ogg Vorbis** (RFC 3533 + specificația Vorbis I): tot ce face `libvorbis` (floor 1, reziduurile 0 / 1 / 2, canalele cuplate, blocuri scurte și lungi), cu începutul și sfârșitul tăiate după granule; canalele ies în ordinea WAV (stânga, dreapta, centru, joase, spate). Lipsește floor 0 (nefolosit azi).
- **WAV**: PCM de 8 / 16 / 24 / 32 de biți, float de 32 / 64, A-law și µ-law, `WAVE_FORMAT_EXTENSIBLE`, RIFX, RF64.

- **VP8** (RFC 6386), codorul: cadre-cheie și cadre intermediare (fiecare macrobloc copiat din cadrul de dinainte sau desenat din nou, cel mai ieftin dintre ele), predicția 16×16 / 8×8, calitatea 0–1; cadrele lui decodate de ffmpeg sunt identice la bit cu reconstrucția lui. **WebM**: scrierea fișierului (EBML / Matroska), piste VP8 și Opus.

## Cum se folosește
Foaia pentru sesiunea OS (ce face gazda cu eșantioanele): `INTERFATA.md`.

`cyber_media::decode(&octeți, Limit::default())` → `Sound { rate, samples }`; `sound.to_f32()` dă canalele între -1 și 1. `cyber_pagina` o folosește la `decodeAudioData` (înainte de a întreba gazda).

## Cum se verifică
- `cargo test --release` (fișierele mici din `tests/date/`: MD5-ul scris de codor în fișier, un flux cu blocuri de mărimi diferite, WAV-uri făcute în test, fișiere stricate).
- Setul mare, cu ffmpeg (doar în cloud): `sh tools/set_proba.sh /tmp/set <copia WPT>` și `cargo run --release --example compara -- /tmp/set 300` — FLAC și WAV decodate la bit ca ffmpeg, Vorbis cu cel mult 0,0001 față de `libvorbis`, apoi fiecare fișier de 300 de ori stricat.
- Pozele JPEG: `python3 tools/set_jpeg.py /tmp/jset <copia WPT>` (cere PIL și ffmpeg) și `cargo run --release --example jpeg -- /tmp/jset 300` — fiecare poză față de libjpeg (media ≤ 1, cel mai mult 12), apoi fiecare de 300 de ori stricată.
- Filmele VP8 / WebM: `cargo run --release --example vp8 -- /tmp/vset [calitate]` — 14 filme făcute în program, scrise în .webm, decodate de ffmpeg și comparate la bit cu reconstrucția codorului; al treilea număr = un cadru-cheie la câte cadre (1 = toate).
- Construire pentru OS: `cargo build --release --lib --target x86_64-unknown-none`.

## Urmează
Opus (RFC 6716; codorul, pentru `MediaRecorder` cu sunet, așteaptă răspunsul centrului despre codul de referință), MP3, AAC, floor 0 la Vorbis; apoi filmele: VP8 (RFC 6386), VP9, AV1, H.264.
