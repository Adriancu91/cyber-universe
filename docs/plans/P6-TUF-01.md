# P6-TUF-01 — Panoul live al OS-ului (C-179 „panou”, C-181 varianta A) · DOAR planul

> Sarcina: `laborator-tuf/SARCINA-01-panou.md` din hub, aprobată de Adrian pe 5 dec 2026, 07:53 și 07:57: „Fără raft,
> începem să ne scriem propriile aplicații de la 0 în TUF”. Scrie laboratorul TUF pe ramura `wip/tuf-panou`; sesiunea OS
> verifică și unește. Pasul 1 este acest plan. Codul începe abia după ce planul e citit de sesiunea OS și de centru.

## Scop
O pagină în browser, pe laptopul TUF sau pe telefonul lui Adrian, care arată **live** ce face Cyber Universe OS:
starea (versiunea, de cât timp merge, memoria, temperatura), ce rulează pe placă, coada de teste și ultimele rânduri din
jurnal. Mai târziu adaugă butoane și discuția cu agentul.
Regulile de bază:
- **Totul e scris de noi, de la zero.** Nu folosim cadre web, biblioteci străine sau cod copiat.
- **Nimic nu intră din afară în OS.** OS-ul trimite el starea spre afară.

## Ce există deja (punctul de plecare; nu se schimbă nimic din ele)
| ce | unde | cât de des | ce conține |
|---|---|---|---|
| `live/os-agent.md` (agentul de bord, `agent veghe`) | hub, `main` | ~2 min (cifrele), ~10 min (rezumatul lui Claude) | rezumat, abateri, `uptime`, `mem`, `lucrare stare`, `net`, ultimele rânduri din jurnal |
| `live/<sesiune>/puls.json` (canalul viu, P6-129) | hub, `os/live` | 60 s, doar cât e deschisă o sesiune vie | `ora`, `stare`, `astept_nr`, `rulate`, `refuzate`, `paza`, `sistem` (versiunea, memoria, temperatura) |
| `live/telefon/stare.md` (P6-144) | hub, `os/live` | la cerere (`telefon`) | sistemul, testele de placă din pornire, tabloul plăcii, 15 rânduri de jurnal |
| `live/os-agent-comenzi.md`, `integrare/cyber-universe/os-comenzi.md` | hub, `main` | — | comenzile (le citește OS-ul; panoul doar le arată, nu scrie) |

În OS există deja tot ce trebuie pentru trimitere: clientul HTTPS cu TLS 1.3 și certificatul verificat (`user/src/https.rs`,
`http_client.rs`), HMAC-SHA-256 (`cyber_crypto`), JSON (`cyber_json`) și forma semnată a canalului viu (`docs/LIVE.md`).

## Pași
1. **Planul** (acesta). Test: îl citesc sesiunea OS și centrul. Răspunsurile la întrebările de mai jos, din „Ce aștept”.
2. **Panoul v0, doar citire, din hub.** Pe TUF rulează un server mic, `tools/panou/panou.py`:
   - La ~60 s citește fișierele din tabelul de mai sus prin API-ul GitHub, cu cereri condiționate (ETag). Un răspuns
     neschimbat (304) nu se numără la limita GitHub. Citește cu autentificarea `gh` deja pusă pe TUF; token-ul nu e copiat
     nicăieri.
   - Desface fișierele în câmpuri, cu cititorul nostru pentru forma `os-agent.md` / `puls.json`, și le dă paginii ca JSON
     (`/stare.json`).
   - Pagina `tools/panou/pagina/index.html` e un singur fișier HTML + CSS + JS scris de noi. Cere `/stare.json` la 30 s și
     arată cartonașe: **Acum**, **Placa**, **Memorie / temperatură**, **Coada de teste**, **Jurnal**, plus „vechimea”
     datelor. Peste 5 min de la ultimul puls / ultima veghe, cartonașul devine roșu cu „OS-ul nu mai trimite”.
   - Serverul ascultă **doar pe interfața Tailscale** a TUF. Adresa e aflată la pornire (`tailscale ip`) și nu e scrisă în
     cod. Rețeaua locală și internetul nu-l văd; îl văd doar dispozitivele lui Adrian din Tailscale.
   - Înainte de afișare, adresele IP și MAC din textele OS-ului se înlocuiesc cu `…`. Așa o captură de ecran a panoului nu
     scapă nimic.
   Test: vezi „Test”.
