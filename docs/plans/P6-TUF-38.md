# P6-TUF-38 — notificări în panou (coada #36)

## Scop
Panoul anunță singur, doar în pagină (fără e-mail): un record nou, un test pe placă terminat, OS-ul care nu mai
trimite (sau trimite din nou), laboratorul TUF care nu mai scrie în raport de peste 3 ore (sau scrie din nou).

## Pași
1. `Notices` în `tools/panou/panou.py`: pentru fiecare fel ține o cheie (recordul, numele ultimului raport de test,
   „tăcut/trimite” pentru OS și pentru laborator). Prima privire doar ține minte; o cheie schimbată = o notificare.
   Ultimele 50 stau în `~/.local/share/cyber-panou/notificari.json`, deci o repornire a panoului anunță ce s-a
   schimbat cât a fost oprit.
2. Sursa nouă `laborator`: rândul „Actualizat” din `laborator-tuf/raport.md` din hub.
3. Verificarea la fiecare citire a hub-ului (~1 min); o notificare nouă trezește pagina pe loc (fluxul `/evenimente`).
4. Pagina: clopoțelul din antet cu numărul necitite (ce s-a citit se ține minte doar în acest browser), lista la
   clic, câte un mesaj scurt în colț pentru fiecare notificare nouă (dispare după 15 s sau la clic). La prima
   deschidere a paginii nu apar mesaje pentru notificările vechi.

## Fișiere
`tools/panou/panou.py`, `tools/panou/pagina/index.html`, `tools/panou/test_panou.py`.

## Test
`test_panou.py`, clasa `Announcements`: prima privire tăcută, record nou, test terminat (cu adresele ascunse),
OS oprit, fără date = nimic, laboratorul tăcut și din nou activ, păstrarea la repornire. Verificat în browser pe un
panou de probă: clopoțelul (4 necitite → 0 după clic), lista, mesajele din colț.

## Riscuri
Fără. Pagina doar citește; nimic nu pleacă din TUF.

## Surse
Idee comună (clopoțelul cu necitite); cod scris de la zero.
