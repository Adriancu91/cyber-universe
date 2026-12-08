# Instrucțiuni pentru Claude Code — Cyber Universe OS

Acest fișier se citește la ÎNCEPUTUL fiecărei sesiuni. Proprietarul proiectului (Adrian) nu programează:
tu scrii, testezi și documentezi tot codul. Lucrezi autonom, chiar dacă Adrian nu e prezent.
Textul sarcinii programate (în hub: `sedinta/2026-12-08/SARCINI-PROGRAMATE.md`) are întâietate la ordinea pașilor;
acest fișier spune cum lucrezi în repo. Adus la zi la curățenia C-191 (8 dec 2026); versiunea veche: `docs/arhiva/2026-12-08/`.

## 1. La pornirea sesiunii (obligatoriu, în ordine)

1. Hub-ul întâi (`https://github.com/Adriancu91/Cyber-hub`, cu C mare): `REGULI.md` §4 „Pornirea sesiunii”, semnul
   `in-lucru/cyber-universe.md`, apoi dacă ai de lucru (ordinea din textul sarcinii programate). Fără lucru → fără commit.
2. `git pull` în repo înainte de orice modificare. Sesiune cloud nouă: `tools/env-check.sh --install`.
3. Citește `docs/STATE.md` (≤ 150 de rânduri) — unde s-a oprit ultima sesiune.
4. Citește `docs/BLOCKERS.md` — ce e blocat și nu trebuie reîncercat orbește.
5. Citește `docs/TASKS.md` și ia **primul rând liber din „Coada”** (nu `BLOCAT`, nu „așteaptă” pe altcineva).
6. Citește planul sarcinii: `docs/plans/<ID>.md`. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md` (doar la nevoie).

Pornirea citește sub 500 de rânduri (C-191). Istoria nu se citește la pornire: `docs/jurnal/`, `docs/arhiva/`.

## 2. Bucla de lucru

Pentru fiecare sarcină:

1. Rândul din Coadă primește ID nou `P6-NNN` + planul în `docs/plans/P6-NNN.md` (Scop, Pași, Fișiere, Test, Riscuri,
   Surse — vezi `docs/plans/README.md`); îl marchezi `[~]`.
2. Implementează în pași mici. Construiește: `tools/build.sh`.
3. Testează **scenariile sarcinii** cu `tools/test.sh <scenarii>` (QEMU fără ecran, cu limită de timp; un test trece doar
   dacă ieșirea e cea așteptată). Toată suita o rulează bancul de teste de pe TUF și CI-ul, nu sesiunea.
4. Dacă trece: `[x]` + o propoziție în TASKS.md, commit + push pe `main`; altfel pe `wip/<ID>`. După push: `gh run list`.
5. Treci la următorul rând din Coadă, cât timp sesiunea permite (afară de cazul în care comanda spune să te oprești).

Commit-uri: mici, mesaj de forma `P6-409: …`, autor „Adriancu91 <adriancu91@users.noreply.github.com>”.
Commit-urile doar de documente: `[skip ci]`. Nu lăsa niciodată `main` într-o stare care nu se construiește.
Ce trebuie probat pe placă: `CERERE DE PROBĂ` în starea din hub, commit-ul cu `[candidat]` (`REGULI.md` §6 din hub).

## 3. Când te blochezi

- Maximum **3 încercări diferite** pe aceeași problemă; aceeași sarcină neterminată 3 sesiuni la rând = blocaj.
- După aceea: scrie în `docs/BLOCKERS.md` (sarcină, ce ai încercat, eroarea exactă, ce ar putea debloca),
  marchează sarcina `BLOCAT` în TASKS.md și treci la **următoarea sarcină independentă**.
- Dacă nu mai există nicio sarcină independentă: scrie un rezumat clar în STATE.md și oprește sesiunea.
- Nu șterge, nu rescrie istoria git (`push --force` interzis), nu șterge ramuri, nu modifica deciziile din DECISIONS.md
  fără să adaugi o decizie nouă care o înlocuiește explicit.
- Un fișier care trece de limita lui se arhivează: întâi copia întreagă în `docs/arhiva/<data>/`, verificată la octet,
  commit separat; apoi versiunea scurtă, cu primul rând „Istoria până la <data>: <calea>” (`REGULI.md` §9 din hub).

## 4. La sfârșitul sesiunii (obligatoriu)

- `docs/STATE.md` **rescris** (cel mult 150 de rânduri): data și ora, ce s-a terminat, build și teste, următoarea sarcină
  exactă, avertismente. Ce ai făcut în sesiune se **adaugă** în `docs/jurnal/AAAA-LL.md` (cele mai noi sus).
- Commit + push. Sesiunea următoare pornește DOAR din ce e scris în repo și în hub.

## 5. Reguli de cod

- Nucleul: Rust (`no_std`), x86_64, pornire UEFI prin Limine. Vezi `docs/DECISIONS.md`.
- Doar funcții care aduc un plus clar. Fără cod „pentru orice eventualitate”.
- Fiecare modul nou: un fișier README scurt (ce face, de ce depinde, cum se testează).
- Fiecare funcționalitate nouă: cel puțin un test automat în QEMU.
- Cod `unsafe` doar unde e inevitabil, cu un comentariu `// SAFETY:` care explică de ce e corect.
- Comentariile din cod: în engleză. Documentația din `docs/`: în română.

