# P6-TUF-74 — profilul utilizatorului (coada #73 a laboratorului TUF)

## Scop
Un profil (nume, poză, culoare, preferințe) folosit de desktop și de panoul live.

## Pași
1. `user/src/profil.rs` (comun): cheile din setări `nume`, `poza`, `culoare_profil` (6 culori), `salut` (da/nu),
   `profil_panou` (da/nu); poza tăiată pătrat la mijloc, 96 × 96, salvată `profil.bmp` lângă setări (BMP 24 de biți,
   citit/scris de codul nostru); desenul în cerc: poza sau inițialele pe culoare.
2. `/bin/profil`: fereastra (Sus/Jos rândul; scrii numele; Enter schimbă poza — pozele din `/usb/poze`, `/disk/poze`,
   stick, disc, apoi iar inițialele —, culoarea, salutul, panoul; Ctrl+S / Salvează; Esc) și comenzile
   `profil arata | nume | poza <cale>|initiale | culoare | salut | panou`.
3. Desktopul: poza (sau inițialele) în cerc lângă „Salut, <nume>!”; fără salut când `salut = "nu"`.
4. Nucleul: `servicii::profile_for_panel()`; `puls.json` al sesiunii live are `profil: {nume, culoare}` (sau `null`
   când profilul spune nu / nu are nume). Doar numele și culoarea pleacă; poza niciodată.
5. Panoul (ramura `wip/tuf-panou-profil`): păstrează `profil` din puls și îl arată în antet (cerc cu inițiale pe culoare).
6. Setări > Aspect: rândul „Profil” deschide fereastra; pagina de ajutor `profil`; captura ei; MANUAL.md.

## Fișiere
`user/src/profil.rs`, `user/src/bin/{profil,desktop,settings}.rs`, `kernel/src/servicii.rs`, `kernel/src/shell/live.rs`,
`kernel/src/main.rs` (`test_profile`), `kernel/Cargo.toml`, `tests/scenarios.txt`, `tests/screens/profil.png`,
`boot/initrd/ajutor/profil.txt` (+ captura), `docs/MANUAL.md`.

## Test
Scenariul `profil`: comenzile (nume, culoare, culoare necunoscută → 2, poza → `profil.bmp` de 54 + 96·96·3 octeți,
poză lipsă → 1 fără schimbări, salut), `puls.json` cu `"profil":{"nume":"Ana Maria","culoare":"verde"}` apoi `null`
cu `panou nu`, desktopul cu poza, fereastra (Jos, Jos, Enter → portocaliu, Ctrl+S salvează). Trec și: setari, teme,
desktop, prima-pornire, ajutor, f1, boot, ghpush.

## Riscuri
- Numele ajunge în hub cu pulsul sesiunii live (doar dacă profilul o permite; implicit da — se poate opri din fereastră).
- O poză foarte mare se decodează întreagă (heap 8 MiB, ca la `foto`).

## Surse
Ideea: poza și numele contului din sistemele desktop. Cod propriu.
