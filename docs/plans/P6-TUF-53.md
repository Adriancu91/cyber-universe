# P6-TUF-53 — Editor de documente simplu: titluri, liste, aldine, salvare / export text (coada #51; bază office)

## Scop
Adrian scrie o scrisoare sau un raport cu titluri, liste și cuvinte îngroșate, îl păstrează și îl poate trimite ca
text simplu, fără să știe Markdown.

## Pași
1. `user/src/doc.rs`: documentul = paragrafe (text, titlu, subtitlu, listă cu puncte, listă numerotată) cu litere
   aldine; citit și scris ca Markdown restrâns (`# `, `## `, `- `, `1. `, `**…**`, `\` înaintea semnelor speciale);
   exportul text: titlurile subliniate cu `=` / `-`, listele cu `- ` / `N. `.
2. `/bin/documente [fisier.md]`: fereastră 900×620 cu butoanele Titlu, Subtitlu, Text, Listă, 1. Listă, Aldin,
   Salvează, Export text; titlul mare și albastru, aldinele desenate îngroșat, punctele și numerele listelor;
   rânduri rupte la cuvinte, cursor cu săgeți / Home / End / clic, derulare după cursor.
3. Enter: paragraf nou (în listă: punctul următor; pe un punct gol: lista se încheie); Backspace la început transformă
   întâi titlul / punctul în text, apoi unește cu paragraful de dinainte.
4. Salvarea prin `<fisier>.nou` (fișierul vechi rămâne întreg dacă discul e plin); documentele noi în
   `/usb/documente/` (sau `/disk/documente/`); Esc pe un document nesalvat întreabă o dată.
5. Lansator, ajutor (`documente.txt`).

## Fișiere
`user/src/doc.rs`, `user/src/bin/documente.rs`, `user/src/bin/lansator.rs`, `boot/initrd/ajutor/documente.txt`,
`kernel/src/main.rs` (`test_documents`), `kernel/Cargo.toml` (`test-documente`), `tests/scenarios.txt`,
`tests/screens/documente.png`.

## Test
Scenariul `documente`: un document nou scris din taste (titlu, text cu aldine, listă de 2 puncte încheiată cu Enter,
un paragraf cu diacritice); Ctrl+S dă exact Markdown-ul așteptat, Ctrl+E exact textul așteptat (captura); redeschis
are 5 paragrafe, butonul „Text” schimbă titlul, Esc întreabă o dată, iar fișierul rămâne nesalvat.

## Riscuri
Fără selecție de text, copiere / lipire și anulare (pași următori pentru suita office). Fișierele `.md` deschise din
Fișiere merg în Editor (pentru cine scrie cod); Documente le deschide din lansator sau cu `documente <fisier>`.

## Surse
Ideile stilurilor de paragraf din procesoarele de text; specificația CommonMark (doar ideile subsetului folosit).
