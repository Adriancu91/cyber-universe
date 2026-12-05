# P6-TUF-04 — Coșul de gunoi în managerul de fișiere

> Coada laboratorului TUF, unealta #2 (`laborator-tuf/COADA-UNELTE.md`, ideea #16 din `idei-ubuntu.md`). Ramura
> `wip/tuf-cos`; sesiunea OS verifică și unește. (P6-TUF-03 rămâne rezervat pentru comenzile semnate ale panoului.)

## Scop
În Files, „Șterge” nu mai șterge: **mută în coș**, de unde fișierul sau dosarul se poate pune la loc. Ștergerea
definitivă e separată (doar din coș) și cere mereu confirmare. Protejează de greșeli (și, mai târziu, de un agent care
șterge din greșeală).

## Pași
1. Biblioteca coșului, `user/src/cos.rs` (inclusă de programele cu memorie, ca `cauta.rs`):
   - fiecare disc are coșul lui, `<disc>/.cos/` (ex. `/usb/.cos`); mutarea e o redenumire pe același disc, deci nimic
     nu se copiază și merge și cu dosare mari;
   - `<disc>/.cos/.unde` ține minte de unde a venit fiecare lucru (`nume<TAB>calea veche`, câte un rând);
   - un nume care e deja în coș primește „ (2)”, „ (3)”...;
   - repunerea duce lucrul înapoi la locul lui; dacă dosarul vechi nu mai există, îl pune sus pe disc; dacă acolo există
     deja ceva cu același nume, refuză („exista deja”);
   - ștergerea definitivă a unui lucru din coș și golirea coșului.
2. Files (`user/src/bin/files.rs`):
   - `s` / „Sterge” = mută în coș, imediat (nu mai trebuie al doilea `s`, pentru că se poate repune);
   - butonul „Cos” (`b`) deschide coșul discului curent; acolo fiecare rând arată „din <dosarul vechi>”;
   - în coș: „Repune” (`i`), `s` = șterge definitiv (al doilea `s` confirmă), `g` = golește coșul (al doilea `g` confirmă);
   - coșul și fișierul `.unde` nu se văd în liste;
   - unde nu se poate face coș (un disc fără redenumire, ex. discul din memorie), `s` cere al doilea `s` și șterge
     definitiv, ca înainte;
   - pe stick, după fiecare schimbare se scrie imediat tot pe stick (ca până acum).

## Fișiere
`user/src/cos.rs` (nou), `user/src/bin/files.rs`, `kernel/src/main.rs` (testul `files-usb`), `tests/scenarios.txt`
(`files-usb`, `sysapps`), `tests/screens/files-usb.png`, `tests/screens/sysapps.png`, `user/README.md`.

## Test
Scenariul QEMU `files-usb` (taste și clicuri simulate, pe o copie a stickului):
- `s` pe un dosar plin îl mută în `/usb/.cos`, iar `.unde` are rândul `copie<TAB>/usb/copie`;
- `b` + `i` îl repune, cu tot conținutul identic;
- mutat din nou, în coș primul `s` nu șterge, al doilea șterge definitiv;
- un dosar nou mutat în coș; primul `g` nu golește, al doilea golește;
- captura `tests/screens/files-usb.png` arată coșul cu „din /usb”.
`sysapps` verifică în continuare ștergerea pe disc (acum în coșul `/disk/.cos`).

## Riscuri
- **Coșul ocupă loc pe disc** până e golit. Golirea e doar manuală (centrul, 09:35: fără golire automată).
- **Răspunsul centrului (5 dec, 09:35):** ștergerile agentului trec prin coș = DA; golire automată = NU (golirea doar
  la cererea lui Adrian). Agentul de bord nu are azi nicio unealtă care șterge fișiere ale utilizatorului (doar își
  rescrie propriile fișiere), deci nu e nimic de mutat acum. Regula e scrisă în antetul lui `src/agent_tools.rs`: o
  unealtă de ștergere viitoare folosește `cos::move_to_bin`. Editorul și actualizarea șterg doar fișiere proprii
  (copii temporare), nu fișiere ale lui Adrian.
- **`.unde` pierdut sau stricat:** lucrurile rămân în coș și se repun sus pe disc.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Comportamentul observat al coșului din Windows și Ubuntu (ștergerea mută, „Restaurare” duce înapoi, golirea e separată);
ideea #16 din `laborator-tuf/idei-ubuntu.md`. Implementarea e a noastră, peste apelurile `rename` / `remove` existente.
