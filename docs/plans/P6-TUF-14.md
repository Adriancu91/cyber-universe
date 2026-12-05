# P6-TUF-14 — Harta spațiului pe disc (coada #12 a laboratorului TUF, idei #7)

## Scop
Programul nou `harta` („Harta discului”) arată unde s-a dus spațiul de pe stick sau de pe disc:
- **sus, cât de plin e tot volumul:** folosit, total și liber, cu o bară;
- **o fâșie colorată** cu o bucată pentru fiecare element al dosarului curent, pe măsura mărimii lui;
- **câte un rând pentru fiecare element,** cel mai mare primul, cu bară, mărime și procent.

Navigarea:
- Enter sau clic intră într-un dosar, iar Backspace urcă;
- `f` deschide dosarul în Fișiere;
- Esc închide.

Pornește pe stick, sau pe `/disk` dacă nu e stick. Cu `harta <dosar>` pornește în dosarul dat.

## Pași
1. **Nucleul:**
   - metoda nouă `space()` în `FileSystem`;
   - FAT32 numără clusterele libere direct în FAT. Rezultatul e exact, orice ar scrie în FSInfo, și se citește în bucăți de 64 KiB;
   - `fs::space(path)`;
   - apelul de sistem `fs_space` (47), care dă totalul și liberul în octeți și verifică dreptul de citire ca `stat`.
2. **Biblioteca:** `cyber_user::fs_space`.
3. **`/bin/harta`:**
   - parcurge o singură dată, cu `list` și `stat`, cel mult 40 000 de intrări și 24 de niveluri. Peste limită, totalurile apar ca „cel puțin”;
   - construiește arborele mărimilor în memorie și sortează fiecare dosar după mărime.
4. **Rânduri noi:** în catalogul lansatorului („spatiu”, „plin”…) și în Setări → Fișiere.

## Fișiere
- `kernel/src/fs/vfs.rs`
- `kernel/src/fs/fat32.rs`
- `kernel/src/fs/mod.rs`
- `kernel/src/syscall/mod.rs`
- `kernel/src/main.rs`
- `kernel/Cargo.toml`
- `user/src/lib.rs`
- `user/src/bin/harta.rs` (nou)
- `user/src/bin/lansator.rs`
- `user/src/bin/settings.rs`
- `tests/disk/harta/`
- `tests/scenarios.txt`

## Test
Scenariul `harta`, pe discul de test cu `tests/disk/harta/harta/`: 4 fișiere, 2 dosare, 20 350 de octeți. Are 10 verificări și captura `tests/screens/harta.png`. Verifică:
- spațiul liber al lui `/disk` e între 0 și total, iar rădăcina din memorie nu are mărime;
- totalurile exacte;
- intrarea în cel mai mare dosar și ieșirea din el;
- al doilea dosar;
- `f` deschide Fișiere;
- Esc închide.

Trec și `log` (cu lista `/bin` nouă), `lansator`, `setari`, `editor` și `sysapps`.

## Riscuri
- **Pe un stick mare,** numărarea clusterelor citește tot FAT-ul (de exemplu 16 MiB la 32 GiB). Se face o singură dată, la deschiderea hărții.
- **Parcurgerea** cere câte un `stat` pentru fiecare fișier. Pentru mii de fișiere durează câteva secunde; fereastra arată „Masor …” până atunci.

## Surse
Doar idei: analizoarele de spațiu pe disc ale sistemelor desktop (inele sau dale pe dosar). Pentru FAT32 am folosit specificația publică a formatului: o intrare FAT egală cu 0 înseamnă cluster liber. Codul e de la zero.
