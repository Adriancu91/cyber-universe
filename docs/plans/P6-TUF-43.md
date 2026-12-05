# P6-TUF-43 — fila „Aplicații” din panou: pornește o aplicație și arată captura (coada #41)

## Scop
Din panoul de pe TUF, Adrian alege o aplicație. OS-ul din QEMU o pornește, îi face o captură a ecranului, o închide
și trimite captura înapoi. Fila „Aplicații și unelte” arată poza. Folosește captura de ecran de la #16 (P6-TUF-18).

## Pași (ramura `wip/tuf-aplicatii` = `wip/tuf-panou-v3` + `wip/tuf-stres`, care are `captura`)
1. **Comanda `arata <aplicatie>` din nucleu** (`kernel/src/shell/arata.rs`):
   - acceptă doar o listă fixă de aplicații care doar arată lucruri: files, monitor, settings, terminal, memorie, fire, modules, network, editor, web, ajutor, despre, jurnale, ceas, calculator, notite, imagini, harta, discuri, arhive, lansator, demo;
   - nu acceptă: putere, seif, actualizeaza, agent, kronos, magazin, desktop, fetch;
   - pornește `/bin/<aplicatie>`, așteaptă fereastra (cel mult 10 s) și încă 1,5 s cât se desenează;
   - rulează `/bin/captura ecran <root>/capturi/panou-<aplicatie>.png` (cel mult 30 s), apoi închide aplicația.
2. **Nivelul:** `arata <aplicatie de pe listă>` e verde (lista albă din `auto.rs` și catalogul panoului). Orice alt nume e refuzat de nucleu.
3. **Trimiterea:**
   - după un `arata` reușit primit pe canalul de comenzi al panoului, OS-ul trimite PNG-ul cu `POST /os/captura`, înainte de răspuns;
   - antetul `X-Cyber-Aplicatie: <nume>` spune a cui e captura;
   - semnătura e HMAC-SHA-256 cu `panou.cheie`, peste `cyber-panou-1 captura <nume>\n<png>`, deci numele e semnat și el;
   - captura are cel mult 4 MiB.
4. **Panoul (`panou.py`, clasa `Pictures`):**
   - verifică semnătura, numele (lista `arata` din `catalog.json`) și antetul PNG;
   - păstrează ultima captură a fiecărei aplicații în `~/.local/share/cyber-panou/capturi/` (`<nume>.png` + `capturi.json`), scrisă întâi în `.nou`;
   - pagina o ia de la `GET /captura/<nume>.png`, doar pe ascultătorul paginii; ascultătorul OS-ului primește capturi, dar nu le dă înapoi.
5. **Pagina:** cardul „Pornește și arată” are un buton pentru fiecare aplicație. Clicul trimite `arata <nume>` și scrie „aștept captura nouă…” până sosește poza, apoi o arată cu mărimea și vârsta ei.

## Fișiere
- `kernel/src/shell/arata.rs` (nou)
- `kernel/src/shell/panou.rs`: `exchange_raw`, `sign_picture`, `send_picture`, `self_test_apps`
- `kernel/src/shell/auto.rs`, `kernel/src/shell/mod.rs`, `kernel/src/ui/mod.rs` (`has_window`)
- `tools/panou/panou.py`, `catalog.json`, `pagina/index.html`, `test_panou.py`
- `tools/before-aplicatii.sh`, `tools/after-aplicatii.sh`, scenariul `aplicatii` din `tests/scenarios.txt`

## Test
- **QEMU `aplicatii`** (`CYBER_NET=1`), cu `panou.py --test-aplicatii`:
  - serverul trimite `arata settings`; captura de 1280×800 ajunge la panou cu 200, iar Setări se închide;
  - `arata putere` e refuzat de nucleu, iar după listă nu mai vine nicio comandă;
  - `after-aplicatii.sh` decodează PNG-ul și verifică că nu e gol.
- **`test_panou.py`, clasa `AppPictures`:**
  - lista din catalog e identică cu cea din nucleu, iar programele există;
  - semnătura e aceeași ca în nucleu (un vector fix);
  - refuză semnătura greșită, semnătura făcută pentru altă aplicație, un nume necunoscut sau cu `../` și un fișier care nu e PNG;
  - capturile se servesc doar pe pagină și rămân după repornirea panoului.
- **Regresie:** scenariile `panou`, `servicii` și `desktop`.

## Riscuri
- Captura arată tot ecranul, deci și ce altceva e deschis pe desktopul OS-ului din QEMU. Pe acel OS nu există date personale.
- O aplicație care nu deschide fereastră e oprită după 10 s, cu eroare.
- Cât rulează `arata`, firul panoului nu trimite stări (câteva secunde).

## Surse (clean-room)
Ideea „captura unei aplicații pornite de la distanță” vine din panourile de administrare ale dispozitivelor. Codul e al nostru.
