# P6-TUF-30 — Confidențialitate, doar afișare (coada #28 a Laboratorului TUF, idei #15)

## Scop
O pagină care îi arată lui Adrian, fără să schimbe nimic:
- ce are voie fiecare program pornit;
- ce fișiere secrete sunt pe stick sau pe disc și cine le folosește;
- că modulele nu au încă limite proprii;
- ce urme păstrează OS-ul (fișiere temporare, pagini web, coș, istoric, conversații, rapoarte);
- ce a fost refuzat de la pornire.

Retragerea drepturilor și ștergerea urmelor nu fac parte din sarcină: vin cu P6-TUF-27 și cu aprobarea lui Adrian.

## Pași
1. Nucleul: `Rights::describe` (promisiuni, căi vizibile, secrete) și `proc::rights_list`. `sysinfo` 7 dă:
   - câte un rând `prog` pentru fiecare program;
   - rânduri `secret` (doar numele fișierelor secrete prezente, niciodată conținutul);
   - rânduri `nucleu` (fișierele pe care le citește doar nucleul).
2. Programul `confidentialitate`, cu cinci pagini:
   - Programe, Secrete, Module (din managerul de module), Urme (număr de fișiere și mărime) și Refuzuri (din jurnalul nucleului);
   - `f` deschide locul în Fișiere;
   - `confidentialitate text` pentru agent.
3. `hello limitat`: un program de probă care își pune limite, cere un secret și e refuzat la pornirea altui program.
4. Lansatorul, README-urile.

## Fișiere
`kernel/src/proc/{rights,mod}.rs`, `kernel/src/syscall/mod.rs`, `user/src/lib.rs` (`privacy`),
`user/src/bin/confidentialitate.rs`, `user/src/bin/hello.rs`, `user/src/bin/lansator.rs`, `tests/scenarios.txt`.

## Test
Scenariul `confidentialitate` în QEMU:
- `hello limitat` apare ca „limitat”, cu dosarul vizibil și secretul lui;
- pagina însăși apare ca „poate tot”;
- secretul de probă `/disk/github.token` are o valoare falsă și apare „folosit acum de: hello”;
- Module: „Niciun modul instalat”;
- Urme: /tmp, pagina web, coșul și istoricul, cu mărimile exacte;
- Refuzuri: pornirea refuzată a lui `hello`;
- captura paginii Programe și trecerea prin toate paginile;
- fișierele sunt identice înainte și după.

## Riscuri
- Rândurile `secret` spun oricărui program că un fișier secret **există**, dar nu ce conține. Programele îl văd tot ascuns.
  Dacă centrul vrea, `sysinfo` 7 poate fi oprit pentru programele care și-au pus limite.
- Mărimile urmelor se calculează parcurgând dosarele, cu cel mult 5000 de intrări pe loc.

## Surse
- Idei (fără cod) din paginile de confidențialitate ale telefoanelor și sistemelor desktop: permisiuni pe aplicație, istoric de acces.
- Codul e scris de la zero, pe permisiunile P6-23.
