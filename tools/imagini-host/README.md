# imagini-host — decodoarele de imagini ale sistemului, testate pe host

- **Ce face:** compilează pentru host fișierele din `user/src/` (`png.rs`, `jpeg.rs`, apoi `gif.rs`, `webp.rs`) și le compară
  cu PIL pe imagini făcute de noi (`fa-imagini.py` → `date/`; lângă fiecare fișier X, `X.rgb` = pixelii lui PIL).
- **Cum se testează:** `cargo test --release` (în acest dosar). Imaginile se refac cu `python3 fa-imagini.py`.
- **Depinde de:** nimic (testele citesc fișierele din `date/`); PIL doar pentru a reface imaginile.
- **Surse:** decodoarele sunt scrise după specificațiile publice (vezi antetul fiecărui fișier din `user/src/`).
