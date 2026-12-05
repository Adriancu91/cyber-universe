# P6-TUF-31 — Profiluri de putere: comutatorul și afișarea (coada #29 a Laboratorului TUF, idei #12)

## Scop
Adrian alege un profil (economic, echilibrat, performanță) și îl vede peste tot: în bara desktopului, în Setări și în
programul `putere`. **Efectul pe calculator sau pe placă nu face parte din sarcină:** ține de paza termică a centrului
și vine cu un plan separat, aprobat. Azi profilul e doar o alegere salvată.

## Pași
1. `user/src/settings.rs`:
   - lista `POWER` (cheie, nume, ce va face), `power(text)` (implicit echilibrat);
   - `with(text, cheie, valoare, buf)`, care schimbă un singur rând și le păstrează pe celelalte.
2. Setări: rândul „Profil de putere” în panoul Sistem (căutare: putere, energie, baterie…), butonul „schimba”.
   Salvarea nu mai pierde rândurile necunoscute ale fișierului.
3. Desktopul: eticheta mică cu profilul, înaintea ceasului.
4. Programul `putere`: fereastra cu trei butoane mari (1/2/3 sau clic), `putere info`, `putere <profil>`.
5. Lansatorul și README-urile.

## Fișiere
`user/src/settings.rs`, `user/src/bin/{settings,desktop,putere,lansator}.rs`, `kernel/src/main.rs` (testul),
`tests/scenarios.txt`.

## Test
Scenariul `putere` în QEMU:
- `putere info` arată implicit „echilibrat”;
- `putere performanta` adaugă rândul și păstrează exact celelalte rânduri (comparare octet cu octet);
- un profil greșit dă codul 2;
- în Setări, căutarea „putere”, „schimba” și „Salveaza” trec profilul pe economic fără să piardă alte rânduri;
- fereastra `putere` (captura) trece pe echilibrat cu tasta 2.

Trec și `setari`, `editor`, `desktop` (bara are eticheta), `lansator`, `log`.

## Riscuri
- Meniul Start arată cel mult 28 de programe. Acum sunt mai multe, iar restul se găsesc cu „Cauta” (lansatorul).
  Testul `desktop` ține cont de asta.
- Pasul următor (efectul) cere planul centrului pentru paza termică: nuclee, lucrări grele, placa.

## Surse
Idei (fără cod) din comutatoarele de mod de putere ale laptopurilor și sistemelor desktop. Codul e scris de la zero.
