# imagini-host — decodoarele de imagini ale sistemului, testate pe host

- **Ce face:** compilează pentru host fișierele din `user/src/` (`png.rs`, `jpeg.rs`, apoi `gif.rs`, `webp.rs`) și le compară
  cu PIL pe imagini făcute de noi (`fa-imagini.py` → `date/`; lângă fiecare fișier X, `X.rgb` = pixelii lui PIL).
- **Cum se testează:** `cargo test --release` (în acest dosar). Imaginile se refac cu `python3 fa-imagini.py`.
- **Depinde de:** nimic (testele citesc fișierele din `date/`); PIL doar pentru a reface imaginile.
- **Toleranțe:** PNG, GIF, WebP fără pierderi = identic; JPEG și WebP cu pierderi = câteva niveluri (transformata inversă,
  conversia YUV → RGB și interpolarea crominanței sunt ale noastre, nu ale libjpeg / libwebp). Fișierele tăiate sau
  stricate trebuie refuzate fără panică.
- **Surse:** decodoarele sunt scrise după specificațiile publice (vezi antetul fiecărui fișier din `user/src/`). Pentru
  WebP cu pierderi: RFC 6386 (VP8); tabelele lui constante (probabilități, pași de cuantizare) sunt extrase din textul
  RFC de `tools/vp8-tabele.py` în `user/src/webp_tabele.rs` (date din specificație, nu cod).
