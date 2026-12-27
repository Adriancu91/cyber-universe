# Foaia pentru sesiunea OS: cum se folosește `cyber_media`

Scrisă de Navigator, 25 dec 2026 (sesiunea 69), după nota centrului la C-199 (25 dec 10:05): decodarea filmelor și a sunetelor e a Navigatorului, ca bibliotecă de sine stătătoare; **scoaterea pe placa de sunet și pe ecran e a sesiunii OS**. Aici e ce primește OS-ul și ce trebuie să facă el.

## Ce dă biblioteca
- Crate-ul `navigator/media/` = `cyber_media`: `no_std` + `alloc`, ediția 2024, fără dependențe, fără `unsafe`. Se construiește cu `cargo build --release --lib --target x86_64-unknown-none`.
- Un singur apel pentru un fișier întreg de sunet:

```rust
let sunet = cyber_media::decode(&octeti, cyber_media::Limit::default())?; // None = nu-l știm sau e stricat de la început
let rata = sunet.rate;            // eșantioane pe secundă, pe canal
let canale = sunet.to_f32();      // Vec<Vec<f32>>, câte o listă pe canal, valori între -1 și 1
```

- `Limit { samples }` = câte eșantioane poate scoate (toate canalele la un loc); implicit 2^27 (512 MiB de `f32`). Un fișier mai lung e tăiat acolo, nu cade.
- `cyber_media::sniff(&octeti)` spune felul fișierului după primii octeți (`Kind::Wav`, `Flac`, `Vorbis`, `OggFlac`, `OggOpus`, `WebmOpus`), fără să decodeze.
- **Ordinea canalelor** e mereu cea din WAV / Web Audio: stânga, dreapta, centru, joase (LFE), spate stânga, spate dreapta (Vorbis e pus în ordinea asta de bibliotecă).

## Ce știe azi
WAV (PCM 8–32 de biți, float 32 / 64, A-law, µ-law, RF64), FLAC (și în Ogg), Ogg Vorbis, **Opus** în Ogg și în WebM (doar stratul CELT: muzica și tot ce înregistrează `MediaRecorder` aici; un fișier cu vorbire SILK dă `None`). Nu știe încă: MP3, AAC, Opus SILK; din filme știe VP8 întreg (mai jos) — VP9, AV1, H.264 nu.

## Pozele JPEG
`cyber_media::jpeg::decode(&octeti, maxim_pixeli)` → `Some(Picture { w, h, rgba })` (RGBA, alfa 255), sau `None` (nu e JPEG, e un fel rar, ori are mai mulți pixeli decât `maxim_pixeli`). Gazda îl poate folosi la `Pagina::decode_picture` / `picture_of` pentru `<img>`; `cyber_pagina` îl folosește singură la `createImageBitmap`. `cyber_media::jpeg::encode(w, h, &rgb, calitate)` scrie JPEG (îl folosește `<canvas>`).

## Filmele scrise de noi (VP8, WebM)
`cyber_media::vp8::Encoder::new(w, h, calitate)` → `encode(&y, &u, &v)` / `encode_rgba(&rgba)` dă un cadru-cheie VP8, `encode_frame(&y, &u, &v, cheie)` / `encode_rgba_frame(&rgba, cheie)` și cadre intermediare; `cyber_media::webm::file(&piste, &cadre)` (sau `header` + `cluster`) scrie fișierul .webm. `cyber_pagina` le folosește singură la `MediaRecorder`; **gazda nu are nimic de făcut.**
Sunetul: `cyber_media::opus::Encoder::new(canale, biti_pe_secunda)` → `encode(&esantioane)` (960 pe canal, intercalate, între -1 și 1, la 48 kHz) dă un pachet Opus de 20 ms; `opus::DELAY` (120) = `pre_skip`; `opus::ogg_file` scrie un .opus, `webm::Track::Opus` o pistă WebM. OS-ul îl poate folosi și singur (de exemplu pentru sunetul înregistrării ecranului).