3. **Canalul rapid (în QEMU pe TUF) — FĂCUT (5 dec, ramura `wip/tuf-panou`).** OS-ul trimite starea **direct** spre serverul de pe TUF, la câteva secunde.
   *Cum s-a făcut, diferit de schița de mai jos:* trimiterea rulează pe un fir de sistem (`panou 5` pornește și se întoarce imediat, deci
   lista automată merge mai departe; `panou opreste`, `panou stare`); nucleul trimite singur prin TCP-ul lui (fără program, fără
   scrieri pe stick); semnătura e în antetul `X-Cyber-Semnatura`, peste `cyber-panou-1\n<corpul exact>`; serverul primește
   stările pe o a doua adresă (`--adresa-os`, rețeaua de acasă; QEMU: 127.0.0.1), care nu dă nici pagina, nici starea.
   - În OS, o comandă nouă, `panou <secunde> [minute]` (pe lista albă, doar citiri). Pornește din shell sau dintr-un rând
     `panou 5` în `auto\teste.txt` și face o buclă: la fiecare `<secunde>` (implicit 5) adună starea într-un JSON
     (forma de mai jos), îl semnează și îl trimite cu `POST /os/stare` spre adresa din `/usb/hub/panou.conf`.
   - Se oprește la Esc, după `[minute]` sau când serverul răspunde de 3 ori la rând `410` („nu mai vreau”). Un trimis
     eșuat nu se repetă: vine altul peste 5 s.
   - Serverul verifică semnătura și numărul (crescător) și păstrează ultimele ~200 de stări în memorie. Pagina primește noutățile
     pe loc, printr-o conexiune ținută deschisă (`text/event-stream`, scrisă de noi), și cere din nou doar dacă aceasta cade.
   - În QEMU (rețea „user”), OS-ul ajunge la TUF prin adresa de gazdă a QEMU. Totul rămâne în laptop.
   Test: scenariul QEMU nou `panou` (vezi „Test”).
4. **Butoanele** (abia după ce 2–3 merg și Adrian le-a văzut): nu e în planul acesta. Direcția: comenzile merg tot prin
   forma semnată a canalului viu (`c-NNNN.json`, `cyber-live-1`, aceeași poartă din `live.rs`), listă albă, iar la
   scriere / ștergere / repornire confirmarea lui Adrian pe telefon. Plan separat (P6-TUF-02).

## Forma stării (pasul 3): `cyber-panou-1`
```json
{"forma":"cyber-panou-1","nr":17,"ora":"2026-12-05 09:12:03","pornit_s":711,
 "versiune":"os-594","memorie":{"libera_mib":130339,"folosita_kib":434444},"temp_cpu_c":41,
 "lucrare":"niciuna","placa":{"ultimul":"gpu-tur TRECE","in_curs":null},"coada":["test-placa --i9"],
 "live":{"sesiune":null,"astept_nr":null},"paza":"neactivat",
 "jurnal":["[ 704.300] INFO  gpu: gpu0: i13-strat: TRECE", "…"],
 "semnatura":"<64 cifre hex>"}
```
- Semnătura (FĂCUT așa): antetul HTTP `X-Cyber-Semnatura` = HMAC-SHA-256 cu cheia `/usb/hub/panou.cheie` (≥ 32 de octeți;
  aceeași pe TUF, în afara repo-ului) peste `cyber-panou-1\n<corpul JSON exact cum a fost trimis>` (nu mai e câmp în JSON).
  Câmpurile reale: `forma, nr, ora, pornit_s, versiune, stick, memorie_libera_mib, temp_c, temperatura, teste_placa,
  tablou_placa, sesiune_vie, paza, jurnal`. Cheia e **alta decât `live.cheie`**:
  panoul doar citește, deci nu are nevoie de cheia care dă comenzi.
- `nr` crește la fiecare trimitere și repornește de la 1 la fiecare pornire. Serverul ține minte `(pornit_s, nr)` și
  respinge o stare repetată sau mai veche.
- Fără câmpul `net` (IP-uri, MAC); la `jurnal` cel mult 20 de rânduri, fiecare cel mult 200 de caractere; în total cel mult
  16 KiB pe trimitere.
- Cât de des: 5 s în pasul 3. Asta înseamnă ~3 KiB la 5 s, neglijabil. Pe hub rămâne 60 s / 2 min, ca azi.

## Ce rulează unde
| unde | ce | scris de |
|---|---|---|
| OS (pasul 3) | `kernel/src/shell/panou.rs` (nou: adună starea, o semnează, o trimite; aceleași citiri ca `telefon` / `sistem`), un rând în `shell/mod.rs` (comanda și ajutorul), un rând în lista albă din `auto.rs` | laboratorul, pe ramură. **Sesiunea OS spune dacă preferă să scrie ea partea din nucleu** (C-181: nu scriem amândoi în aceleași fișiere) |
| TUF | `tools/panou/panou.py` (serverul: citește hub-ul, primește stările, servește pagina), `tools/panou/pagina/index.html` | laboratorul |
| TUF (o dată) | un serviciu de utilizator `systemd --user` (`tools/panou/cyber-panou.service`), ca panoul să pornească singur. Pornirea lui, doar cu acordul lui Adrian | laboratorul |

