# P6-TUF-98 — Fereastra e-mailului (rândul 10 al laboratorului TUF, pasul 5.6 din `PLAN-OS.md`)

Starea: plan 17 dec 00:55; pașii 1–4 făcuți 17 dec 01:40; `email-fereastra` (25 de verificări + verificarea din Linux), `email` și `boot` trec în QEMU. Neprobat: un cont adevărat.
Pornește din `wip/tuf-email` (P6-TUF-97, unealta din terminal), încă neunită în `main`: ramura `wip/tuf-email-fereastra`
o conține și se unește după ea (sau în locul ei).

## Scop
Partea a doua a unealtei proprii de e-mail (D5 = „ambele”): o fereastră peste `user/src/mail.rs`, ca Adrian să citească și
să scrie scrisori cu tastele și mouse-ul, fără terminal. Webmailul prin navigator rămâne pentru după N3b.

## Pași
1. `user/src/email_win.rs` (inclus în `/bin/email`): trei vederi, una o dată, pe toată fereastra:
   - **lista** — cele mai noi 50 de scrisori (de la, subiect, data, mărimea); Enter / clic deschide; Ctrl+N scrie; Ctrl+L reîncarcă;
   - **scrisoarea** — antetele, textul rupt la lățimea ferestrei (citatele `>` în verde), atașamentele; Ctrl+R răspunde,
     Ctrl+S salvează atașamentele în `<stick sau disc>/primite`, Ctrl+E salvează scrisoarea ca `email/scrisoare-N.eml`;
   - **scrierea** — Către, Subiect, Atașamente (căi separate prin virgulă), textul; Tab între câmpuri; Ctrl+T trimite;
     Esc de două ori renunță, iar ciorna rămâne în `email/ciorne/ciorna-NNN.txt` (nimic nu se pierde).
   Butoanele din bara de sus fac aceleași lucruri ca tastele.
2. Răspunsul: `Re:` o singură dată, destinatarul din `Reply-To` (altfel `From`), textul vechi citat cu `> `,
   `In-Reply-To` și `References` (câmpul nou `in_reply_to` din `mail::Outgoing`, RFC 5322 3.6.4).
3. `email <fișier.eml>` deschide fereastra direct pe scrisoarea salvată, fără cont; `opener.rs`: `.eml` → `/bin/email`
   (Fișiere și căutarea le deschid așa).
4. Proba `email-fereastra` (de mai jos), pagina de ajutor.

## Fișiere
`user/src/email_win.rs` (nou), `user/src/bin/email.rs` (trimiterea scoasă într-o funcție folosită de ambele),
`user/src/mail.rs` (`in_reply_to`), `user/src/opener.rs`, `boot/initrd/ajutor/email.txt`, `kernel/src/main.rs` +
`kernel/Cargo.toml` (`test-email-fereastra`), `tests/scenarios.txt`, `tools/before-email-fereastra.sh`,
`tools/after-email-fereastra.sh`, `tests/screens/email-fereastra.png`.

## Test
`tools/test.sh email-fereastra`, cu serverul de probă `tools/email-test-server.py` (cont inventat). Tastele trimise de nucleu:
- deschide cea mai nouă scrisoare (3, cu poza) și îi salvează atașamentul: aceiași octeți;
- captura ecranului cu scrisoarea;
- răspunde, apoi trimite;
- lista reîncărcată are 4 scrisori; răspunsul e salvat ca `.eml`;
- scrie o scrisoare nouă cu atașament, o trimite, o salvează;
- renunță la o ciornă, care rămâne pe disc;
- deschide `.eml`-ul fără cont (răspunsul e refuzat curat), apoi fereastra fără cont.

`tools/after-email-fereastra.sh` citește din Linux, cu parserul de e-mail al lui Python:
- răspunsul: `Re: Factură`, `In-Reply-To: <3@exemplu.ro>`, citatul;
- scrisoarea nouă: destinatar, subiect cu diacritice, rândul care începe cu „.”, atașamentul la octet;
- ciorna.

## Riscuri
- Rețeaua oprește fereastra cât vorbește cu serverul (bara de jos spune „Se încarcă…”); tastele apăsate atunci așteaptă la rând.
- Literele sunt cele ale fontului mic al OS-ului (scara 2); un rând de 78 de caractere.
- Cont adevărat: încă neprobat, ca la P6-TUF-97 (parola de aplicație o pune doar Adrian pe stick).

## Surse de inspirație
Cele trei ecrane ale aplicațiilor de poștă de pe telefon (listă, scrisoare, scriere); RFC 5322 3.6.4 pentru răspuns.
Nimic copiat.
