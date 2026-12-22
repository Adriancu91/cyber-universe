# Actualizarea de sine și revenirea automată (F3, P6-50, comanda C-68)

## Ce face
1. **`actualizeaza`** (comanda din P6-08) ia ultimul Release de pe GitHub prin HTTPS, verifică fiecare fișier cu SHA-256
   (`SHA256SUMS`) și abia apoi le pune pe stick. **Nou (P6-50):** înainte, păstrează versiunea de acum în `boot/vechi/`
   (`kernel`, `initrd.tar`, `VERSIUNE`) și, după, scrie `boot/incercare.txt` = „de-incercat” + numele versiunii.
2. **Prima pornire a versiunii noi e o încercare.** Sistemul schimbă marcajul în „in-incercare” și, după ce ajunge la
   desktop / shell și merge 60 de secunde, **confirmă** versiunea (șterge marcajul). Dacă nu ajunge acolo în 5 minute,
   repornește singur.
3. **Revenirea:** dacă la o pornire marcajul e tot „in-incercare” (versiunea nouă s-a blocat, a dat eroare sau a fost
   oprită înainte de confirmare), sistemul pune la loc fișierele din `boot/vechi/`, scrie povestea în `boot/revenit.txt`
   și repornește în versiunea veche.
4. **Actualizare automată (opțional):** dacă pe stick există fișierul `actualizare-automata` (gol), la fiecare pornire
   sistemul rulează singur `actualizeaza` și, când e o versiune nouă, repornește în ea (ca încercare, cu revenire).
   O versiune aflată în încercare nu e înlocuită până nu e confirmată.

## Din coada hub-ului, semnată, între rulări (P6-550, C-203)
`- Q-<nr> · os-<N> · actualizare` în `placa/coada-os.md`: OS-ul ia exact acea versiune oficială, verifică semnătura proiectului, păstrează versiunea
de acum, repornește în cea nouă și, după ce se confirmă, scrie `GATA` cu ce s-a schimbat. Dacă versiunea nouă nu pornește, se întoarce la cea veche
și scrie `ESUAT`. Coada ia rândurile pe rând, deci actualizarea vine mereu după rularea dinainte, niciodată în timpul ei.
- **Îi trebuie:** cheia de semnare în OS (`/etc/cheie-actualizari.pub`, făcută doar de Adrian: `tools/cheie-actualizari.py nou` pe TUF) și fișierul
  `/usb/hub/coada-reporneste` (se pune după ce BIOS-ul pornește întâi OS-ul). Lipsește ceva = `ASTEAPTA`, nu eșec.
- Prima versiune care are cheia în ea ajunge pe stick pusă de centru, ca până acum; de la ea încolo merge singur.
- **Cheia lui Adrian e în OS din 22 dec 2026** (P6-573, făcută pe TUF): `boot/initrd/etc/cheie-actualizari.pub`. CI-ul semnează cu secretul
  `CHEIE_SEMNARE_ACTUALIZARI` și oprește Release-ul dacă semnătura nu se potrivește cu cheia din OS.
- **Odată cheia în OS, din rețea intră doar versiuni semnate** (`os-<N>`). Candidații bancului (`cand-…`) nu sunt semnați: îi pune centrul pe stick;
  rândurile cozii care cer candidatul aflat deja pe stick merg mai departe.
- Nucleul e mereu de același fel cu cel de pe stick: cel care lucrează cu placa video (`kernel-gpu-scrie`) rămâne de acest fel.
- O versiune care n-a pornit e ținută minte în `boot/picata.txt` și nu mai e luată singură; o ia doar o cerere pe nume.
- O versiune pusă peste una care n-a apucat să pornească nu strică `boot/vechi/`: acolo rămâne ultima versiune bună.

## Pornit de pe SSD, nu de pe stick (P6-551, C-203)
- OS-ul află de la Limine partiția de pe care a pornit. Dacă e pe discul propriu, ea e `/usb`: versiunea, marcajul, setările, cheile și listele se citesc
  și se scriu acolo. Un stick lăsat în calculator e la `/usb2`, doar citire. Pornit de pe stick: totul ca înainte.
- Partiția de date (`/disk`) e cea cu `cyber.rw` și fără OS pe ea; dacă e una singură, e și `/usb`, și `/disk`.
- Când nu e loc pentru o a treia copie (~45 MB), revenirea **mută** fișierele vechi la loc în loc să le copieze; `boot/vechi/` rămâne goală până la
  actualizarea următoare. O actualizare nouă cere loc pentru trei copii: partiția de pornire să aibă cel puțin 256 MiB.

## Două copii pe disc: cealaltă pornește singură (P6-553, C-203)
- Pe discul propriu, primul program e al nostru (`pornitor/`). Versiunea nouă are o încercare; dacă nu ajunge să citească discul, la pornirea următoare
  pornește versiunea din `boot/vechi/`, care își pune fișierele la loc și repornește. Dacă Limine se oprește cu o eroare (nucleu stricat, fișier lipsă),
  calculatorul repornește singur după 2 minute.
- O actualizare tăiată la jumătate (pană de curent) are marcajul `se-pune`: la pornirea următoare se revine la versiunea veche, și pe stick.
- Rămâne cu mâna: un nucleu care îngheață după ce a pornit, înainte să citească discul, cere o apăsare pe butonul calculatorului. Apoi pornește cel vechi.

## Limita pe stick (spusă cinstit)
Pe stick pornește Limine direct. Un nucleu nou care pică **înainte să citească stick-ul** (de ex. la pornirea USB) nu poate reveni singur, pentru că nu
ajunge la marcaj. Fișierele vechi rămân însă în `boot/vechi/`: se pun la loc de mână (din Windows, copiind
`boot/vechi/kernel` peste `boot/kernel` și `boot/vechi/initrd.tar` peste `boot/initrd.tar`).

## Rapoartele
Fiecare confirmare și fiecare revenire lasă un raport pe stick: `raport/actualizare-<data>.txt`. Dacă pe stick există și
`github.token` (token „fine-grained” cu drepturi doar la „Contents” pentru `Adriancu91/Cyber-hub`, făcut de Adrian),
raportul se trimite și în hub, în `rezultate/os-actualizari/`, cu `gh-trimite`. Fără token, rămâne doar pe stick.

## Cum e testat (QEMU)
- Scenariul `update`: după actualizare, `boot/vechi/kernel` e nucleul vechi și marcajul e „de-incercat os-42”.
- Scenariul `revenire` (stick de test cu scriere): fără marcaj = pornire normală; „de-incercat” → „in-incercare” →
  confirmat după întârziere; „in-incercare” → fișierele vechi la loc, `revenit.txt` scris; fără copie veche → marcajul
  șters, nimic atins.
- Bancul laboratorului (P6-TUF-117): `tools/banc-actualizare.sh` = lanțul peste patru porniri adevărate pe același disc
  (A; B în încercare, confirmată; C neconfirmată → înapoi la B; B), de pe stick și de pe SSD (SATA).
