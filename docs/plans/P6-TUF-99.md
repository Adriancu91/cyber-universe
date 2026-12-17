# P6-TUF-99 — E-mail: dosarele și căutarea (rândul 10 al laboratorului TUF, pasul 5.6)

Starea: plan, cod și probe 17 dec, 02:25–02:32; QEMU `email-dosare` (29), `email-fereastra` (25), `email` (34) trec. Neprobat: un cont adevărat. Ramura `wip/tuf-email-dosare`, din `main`
(unde P6-TUF-97 / 98 sunt deja unite).

## Scop
După fereastra e-mailului (P6-TUF-98), două lipsuri pe care le simte oricine are un cont adevărat:
- **dosarele** (Trimise, Arhivă, dosarele proprii; la Gmail `[Gmail]/...`) — până acum doar `INBOX` sau un `dosar = ...` fix în cont;
- **căutarea** unei scrisori vechi după un cuvânt, fără să derulezi lista.

## Pași
1. `mail.rs`:
   - numele dosarelor în UTF-7 modificat (RFC 3501 5.1.3), în ambele sensuri, ca „Arhivă” = `Arhiv&AQM-`;
   - `Imap::folders()` = `LIST "" "*"` (numele în ghilimele, simplu sau literal; dosarele `\Noselect` lăsate deoparte);
   - `Imap::search(text)` = `SEARCH TEXT` (cu `CHARSET UTF-8` și literal când textul are diacritice);
   - `Imap::summaries_of(numere)`.
   Căsuța rămâne doar citită (`EXAMINE`).
2. Terminalul: `email dosare` (cu felul fiecăruia după RFC 6154: trimise, ciorne, coș, nedorite, arhivă), `email cauta <text>`,
   `email dosar <nume> <comanda...>`.
3. Fereastra:
   - Ctrl+F = rândul de căutare deasupra listei (Enter caută; Esc renunță; încă un Esc = toată lista);
   - Ctrl+D = dosarele (Enter / clic deschide unul); titlul arată dosarul.
   - butoanele „Dosare” și „Caută” sus.
4. Serverul de probă: dosarele `Arhivă` (2 scrisori, `\Archive`), `Trimise` (`\Sent`), `[Cyber]` (`\Noselect`), `LIST`, `SEARCH`.

## Test
- Pe calculator, `mail.rs` față de Python:
  - UTF-7: 6 nume, la fel ca Python, dus-întors; exemplul din RFC 3501 se decodează corect;
  - `LIST` / `SEARCH` / `EXAMINE` pe serverul de probă fără TLS.
- QEMU `email-dosare`:
  - terminalul: `dosare`, `cauta ședință`, o căutare fără rezultat, `dosar Arhivă lista / cauta / citeste`, un dosar care nu există;
  - fereastra: Ctrl+F „ședință” găsește și deschide scrisoarea 2, Esc înapoi la toată lista;
  - Ctrl+D, cu captura ecranului; „Arhivă” deschisă, căutată, iar scrisoarea ei salvată ca `.eml` și verificată.

## Riscuri
- Serverele mari (Gmail) caută doar cuvinte întregi și pot ignora diacriticele; rezultatul e al serverului.
- Doar cele mai noi 50 de rezultate se arată (numărul total se spune).

## Surse de inspirație
RFC 3501 / 9051 (LIST, SEARCH, UTF-7 modificat), RFC 6154 (dosarele speciale). Nimic copiat.
