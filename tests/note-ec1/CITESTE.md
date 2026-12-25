# Proba comenzii `kronos --note-ec1` (scenariul `kronos-note-ec1`)

- `tests/disk/note-ec1/ec1/`: un dosar EC-1 mic, cu **texte fără sens** (silabe la întâmplare). Nu sunt întrebări de examen și nu sunt
  date de antrenare. `ec1-stricat/`: același manifest, cu un fișier schimbat și restul lipsă (trebuie refuzat).
- `referinta.json`, `referinta_20.md`: ce scrie unealta Kronos (`unelte/examen_ec1.py noteaza`, neschimbată, Python 3.12, PyTorch pe
  procesor) pe același dosar și pe `tests/kronos/mic_q8_0.kgr` desfăcut în `model.pt`.
- Făcute de `fa_proba.py` (hub, `echipa-25/e25-integrator/legari/note-ec1/proba/`). `tools/after-kronos-note-ec1.sh` compară.
