# P6-TUF-13 — Setări pe panouri, cu căutare (coada #11 a laboratorului TUF, idei #14)

## Scop
Până acum Setările erau o fereastră mică, cu fusul orar și tastatura. Acum:
- **6 panouri în stânga:** Ceas și limbă, Rețea, Sistem, Fișiere, Jurnale, Programe;
- **o căsuță de căutare sus.** Scrii „wifi”, „coș”, „versiune veche” sau „ora” și vezi rândul potrivit, oricare ar fi panoul lui.

Setările adevărate rămân fusul orar și tastatura, cu același fișier `config/settings.toml` (P6-61) și cu butonul Salvează.
Celelalte rânduri:
- arată o stare: ora acum, „repornire necesară”, câte programe au căzut;
- sau duc la unealta care face treaba: Rețea, Actualizează (în terminal), Despre sistem (cu revenirea), Monitor, Fișiere, Coșul, Jurnale, Module, Lansator.

## Pași
1. Rescris `user/src/bin/settings.rs`. Are un tabel de rânduri; fiecare rând are panou, nume, explicație, cuvinte-cheie și fel.
   Felurile: fus, tastatură, deschide program, ceas, repornire, căderi.
2. Căutarea:
   - fiecare cuvânt scris trebuie să se potrivească cu numele, cuvintele-cheie, panoul sau explicația;
   - cele mai bune rezultate sunt primele, iar butoanele merg direct din rezultate;
   - Enter duce la panoul primului rezultat;
   - Esc golește căutarea, iar al doilea Esc închide fereastra;
   - sus/jos schimbă panoul.
3. Litera `q` nu mai închide fereastra, pentru că acum se scrie în căutare. Închiderea e cu Esc sau cu ×.

## Fișiere
- `user/src/bin/settings.rs`
- `kernel/src/main.rs`: testul nou și clicurile testului `editor`
- `kernel/Cargo.toml`
- `tests/scenarios.txt`

## Test
Scenariul `setari`: 12 verificări, plus captura `tests/screens/setari.png`. Verifică:
- căutările „wifi”, „cos”, „ora”, „zzz” (nimic) și „versiune veche” (două cuvinte);
- Enter duce la panoul Sistem;
- „Deschide” pornește Despre sistem;
- Esc închide fereastra.

Scenariul `editor` salvează în continuare fusul +2 și tastatura ro, cu clicuri pe noile locuri.
Trec și `lansator`, `sysapps` și `layout-boot-usb`.

## Riscuri
- **Rândurile sunt scrise de mână.** O unealtă nouă primește rând când apare, așa cum s-a făcut aici pentru coș, căderi și lansator.
- **Coșul se deschide la `/usb/.cos`.** Fără stick, Files arată eroarea lui obișnuită.

## Surse
Doar idei: ferestrele de setări cu panouri și căutare ale sistemelor desktop. Codul e de la zero.
