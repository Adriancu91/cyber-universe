# Release-uri păstrate (nu se șterg niciodată)

Comanda C-17 (Adrian, 2026-10-23): un Release **testat pe hardware** (apare într-un `rezultate/…/REZULTAT.md` din hub) sau
**punct de revenire** nu se șterge. CI-ul (`.github/workflows/ci.yml`, jobul `release`) citește tabelul de mai jos și sare peste
fiecare tag din prima coloană când curăță Release-urile vechi (păstrează în rest ultimele 5).

Cum se adaugă unul: un rând nou în tabel, cu tag-ul exact în prima coloană (`| os-NNN | …`).
Un Release care nu mai există se poate republica din fișierele originale cât timp artefactul rulării CI există (90 de zile):
Actions → „Republica un Release păstrat” → tag + id-ul rulării (`.github/workflows/republica.yml`).

| Tag | Commit | Rularea CI (id) | Motiv | Există la Releases |
|---|---|---|---|---|
| os-120 | 06c69c9 | — | Testul 3 pe laptop (2026-10-22) | nu (șters de curățarea veche; se poate reconstrui din commit) |
| os-125 | ffc342b | 39741529918 | Testul 4 și testul 6 pe laptop (2026-10-22): primul inel RX care merge | nu (artefactul există până în ian. 2027) |
| os-136 | 2a21649 | 39782323694 | Testul 5 pe laptop (2026-10-22) | nu (artefactul există până în ian. 2027) |
| os-138 | 617f817 | 39792543728 | Testul 6 pe laptop (2026-10-22): prima ieșire pe internet (cald, varianta cache) | nu (artefactul există până în ian. 2027) |
| os-150 | af7cd3d | 39830543552 | Testul 7 pe laptop (2026-10-22): internet prin ICS, rece și cald | republicat (C-17) |
| os-161 | d2da9e0 | 39891003818 | Prima pornire pe workstation (2026-10-23 09:45) | republicat (C-17) |
| os-187 | 972fa21 | — | Punct de revenire `stabil-2026-10-23` (C-16): 9f67d7b + o reparație doar în test | da |
| os-295 | 76866fb | 43202037669 | Testul cu variante pe workstation (C-108/C-111) și ASUS TUF pornit până la desktop (C-109), 2026-11-12 | da |
| os-647 | ae4b728 | 48296725599 | GATA DE TEST 9 dec 2026: primul Release cu reîncercarea E10 (P6-413), rândul SMI al paznicului (P6-411) și pachetul F7 (`--pasi-513 N`, `--norme-grupuri`, P6-409 / P6-410) | da |
| os-654 | 03c5c41 | 48488757282 | GATA DE TEST 10 dec 2026 (Release la cerere, nota centrului C-191 07:15, P6-428): treptele C191-7 1–4 (P6-423, P6-425, P6-426, P6-427) + navigatorul N2 (P6-424); proba: treapta 1 | da |
| os-658 | b91c514 | 48628693033 | GATA DE TEST 11 dec 2026 (Release la cerere, P6-431): verdictul rulării lungi întreg în raport, media pe ferestre de 100 / 500 de pași, rândurile procesorului din 100 în 100 (+ P6-429 paznicul pe nucleu, oprit fără cheie); proba: treapta 2 C191-7 | da |
| os-665 | a729d7f | 48746430182 | GATA DE TEST 11 dec 2026 (Release la cerere, P6-436, nota centrului C-197 09:25): paznicul pe nucleu (`739ba45`, `paznic proba-nucleu` permis în lista automată) + `--rata-kronos` (P6-435 a, oprit implicit); proba: paznicul pe nucleu | da |
| os-668 | 2038f7a | 48817419141 | GATA DE TEST 11 dec 2026 (Release de noapte, codul `d731519`): `--adunare-loturi` (P6-435 d, lot 12 × adunare 2 ca Kronos) + `--start-pachet` (P6-435 b) + motivul refuzului reparat (P6-437); proba: memoria la lot 12 (`--adunare-loturi`, 200 de pași) | da |
| os-673 | 13d5de2 | 48895985229 | GATA DE TEST 12 dec 2026 (Release la cerere, CI 673, părțile tăiate de timp reluate verzi): regula C-197 de căldură pornită implicit pe rulările lungi (P6-441) + ceasul termic cu cheia și punctul de control AHCI 128 KiB (P6-438 / P6-439) + `std`-ul Rust (P6-440); codul dovedit la 3A bis (`cand-668a`); proba: treapta 4 (prima noapte în OS) | da |
| os-690 | a8eaa1b | 49114824920 | GATA DE TEST 13 dec 2026 (Release la cerere, CI 690, P6-449, publicat 19:30 RO): codul `cand-673b` (`0253da9`: PLAN-OS 1.4 `--adunare-loturi-4`, `antrenare copiaza-pachet` `420ad82`, reparația nopții `61c14bd`) + timpul ultimului rând fără întoarcere înapoi (`fetch_max`, P6-448) + doar limite de timp în CI; NU are P6-450 / P6-451; proba: 1.4 și noaptea, ca pe `cand-673b` | da |
| os-708 | 8877d43 | 49314641555 | GATA DE TEST 15 dec 2026 (Release programat, CI 708 verde 43 / 43, publicat 14 dec 20:33 RO; codul `a621137`): față de `os-690` are notele Kronos 1.5 (P6-450), ecranul viu 2.4 (P6-458), reluarea 3.2 (P6-459), oprirea de urgență și `ore-max` C-200 (P6-463 / P6-464), scurgerea #513 reparată (P6-465); NU are P6-470 (lista liberă) și P6-471 (punctul de control păzit); proba: 1.4, 1.5, 2.4, 3.2, C-200 nivelurile 2–3 | da |
| os-739 | 39bb476 | 49790694465 | GATA DE TEST 16 dec 2026 (Release programat, CI 739 verde 43 / 43): față de `os-708` are lista liberă (P6-470 / 477 / 478), punctul păzit (P6-471), G1 (P6-482), rezerva de RAM la 6 × 4 (P6-498) și ecranul scris adunat de toate nucleele (P6-501); fără P6-506 / P6-507 (raportul rulărilor lungi) | da |
| os-752 | 003d38a | 49993273227 | GATA DE TEST 17 dec 2026 (Release programat, CI 752 verde, publicat 12:25 RO; codul `f4e638d`): față de `os-739` are raportul rulărilor lungi întâi pe discul propriu și care nu mai stă după ecran (P6-506 / 507 / 510), un lacăt pe fiecare disc (P6-512), e-mailul până la vestea scrisorilor noi; fără P6-521 (memoria de sub 4 GiB) și P6-522 (jurnalul de 361 MB), deci nu pentru rulări lungi | da |
| os-766 | 72e2c8d | 50235762256 | GATA DE TEST 18 dec 2026 (Release programat, CI 766 verde, publicat 11:29 RO): față de `os-752` are memoria de sub 4 GiB păstrată pentru plăci (P6-521), jurnalul plăcii care nu mai crește (P6-522), reluarea care compară semnătura punctului (P6-525), rândurile procesorului în fișierul lor mic (P6-534), faza pe bucăți doar în SIMULARE (P6-519) și e-mailul până la semnătură; fără copierea modelelor pe stick (P6-537) și fără steaua din e-mail (P6-536) | da |
| os-778 | bb32c48 | 50450308897 | GATA DE TEST 19 dec 2026 (Release programat, CI 778 verde, publicat 11:16 RO; codul `719f66f`): față de `os-766` are coada din hub cu liste întregi (P6-549), modelele copiate pe stick (P6-537), actualizarea semnată (P6-550), OS-ul pornit și instalat pe SSD (P6-551 … P6-553); fără P6-554 și P6-555 | da |
| os-786 | 5ab06b2 | 50576774047 | GATA DE TEST 20 dec 2026 (Release la cerere, CI 786 verde, publicat 09:28 RO): față de `os-778` are Kronos pornit din OS (P6-554), cheile și pe SSD (P6-555), al doilea model al aceluiași rând păstrat (P6-556), captura fără seif (P6-557), raportul listei cu sfârșitul păstrat (P6-558); proba: K-1 | da |
| os-795 | 8cab6ee | 50741788565 | GATA DE TEST 21 dec 2026 (Release programat, CI 795 verde, publicat 11:13 RO): față de `os-786` are puntea Claude, oprită implicit (P6-559 … P6-563); fără P6-564 … P6-569 (1.9 pe placă, firmware-ul pe SSD, semnul releului, meniul Start), care sunt în `cand-795a`; nu cere probă pe placă | da |
