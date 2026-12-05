# P6-TUF-19 — Notițe rapide (coada #17 a Laboratorului TUF)

## Scop
Notițe scurte cu text și liste de bifat, salvate pe disc fără să apeși nimic. Se pot citi și pe alt calculator:
fiecare notiță e un fișier Markdown mic (`notite/nota-NNN.md`), cu listele în forma `- [ ]` / `- [x]`, pe care GitHub
și editoarele obișnuite o arată tot ca bife.

## Pași
1. `user/src/bin/notite.rs`: fereastra cu lista notițelor în stânga (titlu și „bifate/total”) și notița deschisă în
   dreapta. Rândurile de listă se văd ca pătrățele; cele bifate sunt gri și tăiate.
2. Taste: Ctrl+N notiță nouă, Ctrl+T pune / bifează / debifează, Enter pe o sarcină începe alta (Enter pe una goală
   încheie lista), Ctrl+S salvează, Ctrl+D de două ori mută notița în `notite/sterse/` (nu se șterge nimic), Tab = lista,
   Esc = salvează și închide. Clic pe pătrățel bifează.
3. Salvarea singură: după Enter, după 2 secunde fără taste, la schimbarea notiței și la închidere. Scrierea merge întâi
   în `<nota>.nou`, apoi ia locul vechii notițe, ca o scriere eșuată să nu piardă textul.
4. Linia de comandă (și pentru agent): `notite lista | arata N | noua <titlu> | adauga N <text> | sarcina N <text> |
   bifeaza N <a câta>`.
5. Intrare în lansator („notite”, „liste”, „cumparaturi”).

## Fișiere
`user/src/bin/notite.rs`, `user/src/bin/lansator.rs`, `kernel/src/main.rs` (test), `kernel/Cargo.toml`,
`tests/scenarios.txt`, `tests/disk/notite/`, `tests/screens/notite.png`, `user/README.md`.

## Test
Scenariul `notite`: din terminal o notiță nouă, două sarcini, una bifată, o eroare pentru o sarcină care nu există,
lista și afișarea; conținutul fișierului e verificat exact. Apoi fereastra: Ctrl+N, titlu, un rând de text, o listă scrisă
cu Enter / Ctrl+T (inclusiv Enter pe sarcina goală și Backspace), Ctrl+S; fișierul e exact Markdown-ul așteptat;
Ctrl+D de două ori îl mută în `notite/sterse/`.

## Riscuri
- Două ferestre Notițe deschise pe aceeași notiță își pot suprascrie una alteia textul (ultima salvare câștigă).
- Fără rânduri împărțite automat: un rând mai lung decât fereastra se vede doar în jurul cursorului.

## Surse
Doar idei: aplicațiile de notițe și liste de pe telefoane și desktop, și listele de sarcini din Markdown (GitHub).
Codul e scris de la zero.
