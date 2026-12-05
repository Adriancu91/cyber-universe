# P6-TUF-63 — Compararea fișierelor și dosarelor (coada #61 a laboratorului TUF)

## Scop
Două fișiere text una lângă alta, cu rândurile schimbate colorate, și două dosare comparate întreg (și subdosarele).
Modulul de diferențe e comun: îl va folosi și `git diff` (P6-TUF-62).

## Pași
1. `user/src/diff.rs`: scriptul minim de editare al lui Myers (algoritmul O(ND), 1986), după ce se pun deoparte
   rândurile comune de la început și de la sfârșit; cel mult 2000 de diferențe căutate (peste: mijlocul arătat ca
   șters + adăugat); bucățile „unified” cu 3 rânduri de context, scrise ca `diff -u` (`-a,b +c,d`, un singur rând fără
   `,1`, partea goală începe la rândul de dinainte).
2. `user/src/bin/diferente.rs` (numele `compara` e deja comanda mică a nucleului pentru rapoarte):
   - fișiere: două coloane cu numere de rând; roșu = doar în A, verde = doar în B, galben = schimbat; n / p, derulare,
     lateral; fișierele binare (un octet 0 în primii 8 KiB) doar „la fel / diferite”;
   - dosare: lista „doar în A / doar în B / diferit / la fel” (până la 8 niveluri, 5000 de intrări), Enter deschide un
     fișier, Esc te întoarce;
   - `diferente --text <a> <b>` pentru terminal și agent; codul de ieșire 0 / 1 / 2 ca la `diff`;
   - fără argumente: cere cele două căi.
3. Lansator: „Compară fișiere și dosare”. Ajutor: `diferente.txt`.

## Fișiere
`user/src/diff.rs`, `user/src/bin/{diferente.rs,lansator.rs}`, `boot/initrd/ajutor/diferente.txt`, `kernel/src/main.rs`,
`kernel/Cargo.toml`, `tests/disk/diferente/{a,b}/`, `tests/scenarios.txt`.

## Test
- Pe TUF, nativ, modulul `diff.rs` față de `diff --minimal -u`: 400 de perechi aleatoare cu același număr minim de
  rânduri schimbate, rezultatul refăcut din script e chiar fișierul B; alte 300 de perechi: ieșirea noastră aplicată cu
  `patch` dă exact B (antetele bucăților sunt bune). Pentru fișierul de test ieșirea e identică cu `diff -u`.
- Scenariul QEMU `diferente`: fișiere diferite (bucata ca la `diff -u`), la fel, binare, dosare (doar într-o parte,
  diferite, în subdosar, un dosar doar în A), dosar cu fișier refuzat; fereastra: lista dosarelor, Enter pe
  `schimbat.txt`, vederea în două coloane (captura `diferente.png`), n, Esc, Esc. Trec `lansator`, `ajutor`, `f1`.

## Riscuri
- Peste 2000 de diferențe vederea devine „totul șters, totul adăugat” (corect, dar mai puțin util).
- Fișierele peste 8 MiB nu se compară (mesaj clar).

## Surse
E. W. Myers, „An O(ND) Difference Algorithm and Its Variations” (Algorithmica, 1986); formatul unified diff
(comportamentul observat al `diff -u`). Cod scris de la zero.
