# P6-TUF-12 — Lansator cu căutare (coada #10 a laboratorului TUF, idei #11)

## Scop
Programele se pornesc scriind câteva litere, nu căutând prin meniul Start. Meniul arată cel mult 28 de programe, iar în `/bin` sunt deja mai multe.

Căutarea se face:
- după nume (`files`);
- după titlul în română („Fisiere”);
- după la ce folosește programul: „proces” găsește monitorul, „setari” setările, „stick” fișierele.

## Pași
1. Programul nou `/bin/lansator`:
   - are o căsuță „Cauta:” și lista programelor potrivite, cel mai bun primul;
   - fiecare cuvânt scris trebuie să se potrivească: numele întreg, începutul numelui, un cuvânt din titlu, titlul, cuvintele-cheie;
   - Enter pornește programul ales, sus/jos alege, clic pornește, Esc închide;
   - `lansator <text>` pornește cu textul deja scris.
2. Catalogul de titluri și cuvinte-cheie e în program. Un program necunoscut din `/bin` apare doar cu numele lui. Programele interne (`desktop`, `gh-ia`, `gh-trimite`) nu apar.
3. Desktopul:
   - butonul „Cauta” de lângă Start deschide lansatorul;
   - o literă scrisă pe desktop deschide lansatorul cu acea literă.
   Anunțurile de pe bară (repornire, cădere) se mută după buton.

## Fișiere
- `user/src/bin/lansator.rs` (nou)
- `user/src/bin/desktop.rs`
- `kernel/src/main.rs` (testul)
- `kernel/Cargo.toml`
- `tests/scenarios.txt`

## Test
Scenariul `lansator`: 19 verificări, plus captura `tests/screens/lansator.png`. Verifică:
- butonul Cauta deschide lansatorul;
- căutările „fis”, „proces”, „setari”, „stick”, „zzz” (nimic), „despre” și „jurnal” dau primul rezultat așteptat;
- Enter pornește Jurnale și lansatorul se închide;
- litera „m” scrisă pe desktop deschide lansatorul cu monitorul primul;
- Esc închide lansatorul.

Trec și `desktop`, `sysapps`, `cadere` și `log`. În `log`, lista `/bin` e scurtată la ce încape în rândul de jurnal.

## Riscuri
- **Catalogul e scris de mână.** Un program nou fără rând în catalog se găsește doar după nume, până primește rând.
- **Doar programe.** Căutarea în setări e coada #11; căutarea în fișiere poate veni mai târziu, aici.

## Surse
Doar idei: căsuțele de căutare și pornire ale sistemelor desktop (scrii, vezi, apeși Enter). Codul e de la zero.
