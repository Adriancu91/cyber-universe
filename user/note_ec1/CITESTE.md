# note_ec1 — notele de conversație EC-1 ale lui Kronos (N1–N5) și fișierele lor

- **Ce face:** regulile examenului EC-1 (`unelte/examen_ec1.py` din proiectul Kronos): textul dat modelului, tăierea răspunsului,
  potrivirea cheilor, numerele, biții pe octet, raportul JSON și fișierul celor 20 de răspunsuri, la fel la literă ca unealta.
  Modelul stă în spatele trăsăturii `Model`; aici nu e niciun text de examen.
- **Cine îl folosește:** `user/src/ec1.rs` (`kronos --note-ec1 <dosar>`).
- **De unde vine:** hub, `echipa-25/e25-note/note_ec1/` (Echipa 25, cod propriu, `no_std + alloc`, fără dependențe), copiat neschimbat.
  Regulile citite din cod: `REGULI-NOTARE.md`; sursele: `PROVENIENTA.md`, amândouă acolo. Tabelele Unicode sunt cele din
  Python 3.12 (Unicode 15.0), versiunea lui Kronos: nu se înlocuiesc cu `user/src/unicode.rs`.
- **Cum se testează:** `cargo test` în hub (vectorii, 1,1 MB, stau acolo); în OS, scenariul `kronos-note-ec1`.
