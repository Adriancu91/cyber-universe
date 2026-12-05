# P6-TUF-44 — Kronos în OS: fereastra de conversație (coada #42 a Laboratorului TUF)

## Scop
Conversația cu Kronos într-o fereastră pe desktopul OS-ului, ca în panoul de pe TUF: modelul rulează pe procesor,
se încarcă o singură dată, istoricul e același fișier ca la `kronos --conversatie` (`/usb/kronos/conversatie.txt`).

## Pași
1. `kronos --fereastra`: fereastra (720×480) se deschide înainte de citirea modelului („Se încarcă modelul...”).
2. Bule: întrebarea în dreapta, răspunsul în stânga, cele mai noi jos; textul se rupe la spații.
3. Enter întreabă (aceeași generare ca `--conversatie`, scoasă în `answer_one`), Backspace, Esc închide.
4. „Șterge conversația”: prima apăsare întreabă „Sigur?”, a doua mută istoricul în `conversatie-vechi-N.txt` (nu se pierde).
5. `kronos-chat`: pornește `kronos --fereastra` (lansatorul și pagina de ajutor pornesc programe fără argumente).
6. Lansatorul: „Kronos (conversație)” și „Copii de rezervă”; pagina de ajutor `kronos.txt` cu „Deschide” → kronos-chat.

## Fișiere
`user/src/bin/kronos.rs` (modulul `chat_win`, `answer_one`, `read_text`), `user/src/bin/kronos-chat.rs`,
`user/src/bin/lansator.rs`, `boot/initrd/ajutor/kronos.txt`, `kernel/src/main.rs` (`test_kronos_window`),
`kernel/Cargo.toml` (`test-kronos-fereastra`), `tests/scenarios.txt`, `tests/screens/kronos-fereastra.png`.

## Test
Scenariul `kronos-fereastra` (modelul mic, discul de test): două întrebări tastate în fereastră, două schimburi în
istoric, captura cu bulele; „Șterge” o dată = nimic mutat, a doua oară = istoricul mutat identic în `-vechi-1.txt`;
Esc iese cu 0; `kronos-chat` pornește. `kronos-kgr` (care folosește `--conversatie`) trece neschimbat.

## Riscuri
Generarea blochează fereastra cât lucrează (scrie „Kronos se gândește...”); cu modelul mare pe procesor un răspuns de
32 de simboluri durează câteva secunde. Dacă modelul nu se găsește, fereastra se închide (mesajul e în jurnal).

## Surse
Idei doar: ferestrele de chat obișnuite (bule stânga/dreapta, rând de scris jos). Cod scris de la zero.