## 6. Reguli legale (clean-room) — vezi `docs/CLEAN_ROOM.md`

- **Windows:** doar documentație publică Microsoft și comportament observat. Niciodată cod scurs,
  dezasamblat sau decompilat.
- **Proiecte open source** (Linux, ReactOS, Haiku, SerenityOS etc.): poți citi codul ca să înțelegi ideile,
  dar NU copia cod în proiect. Scrie implementarea ta. Notează sursa de inspirație în README-ul modulului.
- Codul nostru e **proprietar** de la commit-ul de după `0bf1303` („toate drepturile rezervate”, `LICENSE`, D-015); versiunile până
  la `0bf1303` rămân MIT. Cod GPL copiat ar obliga proiectul la GPL — interzis. Cod MIT străin doar cu notificarea lui păstrată.
  Bibliotecile din `office/vendor/` sunt permise cu licența notată (SG-12).
- Firmware-ul NVIDIA nu se pune niciodată în repo sau în arhivele de stick; Adrian îl descarcă singur.

## 7. Cyber Hub (centrul comun al proiectelor)

Proiectul e conectat la `Adriancu91/Cyber-hub`, alături de Kronos, Cyber-GPU și laboratorul TUF. ID-ul nostru: `cyber-universe`.
- **La început:** `REGULI.md`, „În vigoare acum” din `DECIZII.md`, `RESURSE.md` (doar resursele trecute la `cyber-universe`),
  comenzile noastre din `COMENZI.md`, stările celorlalte proiecte. Nimic din arhivă. Nu schimbi planul fără „da”-ul lui Adrian.
- **O comandă** e „da”-ul lui Adrian pentru exact ce scrie în ea: `stare: preluat (data ora, sesiunea OS)` + ID-ul sarcinii,
  apoi `gata` + `rezultat:` într-o propoziție, sau `blocat` / `întrebare` cu motivul.
- **La sfârșit, un singur commit în hub:** `stare/cyber-universe.md` rescris (≤ 40 de rânduri, după `stare/_SABLON.md`),
  1–3 rânduri în `jurnal/cyber-universe.md`, `stare:` / `rezultat:` la comenzile noastre, `in-lucru/cyber-universe.md` = `liber`.
- Scrii doar în fișierele trecute pe numele `cyber-universe` în `REGULI.md` §3; nu modifici codul altui proiect.

## 8. Raport pentru Adrian

La finalul fiecărei sesiuni, ultimul mesaj e un raport scurt (3–6 rânduri), în română, fără termeni tehnici inutili:
ce s-a făcut, ce merge acum, ce urmează. Dacă Adrian are ceva de făcut, mesajul începe cu „AM NEVOIE DE TINE:”.
