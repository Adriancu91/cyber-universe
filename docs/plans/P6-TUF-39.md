# P6-TUF-39 — Kronos în panou: istoricul păstrat pe TUF, „Șterge conversația” (coada #37)

## Scop
Chatul cu Kronos din panou pierdea tot la o repornire a panoului (ținea doar ultimele 40 de comenzi, în memorie).
Acum conversația stă pe TUF și se poate șterge cu un buton, după „Sigur?”.

## Pași
1. `KronosHistory` în `tools/panou/panou.py`: câte un rând JSON (întrebare, răspuns, ora, durata) în
   `~/.local/share/cyber-panou/kronos-istoric.jsonl`, scris când răspunsul ajunge; ultimele 200 în memorie.
2. `Commands.clear_kronos()`: șterge fișierul și întrebările terminate din lista curentă. Cele încă pe drum rămân.
3. `POST /panou/kronos/sterge {"da": true}` (antetul `X-Cyber-Panou`; fără `da` = 400).
4. Pagina: chatul arată conversația păstrată (cu ora) și apoi ce e încă pe drum; butonul „Șterge conversația”
   cere „Sigur?”.

## Fișiere
`tools/panou/panou.py`, `tools/panou/pagina/index.html`, `tools/panou/test_panou.py`.

## Test
`test_panou.py`: păstrarea (și după repornire), adresele ascunse, ștergerea (fișierul dispare, întrebarea încă pe
drum rămâne), adresa fără „da” refuzată. Verificat în browser pe un panou de probă: conversația, dialogul, golirea.

## Riscuri
Conversația e text scris de Adrian: stă doar pe TUF (nu în hub, nu în repo).

## Surse
Cod scris de la zero.
