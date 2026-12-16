# P6-TUF-97 — E-mailul în OS: unealta proprie (rândul 10 al laboratorului TUF, pasul 5.6 din `PLAN-OS.md`)

## Scop
D5 = „ambele” (Adrian, 15 dec 18:24): o unealtă proprie, simplă, în OS, și webmail prin navigator (acela vine după N3b, nu aici).
Partea de acum este unealta proprie: `/bin/email`. Poate:
- citi scrisorile din căsuța poștală (IMAP);
- trimite scrisori (SMTP);
- trimite și salva atașamente.

Totul merge doar prin TLS 1.3, cu certificatul verificat (`https::open`, rădăcinile din `/etc/certs`). Fără legături necriptate.

## Cum
- **`user/src/mail.rs`** are trei părți.
  - **IMAP**, o parte mică din RFC 9051 / 3501, pe portul 993, cu TLS de la început:
    - comenzile `LOGIN`, `SELECT INBOX`, `FETCH` (antetele scurte și mărimea; scrisoarea întreagă cu `BODY.PEEK[]`, deci scrisoarea nu se marchează citită) și `LOGOUT`;
    - răspunsurile cu „literal” (`{n}`) se citesc exact pe octeți.
  - **SMTP**, după RFC 5321, pe portul 465, cu TLS de la început:
    - comenzile `EHLO`, `AUTH PLAIN`, `MAIL FROM`, `RCPT TO`, `DATA` și `QUIT`;
    - rândurile care încep cu „.” se dublează.
  - **Scrisoarea (MIME, RFC 5322 / 2045–2047 / 2231)**:
    - la citire:
      - antetele, inclusiv cele pe mai multe rânduri și cele codate `=?utf-8?B/Q?…?=`;
      - părțile `multipart` (și una în alta, fără recursie: o stivă);
      - codările `base64` și `quoted-printable`;
      - textul ales: `text/plain`, altfel `text/html` curățat de etichete;
      - atașamentele, cu numele lor (`filename`, `filename*`).
    - la scriere:
      - `multipart/mixed`, cu textul în UTF-8 (`quoted-printable`) și atașamentele în `base64`;
      - subiectul codat dacă are diacritice;
      - `Date`, `Message-ID` și `MIME-Version`.
- **`user/src/bin/email.rs`** se folosește din terminal (și de agent):
  - `email lista [n]` = ultimele n scrisori: numărul, data, expeditorul, subiectul și mărimea;
  - `email citeste <nr>` = antetele, textul și lista atașamentelor;
  - `email atasamente <nr> <dosar>` = salvează atașamentele; nu scrie niciodată peste un fișier existent;
  - `email trimite <catre> <subiect> <fisier-text> [atasament...]`;
  - `email cont` = arată contul folosit, fără parolă.
- **Contul**:
  - fișierul `/usb/email.conf`, cu rânduri `nume = valoare`: `imap`, `imap_port`, `smtp`, `smtp_port`, `utilizator`, `adresa_mea`, `adresa` (IP-ul la care se leagă, pentru teste) și `parola` (calea fișierului cu parola);
  - parola implicit în `/usb/email.parola` (un rând), pe stick, ca cheia Claude. Nu se afișează niciodată și nu se scrie în jurnal.
  - Fără parole sau adrese adevărate în repo: testul folosește un cont de probă inventat.

## Ce NU face acum
- **Fereastra** (o listă cu scrisori și un formular de scris) vine la pasul următor, peste aceeași bibliotecă.
- **Nu face:**
  - OAuth2 (Gmail / Outlook cer parolă de aplicație, iar asta se spune în ajutor);
  - STARTTLS pe porturile 143 / 587 (doar TLS de la început: 993 / 465);
  - mai multe dosare decât INBOX (alt dosar se dă cu `--dosar`);
  - ștergerea scrisorilor (regula: nimic nu se șterge).

## Pași
1. `mail.rs`: MIME, citit și scris, cu teste pe gazdă (scrisori codate, `multipart` în `multipart`, atașamente) și fuzz scurt.
2. IMAP și SMTP peste `https::open`.
3. `bin/email.rs` și ajutorul (`boot/initrd/ajutor/email.txt`). Un `.eml` de pe disc se citește cu `email citeste <fisier.eml>`; deschiderea lui din Fișiere (`opener.rs`) vine odată cu fereastra, pentru că un program de terminal deschis din Fișiere nu are unde scrie.
4. Un server de probă, `tools/email-test-server.py`:
   - IMAP pe 18453 și SMTP pe 18454, cu TLS 1.3 și certificatul pentru `test.cyber.local`;
   - o căsuță cu 3 scrisori: text simplu, scrisoare codată cu diacritice + HTML și una cu atașament PNG.
   - SMTP-ul verifică autentificarea, plicul și scrisoarea primită (MIME corect, atașamentul aceiași octeți) și o scrie înapoi în căsuță.
5. Scenariul `email`:
   - lista, citirea, salvarea atașamentului (refuzată a doua oară);
   - parola greșită refuzată;
   - trimiterea cu atașament, apoi citirea ei înapoi prin IMAP.
   - `tools/after-email.sh` verifică discul (fsck.fat) și atașamentul salvat de OS, octet cu octet.

## Fișiere
`user/src/mail.rs`, `user/src/bin/email.rs`, `boot/initrd/ajutor/email.txt`,
`tools/email-test-server.py`, `tools/before-email.sh`, `tools/after-email.sh`, `kernel/Cargo.toml`, `kernel/src/main.rs`, `tests/scenarios.txt`, `user/README.md`.

## Test
- QEMU: `email` (nou); regresia `https` și `claude-cli` (aceeași cale TLS).
- Pe gazdă: modulul MIME pe scrisorile de probă și 400 de variante stricate, fără panică.

## Riscuri
- **Serverele adevărate** (Gmail, Outlook, Yahoo) cer TLS 1.3 sau 1.2 cu cifruri pe care le avem? `cyber_tls` face doar TLS 1.3. Gmail și Outlook au TLS 1.3, dar unii furnizori mici nu. Acolo e un mesaj clar, nu o cădere.
- **Scrisorile mari:** limita e 8 MiB pe scrisoare, iar peste ea apare un mesaj.
- **Netestat cu un cont adevărat** până nu dă Adrian unul, cu parola de aplicație pusă de el pe stick.

## Surse
Doar specificațiile publice IETF: RFC 9051 / 3501 (IMAP), RFC 5321 (SMTP), RFC 4954 / 4616 (AUTH PLAIN), RFC 5322, RFC 2045–2047, RFC 2231 și RFC 4648 (base64). Nu e cod copiat.

## Stare
- 16 dec, 22:40: plan scris, ramura `wip/tuf-email`.
- 16 dec, 23:25: pașii 1–5 gata pe `wip/tuf-email`.
  - QEMU `email` trece: 34 de verificări, plus `after-email` (atașamentul salvat de OS are aceiași octeți, și după drumul SMTP → IMAP; `4.eml` e citit de Python fără defecte).
  - Pe gazdă: 5 scrisori de probă făcute cu biblioteca `email` din Python sunt citite corect (diacritice, `ISO-8859-2` / `-16`, `windows-1250` / `-1252`, `multipart` în `multipart`, RFC 2231). O scrisoare scrisă de `mail.rs` e citită de Python fără defecte. Tabelele de caractere sunt verificate cu toate cele 256 de valori. Am încercat 1 200 de variante stricate: nicio cădere.
  - Neprobat: un cont adevărat (Gmail / Outlook) și fereastra (pasul următor).
