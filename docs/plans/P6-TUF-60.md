# P6-TUF-60 — Agenda și contactele, criptate prin seif (coada #58 a laboratorului TUF)

## Scop
Evenimente (data, ora opțională, text) și contacte (nume, telefon, e-mail, notă), ținute local pe stick și doar
criptate. Cheia stă numai în seif (#26): cu seiful închis agenda nu se poate citi.

## Pași
1. Nucleul: `agenda.cheie` intră în `SECRET_NAMES` (în /usb, /disk, /etc): un fișier secret, văzut doar de programul
   care îl cere și servit din seif cât e deschis. Copiile de rezervă exclud oricum `*.cheie`.
2. `user/src/bin/agenda.rs`:
   - cheia: `rights::ask_secret("/usb/agenda.cheie")` și citirea ei; dacă lipsește și seiful e deschis, 32 de octeți
     aleatori puși direct în seif (`seif::put`), niciodată într-un fișier; fără seif / seif închis = „blocată”, cu ce
     trebuie făcut; agenda existentă fără cheie = refuz (nu face o cheie nouă peste date vechi);
   - fișierul `/usb/agenda/agenda.cus` (sau /disk): „CYBAGND1” | nonce 12 | ChaCha20-Poly1305 (antetul = date
     asociate) | etichetă 16; nonce nou la fiecare salvare; scris întâi ca `.nou`, apoi pus în locul celui vechi;
   - fereastra 720x520: file Agenda / Contacte, căutare prin scriere, Ctrl+N (data de azi pusă deja), Enter = schimbă,
     Del de două ori = șterge, formular cu verificarea datei (AAAA-LL-ZZ, zile reale) și a orei; azi = albastru,
     trecute = gri; data de azi după fusul orar din setări;
   - terminalul: `azi`, `lista`, `adauga`, `contacte [cuvânt]`, `contact-nou <nume>, <telefon>, <e-mail>, <notă>`;
   - în jurnalul sistemului fereastra scrie doar numere (câte evenimente / contacte), nimic personal.
3. Lansator: „Agenda și contacte”. Ajutor: `agenda.txt`.

## Fișiere
`kernel/src/proc/rights.rs`, `kernel/src/main.rs`, `kernel/Cargo.toml`, `user/src/bin/{agenda.rs,lansator.rs}`,
`boot/initrd/ajutor/agenda.txt`, `tests/scenarios.txt`.

## Test
Scenariul `agenda` (seif de TEST, parolă de test, Argon2 mic): fără seif rămâne blocată; cu seif cheia apare doar în
seif (nu ca fișier) și fișierul de pe disc nu conține textul; contact nou și căutare; dată greșită refuzată;
în fereastră un eveniment azi (09:30) și ștergerea unui contact cu Del de două ori (captura `agenda.png`);
`agenda azi` îl arată; seif închis = blocată; seif redeschis = totul înapoi; un octet schimbat în fișier = refuz.
Trec și `seif`, `confidentialitate`, `copii`, `lansator`, `ajutor`, `f1`, `blocare`.

## Riscuri
- Parola de seif uitată = agenda pierdută (ca orice din seif). De spus în ajutor — este.
- Agenda intră în copiile de rezervă (răspunsul centrului, 5 dec 18:34): doar fișierul criptat; cheia rămâne în seif.
- Captura `agenda.png` arată data zilei, deci se schimbă de la o zi la alta (ca ceasul din alte capturi).

## Surse
Idei: calendarul și agenda de contacte ale sistemelor obișnuite. Criptarea: aceeași schemă ca la seif
(ChaCha20-Poly1305 din `crypto/`, codul nostru). Calculul zilelor: aritmetica obișnuită a calendarului civil.
Cod scris de la zero.