**Limbajul serverului:** Python 3, doar biblioteca lui standard, fără niciun pachet `pip`. E aceeași cale ca serverele de test
deja existente (`tools/ghpush-test-server.py`, `tools/claude-test-server.py`): e pe TUF și în CI, e ușor de citit, iar
HMAC-ul se verifică cu `hmac` din biblioteca standard. Alternativa ar fi Rust doar cu `std` și refolosind `cyber_json` /
`cyber_crypto`. Am lăsat-o pentru mai târziu, dacă serverul crește. Pagina e HTML / CSS / JS simplu, fără cadre.

## Fișiere
`docs/plans/P6-TUF-01.md` (acesta); pasul 2: `tools/panou/panou.py`, `tools/panou/pagina/index.html`,
`tools/panou/README.md` (pornirea pas cu pas + sursele de inspirație, clean-room), `tools/panou/test_panou.py`;
pasul 3: `kernel/src/shell/panou.rs`, `shell/mod.rs` + `auto.rs` (câte un rând), `tests/scenarios.txt` (rândul `panou`),
`tools/panou-test-server.py` sau un mod de test în `panou.py`, `docs/LIVE.md` (secțiunea „Panoul”).

## Test
- **Pasul 2 (pe TUF, fără OS):** `tools/panou/test_panou.py` folosește copii ale fișierelor din hub, puse într-un dosar de
  test, fără rețea:
  - cititorul scoate câmpurile corecte din `os-agent.md` și `puls.json`;
  - un puls mai vechi de 5 min → „OS-ul nu mai trimite”;
  - IP-urile și MAC-urile ies `…`;
  - un fișier stricat nu oprește serverul.
  Apoi, de mână, pagina pe TUF și pe telefon, prin Tailscale. Adrian confirmă că o vede.
- **Pasul 3 (QEMU pe TUF, KVM):** scenariul `panou`. OS-ul pornește `panou 1 1` spre serverul de test, iar serverul verifică:
  - cel puțin 30 de stări primite;
  - semnăturile bune și numerele crescătoare;
  - o stare cu semnătura greșită, una cu numărul repetat și una prea mare sunt respinse fără să oprească bucla;
  - după `410` OS-ul se oprește singur.
  Pe ecranul OS-ului trebuie să apară rândul „panou: N trimise”. Scenariul rulează și în CI, ca `ghpush`.
- Setul de siguranță al plăcii trebuie să rămână verde: pasul 3 nu atinge placa video.

## Riscuri
- **Cheia panoului pe stick:** dacă cineva o fură, poate trimite stări false spre panou, dar nu poate da comenzi (de aceea e
  o cheie separată). Cheia nu intră în repo sau în hub.
- **Pe workstation (după QEMU):** OS-ul de pe placă trebuie să ajungă la TUF. TUF e în Tailscale, OS-ul nu, iar Tailscale
  nu e scris de noi. Variante: (a) TUF și workstation-ul în aceeași rețea de acasă: OS-ul trimite spre TUF în rețeaua locală
  (adresa în `panou.conf` pe stick, nu în cod); (b) un releu HTTPS (C-179 punctul 5), pentru care OS-ul are deja clientul
  TLS. **Decizie de luat după pasul 3**, de centru + Adrian. Până atunci rămâne panoul din hub (pasul 2).
- **Fără TLS în QEMU.** Pasul 3 merge pe HTTP simplu, semnat, doar în interiorul laptopului. Pentru rețeaua reală: HTTPS cu
  un certificat al nostru, a cărui rădăcină se pune în `/etc/certs` (cum face deja testul `ghpush` cu `test.cyber.local`).
- **Limita GitHub** la pasul 2: ~4 fișiere / minut cu ETag → mult sub 5 000 de cereri pe oră.
- **TUF închis sau adormit** → panoul nu merge, OS-ul nu pățește nimic (trimiterile eșuate sunt ignorate).
- **Date vechi arătate ca noi:** fiecare cartonaș are ora datelor și „acum X min”; nimic nu e arătat fără vârsta lui.

## Ce aștept de la Adrian (când e momentul)
- Pasul 2: Tailscale pe telefon (aplicația oficială, același cont), ca să deschidă pagina; atunci îi dau adresa în chat.
- Pasul 3: nimic (totul în QEMU).
- Mai târziu: „da” pentru pornirea singură a panoului pe TUF (serviciul de utilizator) și decizia (a) / (b) pentru workstation.

## Surse (clean-room: doar idei, niciun cod citit sau copiat)
- Panourile de stare ale fermelor de test hardware (o pagină cu cartonașe, vârsta datelor, roșu la tăcere) și
  System Monitor din Ubuntu (ideea #6 din `laborator-tuf/idei-ubuntu.md`): doar ca idei de afișare.
- Forma „OS-ul sună afară, nimic nu intră”: C-179 și forma noastră `cyber-live-1` (`docs/LIVE.md`).
- „Server-Sent Events” (`text/event-stream`): standard public HTML (WHATWG); îl scriem noi, fără bibliotecă.
- HMAC-SHA-256: RFC 2104 / FIPS 180-4, deja în `cyber_crypto`.