## Ce face OS-ul (gazda)
1. **`decodeAudioData`** din pagini: nimic de făcut — `cyber_pagina` cheamă singură `cyber_media` înainte de `Pagina::decode_sound`. Gazda răspunde la `decode_sound` doar pentru ce nu știe biblioteca (azi MP3, AAC, Opus SILK), sau `None`.
2. **`<audio>` / `<video>`:** când vine fișierul (`Pagina::open_media`), gazda poate chema `cyber_media::decode` pe octeți și ține eșantioanele; la `Pagina::media_state` le trimite plăcii de sunet din locul `at`, cu viteza `rate` și tăria `volume` (sau tăcere când `playing` e fals). Durata pentru `open_media` o dă `cyber_pagina::media::read` sau, la fel de bine, `frames() / rate`.
3. **`canPlayType`** (`Pagina::can_play`): gazda spune `2` („probably”) pentru `audio/wav`, `audio/flac`, `audio/ogg; codecs=vorbis`, `audio/ogg; codecs=flac`, `audio/ogg; codecs=opus`, `audio/webm; codecs=opus` **doar dacă** le și cântă prin pasul 2; altfel rămâne `0`.
4. Placa de sunet: dacă rata ei (`Pagina::sound_rate`, implicit 48 000) diferă de `sunet.rate`, schimbarea ratei e a gazdei (sau folosește `cyber_pagina::sunet::at_rate`, care o face deja pentru Web Audio).

## Cum se verifică
`cargo test --release` în `navigator/media/` (10 teste, fișiere mici în `tests/date/`). Setul mare, cu ffmpeg doar în cloud: `README.md` de lângă. Ce s-a decodat la bit și cu ce sursă: `PROVENIENTA.md`.

## Decodorul VP8 (sesiunea 73)
`cyber_media::vp8_dec::Decoder::new()` — unul pe film: ține cadrele de referință (ultimul, „golden”, „altref”) și probabilitățile de la un cadru la altul. `decode(&octeții_cadrului)` → `Ok(Frame { width, height, y, u, v, show, … })` (Y la mărimea întreagă, U și V la jumătate rotunjit în sus, rând după rând, fără margini; `show == false` = un cadru „altref” care nu se arată, dar trebuie decodat), `Err(Error::Broken)` (stricat, ori un cadru intermediar fără un cadru-cheie înainte), `Err(Error::TooBig)`. Octeții unui cadru sunt cei ai unui bloc WebM (`SimpleBlock`) sau ai unui cadru IVF; cadrele se dau în ordinea din fișier. Pe 276 de filme de probă (59 făcute de `libvpx`, cu cadre intermediare, ascunse, „golden”, toate profilele; 217 ale codorului nostru), fiecare cadru arătat e identic la octet cu ce dă ffmpeg. **De la gazdă (recomandat):** la `<video>` / `VideoDecoder` cu VP8, octeții fiecărui cadru din WebM la `decode`, iar cadrele cu `show` la ecran (din YUV în RGB e treaba gazdei, ca la desenul ei de acum).

## Cititorul WebM (sesiunea 74)
`cyber_media::webm_dec::read(&octeti)` → `Some(Film { tracks, frames, duration_ns })`: pistele (`number`, `kind` — `Video` / `Audio`, `codec` — `"V_VP8"`, `"A_OPUS"`, `"A_VORBIS"` …, `width`, `height`, `rate`, `channels`, `private`, `delay_ns`) și toate cadrele în ordinea din fișier (`track`, `time_ns`, `key`, `start`, `len` = unde stau octeții lor). `film.seconds()` = durata. `webm_dec::sound(&film, &octeti, Limit)` decodează sunetul primei piste Opus (CELT) sau Vorbis. Merge și pe fișierele live (mărimi necunoscute), pe toate trei felurile de „lacing”, și pe fișiere tăiate (dă ce a venit). **`cyber_pagina` îl folosește singură** pentru `<video>` cu WebM VP8 când gazda nu știe filmul (`navigator/pagina/README.md`, „Sesiunea 74”): gazda nu are nimic de făcut aici, doar să arate imaginea (`Page::film_picture`).

## Codorul Opus cu cadre scurte (sesiunea 75)
`cyber_media::opus::Encoder::with_frame(canale, biți_pe_secundă, lm)` — cadre de `120 << lm` eșantioane (`lm` 0 … 3: 2,5, 5, 10, 20 ms; `Encoder::new` = 20 ms, ca înainte); `enc.frame()` = câte eșantioane pe canal cere `encode`. `enc.vbr = true`: un cadru de tăcere iese în 3 octeți. Pe 4 × 90 de sunete, decodorul de referință ajunge la fiecare pachet în starea codorului. **De la gazdă: nimic** (`AudioEncoder` din pagină îl folosește singur).
