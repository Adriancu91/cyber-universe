# Notițe tehnice: mediul și testele

Mutate neschimbate din `docs/STATE.md` la curățenia C-191 (8 dec 2026). Se citesc când lucrezi la teste sau la mediu, nu la fiecare pornire.

## Mediu (verificat la P0-01, sesiune cloud)
| Unealtă | Versiune |
|---|---|
| rustc (nightly) | 1.101.0-nightly (2026-10-19) |
| cargo (stable) | 1.97.0 |
| qemu-system-x86_64 | 8.2.2 |
| git | 2.43.0 |
| xorriso | 1.5.6 |
| OVMF | /usr/share/OVMF/OVMF_CODE_4M.fd |

## Cum funcționează testele (important pentru sesiunile următoare)
- Scenariile sunt în `tests/scenarios.txt`: nume | feature-uri cargo | `success`/`failed` | rânduri așteptate (`;;`) | captură | argumente QEMU sau `keys=...`.
- Un scenariu care trebuie să „pice” (excepție, panică) se termină cu codul QEMU 35 și are `failed`.
- În build-ul de test nucleul rulează `run_tests()` din `main.rs` și se termină cu `qemu::finish_test()`.
- Funcții noi folosite doar de teste: `#[cfg(feature = "qemu-test")]`; API pentru mai târziu: `#[allow(dead_code)]` cu motiv.

## Avertismente pentru sesiunea următoare
- **Programele cu HTTPS și heap** folosesc `user/src/http_client.rs` (inclus cu `#[path]`); imitațiile pentru teste:
  `tools/update-test-server.py` (porturile 18445 API + 18446 stocare) și `tools/ghpush-test-server.py` (18447).
- **Scrierea pe stick** cere `cyber.rw` în rădăcina lui; `rename` merge doar pe FAT32 și doar pentru fișiere.
- **Rădăcinile de încredere:** `boot/certs/` e generat de `tools/roots.py` din `certdata.txt` (NSS); pentru o listă nouă
  rulează scriptul (vezi `boot/certs/SURSA.md`). `fetch` și `claude` caută rădăcina după `subject_id` (fișierul `<id>.0`).
- **Internetul în sesiunile cloud ale lui Claude trece printr-un proxy care schimbă certificatele** → testele cu site-uri reale
  merg doar în CI (`CYBER_NET=1`); local, `https-real` e sărit (scenariile cu `internet` în coloana QEMU).
- **Programele cu heap:** `cyber_user::heap!(MĂRIME)`; clientul Claude e în `user/src/claude_api.rs` și uneltele în
  `user/src/claude_tools.rs` (incluse cu `#[path]`, ca biblioteca `cyber_user` să rămână fără heap).
- **Imitația API-ului Claude:** `tools/claude-test-server.py` (port 18444, cheia `sk-test-cyber`); scenariile `claude-cli`,
  `claude-app`, `claude-tools`. Nu rula două `tools/test.sh` deodată: serverele de test folosesc porturi fixe.
- Meniul Start are 16 programe; `test_desktop` caută `demo` după nume (nu mai depinde de poziție).
- Fiecare sesiune cloud nouă: rulează întâi `tools/env-check.sh --install` (acum instalează și dosfstools, mtools, fdisk).
- **Cyber Hub:** se clonează direct `https://github.com/Adriancu91/Cyber-hub` (fără add_repo); merge din sesiunile programate.
- Nu edita `tools/test.sh` cât rulează un test în fundal (bash citește scriptul pe bucăți).
- Discul de test (`build/disk.img`, 40 MiB) e atașat de QEMU ca SATA la orice rulare (`tools/qemu-common.sh`); în ISO intră
  doar cu feature-ul `test-disk` (Limine l-ar încărca ~13 s în emulare). `{BUILD}` în coloana QEMU din `scenarios.txt` = directorul build.
- Scenariile pot trimite taste (`keys=`) și comenzi de monitor QEMU (`mon=cmd:arg,cmd2`, `:` = spațiu). Când le ai pe
  amândouă, scrie `mon=` ÎNAINTEA lui `keys=` (keys ia restul rândului). Tastele pleacă primele, apoi comenzile.
- Rândurile așteptate nu pot conține `|` (e separatorul coloanelor din `scenarios.txt`).
- `disk=NUME.img` în coloana QEMU: discul de test e o copie nouă, marcată pentru scriere (`cyber.rw`), fără snapshot;
  `tests/disk/NUME/` (dacă există) se copiază în ea; după QEMU rulează `tools/after-<scenariu>.sh` (ex. `fsck.fat`).
- Captura la alt moment decât TEST READY: coloana captură `fișier.png@rândul de pe serial`.
- P6-509: un `tools/before-<scenariu>.sh` al cărui ajutor se termină singur (un client, nu un server) are un rând `# asteapta: N`:
  `tools/test.sh` îi lasă N secunde după ieșirea QEMU; fără rând, ajutorul e oprit imediat.
- Testele de interfață presupun ecran 1280×800 (QEMU) și ferestre centrate; cursorul pornește în mijlocul ecranului.
  Clicurile simulate din teste: `input::push_mouse`, tastele: `keyboard::push_key`; `ui::cursor()`/`ui::top_window()` ajută.
- Meniul Start listează tot ce e în `/bin` (fără `desktop`): un program nou schimbă numărul de rânduri — actualizează
  `items` în `test_desktop` și rândul `/bin = ...` din scenariul `log`.
