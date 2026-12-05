# P6-TUF-62 — Client Git în OS (coada #60 a laboratorului TUF) — PLAN, de citit de centru înainte de cod

## Scop
Lucrul cu un depozit Git direct din Cyber Universe OS, fără Windows: `status`, `log`, `diff`, `commit`, `pull` /
`push` prin HTTPS-ul nostru (TLS verificat, P6-04…). Depozitele sunt cele obișnuite (dosarul `.git`), deci același
depozit de pe stick merge și cu Git-ul de pe Windows / TUF, fără conversii.

## Ce există deja
- HTTPS verificat (`user/src/https.rs`, `http_client.rs`) și clientul REST GitHub (`github.rs`, `gh-trimite`): pune un
  fișier prin API, nu e Git.
- DEFLATE: dezarhivare (`png.rs::zlib`), arhivare (`arhiva.rs::deflate`), CRC-32; SHA-256 în `crypto/`.
- Comparare de text: vine din coada #61 (modulul comun de diff), folosit și de `git diff`.
- Tokenul GitHub e în seif (#26), servit doar programului care îl cere.

## Ce lipsește și se scrie de la zero
SHA-1 (doar pentru numele obiectelor Git; nu ca securitate), obiectele Git (blob / tree / commit / tag, „loose” și
în pachete), fișierul `index` (v2), pachetele (`.pack` + `.idx` v2, delte OFS / REF), protocolul „smart HTTP” v2
(`git-upload-pack` pentru fetch, `git-receive-pack` pentru push), configul (`.git/config`: remote, ramură).
Sursa: documentația publică a formatelor Git (gitformat-pack, gitformat-index, gitprotocol-v2, gitprotocol-http).
**Nu citesc codul sursă al lui Git** (GPL); doar descrierile formatelor și comportamentul observat al `git` de pe TUF.

## Pași (fiecare cu testul lui în QEMU; depozitele de test se fac pe TUF cu `git`, ca date de test)
1. **Doar citire, local:** `git` (programul nostru, nume în OS: `git`) deschide un depozit: HEAD, ramuri, `packed-refs`,
   obiecte loose și din pachete (cu delte); `git log [-n N]`, `git show <commit>`, `git ramuri`.
   Test: un depozit făcut pe TUF cu 3 commit-uri, unul împachetat (`git gc`), aceleași id-uri și mesaje ca `git log`.
2. **Starea și diferențele:** `git status` (fișierele de lucru față de index și de HEAD: nou / schimbat / șters, cu
   scurtătura „mărime + timp” din index și hash doar la nevoie), `git diff [fișier]` cu modulul de la #61.
   Test: aceleași rezultate ca `git status --porcelain` / `git diff` pe același depozit.
3. **Commit local:** `git adauga <fișiere>` (index v2 scris corect, ca Git-ul de pe TUF să vadă starea curată),
   `git commit -m "…"` (obiecte loose, autorul din setări: nume + e-mail, fără date personale în plus), ramura mutată.
   Test: `git fsck` și `git log` pe TUF acceptă depozitul scris de OS.
4. **Rețea, citire:** `git clone <url>`, `git pull` = fetch + **doar fast-forward** (dacă ramurile s-au despărțit,
   refuz cu mesaj clar: „unește pe TUF / Windows”); pachetul primit verificat (SHA-1 la sfârșit, fiecare obiect).
   Test: un server Git HTTP local în testul QEMU (pe TUF, `git http-backend` doar ca unealtă de test, nu cod copiat).
5. **Rețea, scriere (🟡):** `git push` = pachet fără delte cu obiectele noi + actualizarea ramurii; **fără force**
   (nu există opțiunea); doar ramurile permise (lista de mai jos); „Sigur?” în fereastră. Tokenul din seif.
6. **Fereastra:** lista fișierelor schimbate, diff-ul ales, câmp pentru mesaj, butoane Commit / Pull / Push (🟡).
   Ajutor: `git.txt`. Lansator: „Git”.

## Limite v1 (cu intenție)
- Fără merge cu 3 părți, rebase, stash, submodule, LFS, semnături; doar SHA-1 (depozitele SHA-256 sunt refuzate).
- Fără SSH: doar HTTPS (GitHub) cu tokenul din seif.
- Depozite mici și medii (pachete până la ~64 MiB în v1).

## Întrebări pentru centru
1. **Push — unde are voie?** Propun: doar ramuri `os/*` (sau `wip/os-*`), într-o listă albă din config
   (`/usb/config/git.conf`), niciodată `main`, niciodată force. Și ce depozite: doar cele ale lui Adrian din listă?
2. **Tokenul:** același `github.token` din seif (fine-grained, Contents read/write) sau unul separat doar pentru Git?
3. **Unde stau depozitele în OS:** propun `/usb/proiecte/<nume>/` (iar copiile de rezervă le-ar putea include).
4. **Autorul commit-urilor:** „Adrian <adriancu91@users.noreply.github.com>” scris în setări de Adrian, sau alt nume?
5. **Ordinea:** pașii 1–3 (local, fără rețea) acum, pașii 4–5 după răspunsul la 1–2. De acord?

## Răspunsurile centrului (5 dec, 18:57)
1. Push doar pe ramuri `os/*` (și `wip/*` dacă le adaugă Adrian), din depozitele lui Adrian, listă albă în
   `/usb/config/git.conf`; niciodată `main`, niciodată force.
2. Token separat, fin, doar pentru Git (drepturi minime), în seif — nu `github.token`.
3. Depozitele în `/usb/proiecte/<nume>/`.
4. Autorul: „Adrian <adriancu91@users.noreply.github.com>” în setări (cheia `git_autor`, scrisă de Adrian).
5. Ordinea: pașii 1–3 acum, 4–5 după.

## Stare
- **Pașii 1–3 făcuți** (ramura `wip/tuf-git-local`): `user/src/{git.rs,sha1.rs}`, `user/src/bin/git.rs`,
  `png::{inflate_counted,zlib_counted,adler32}`, pagina `ajutor/git.txt`. Fără `-C`, `git` ia singurul depozit din
  `/usb/proiecte/`. Testat: scenariul `git` (30 de verificări + `tools/after-git.sh`), `tools/git-nativ.sh` (nativ față de
  `git` 2.x de pe TUF: 1 depozit cu delte OFS și REF + 40 aleatoare).
- `git diff` dă aceleași bucăți ca `git diff` când alinierea e unică; altfel o aliniere la fel de scurtă (Myers),
  verificată cu `git apply -R` (27 din 40 identice octet cu octet în testul aleator).
- Fără detectarea redenumirilor în `status` (apar ca D + ??), fără biți de execuție (FAT nu îi are; modul din index se
  păstrează).
- Pașii 4–6 (rețea, push 🟡, fereastra) urmează, cu tokenul separat din seif.

## Riscuri
- SHA-1 e slab ca securitate; aici e doar numele obiectelor (ca la Git). Integritatea vine din HTTPS verificat.
- Un index scris greșit ar încurca Git-ul de pe Windows: de aceea testul 3 trece prin `git fsck` și `git status` pe TUF.
- Push greșit = schimbare pe GitHub: de aceea lista albă, fără force, „Sigur?” și jurnalul fiecărui push.

## Surse
Documentația publică a formatelor și protocoalelor Git (git-scm.com/docs: gitformat-pack, gitformat-index,
gitprotocol-v2, gitprotocol-http, gitprotocol-pack); FIPS 180-4 pentru SHA-1; RFC 1950/1951 pentru zlib / DEFLATE.
Comportamentul observat al `git` de pe TUF pentru comparații. Fără cod copiat.