- Programele n-au heap: stiva lor e 64 KiB; imaginile ferestrelor sunt `static mut` în program.
- Build-ul normal pornește desktopul; build-ul de test nu (testele pornesc ce le trebuie).
- Scenariile cu servere de test pe gazdă: `tools/before-<scenariu>.sh` pornește înainte de QEMU și e oprit după
  (`dns`: server DNS 15353; `tcp`: server web 18080; `appnet`: amândouă + ecou UDP 15354). Nucleul le vede la 10.0.2.2.
- Plăcile de rețea: `drivers/nic.rs` (`Card`, `NIC`); logica Realtek în crate-ul `rtl8168/` (teste pe gazdă cu `src/model.rs`).
  Un driver nou de placă implementează `Card` și se adaugă în `nic::init_global` și `nic::driver_for` (`hw` îl arată).
- Criptografia e în crate-ul `crypto/` (fără dependențe); nucleul o folosește pentru `random` (SHA-256) și testul `crypto`.
  Clientul TLS 1.3 e în `tls/` (folosit de `/bin/fetch`). Numerele aleatoare: `kernel/src/random.rs` — fără RDRAND (QEMU-ul
  de test) se bazează doar pe TSC: bune pentru teste, slabe în fața unui atacator serios.
- Scenariul `https` pornește `tools/before-https.sh` (serverul OpenSSL din `tls/tests/server.py`, 10.0.2.2:18443); rădăcina
  de test e scrisă în `/etc/certs/` doar de test (cheia ei privată e publică în repo — nu o pune niciodată în imaginea normală).
- Criptografia: `crypto/` (fără dependențe). Vectorii noi
  se adaugă în `crypto/src/vectors.rs` și se actualizează numărul din scenariul `crypto`.
- Valorile așteptate ale vectorilor se verifică mereu cu Python `cryptography` (OpenSSL) înainte să fie scrise în cod.
  Certificatele de test: `crypto/src/testcerts/` (scriptul `make.py`); OpenSSL face uneori chei RSA cu un bit mai puțin
  decât s-a cerut (2049 → 2048), deci verifică lungimea reală.
- Cârlige de test pentru pierderi TCP: `tcp::DROP_NEXT_SEND`, `tcp::DROP_RECV_AFTER` (doar în build-ul de test).
- **`tools/test.sh --no-build` nu construiește imaginile de test** — folosește-l doar după o rulare completă.
- **Atenție: la 17:41 UTC a pornit o ALTĂ sesiune programată în paralel** (a marcat P5-02 „în lucru” în timp ce
  această sesiune îl termina; conflictul din TASKS.md a fost rezolvat prin merge). Dacă două sesiuni se suprapun,
  fă `git pull` des și verifică TASKS.md înainte să începi o sarcină.
- Firele de sistem (`sched::spawn_system`, ex. citirea tastaturilor USB) nu sunt numărate de `sched::alive()`.
- Stiva de pornire e proprie (128 KiB); tabelele Limine nu se mai folosesc după `mem::init`.
- Testul complet durează ~8 minute în cloud; testul de stres e doar la cerere și zilnic în CI (`stress.yml`).

## Banda rapidă (P6-412, C191-3)
- `test-placa --baza …`: `--baza` = cele 31 de opțiuni ale martorului (`BASE_CHAIN` în `kernel/src/shell/ciclu.rs`), doar primul
  cuvânt (după `--i9 cNNN` dacă există). Auto-testul din `ciclu::self_test` (scenariul `ghpush`) cere ca rândul scurt să dea
  același text I9 ca rândul lung; dacă se schimbă lanțul implicit, se schimbă `BASE_CHAIN` și constanta `LONG` din test.
- `tools/candidati-de-sters.py --proba`: alegerea candidaților pe care `candidat.sh --publica` îi poate șterge (rulat și în CI).

## CI în trepte (P6-414, C191-5, D-017)
- **Push / pull request** = verificarea: toate scenariile fără `tests/istoric.txt` (`tools/test.sh --treapta oficiala`), 40 de
  părți + `stick`, **fără Release**. Un push nou anulează doar rularea de push în lucru, nu și pe cea de noapte.
- **Release `os-NNN`**: rularea de noapte (00:41 UTC = 02:41 ora României; sare dacă în `main` nu e cod nou față de ultimul
  `os-NNN`) sau la cerere: Actions → CI → „Run workflow” pe `main` (release bifat), ori
  `gh api -X POST repos/Adriancu91/cyber-universe/actions/workflows/ci.yml/dispatches -f ref=main -F 'inputs[release]=true'`.
- **Nu împinge o schimbare în `.github/workflows` cât lucrează o rulare oficială** (`schedule` sau la cerere): la capăt GitHub refuză
  Release-ul cu `HTTP 403`, deși testele sunt verzi (CI 638, CI 726; P6-488). Re-rularea nu ajută; se cere un Release nou pe `main`.
- **Istoric** (`tests/istoric.txt`): sâmbătă 22:23 UTC (duminică 00:23 la noi) sau la cerere (`-f 'inputs[treapta]=istoric'`),
  părțile `istoric-K` (câte ies din `tools/shard.py --matrice --treapta istoric`). Un scenariu nou în istoric: cele 4 condiții
  din capul fișierului + motivul pe rând; `tools/shard.py --verifica` refuză nume necunoscute sau din `tests/set-placa.txt`.
- Local: `tools/test.sh` fără `--treapta` = tot, ca înainte; `tools/shard.py --table 40 --treapta oficiala` = planul părților.
