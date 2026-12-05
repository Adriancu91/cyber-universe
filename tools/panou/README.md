# Panoul live (P6-TUF-01)

O pagină în browser (pe laptopul TUF sau pe telefon, prin Tailscale) care arată ce face Cyber Universe OS.
Planul: `docs/plans/P6-TUF-01.md`. Comenzile C-179 („panou”) și C-181 (varianta A) din hub.

## Ce face (pasul 2: doar citire, din hub)
- `panou.py` citește din Cyber Hub la ~60 s, cu cereri condiționate (ETag; un fișier neschimbat nu costă nimic):
  `live/os-agent.md` (agentul de bord), `placa/COADA.md` (coada plăcii), `live/<sesiunea cea mai nouă>/puls.json` și
  `live/telefon/stare.md` (ramura `os/live`).
- Pagina (`pagina/index.html`) cere `/stare.json` la 30 s și arată cartonașe: Acum, Memorie și temperatură, Placa — coada,
  Jurnalul sistemului, Sesiunea vie, Starea pentru telefon. Fiecare cartonaș are vârsta datelor. Dacă agentul și pulsul
  tac peste 5 minute, pastila de sus devine roșie: „OS-ul nu mai trimite”.
- Adresele IP și MAC din textele OS-ului sunt ascunse (`…`) înainte de afișare.
- Doar citire: nu scrie nimic nicăieri, nu trimite comenzi.

## Siguranță
- Ascultă **doar pe adresa Tailscale a TUF** (aflată la pornire cu `tailscale ip -4`); refuză `0.0.0.0`. Rețeaua de acasă
  și internetul nu-l văd.
- Token-ul GitHub e cel pe care `gh` îl ține deja pe TUF (`gh auth token`), doar în memorie; nu e scris în niciun fișier.
- Pagina pune datele numai ca text (`textContent`), deci un text venit din OS nu poate deveni cod în pagină; antete
  `Content-Security-Policy`, `no-store`, `nosniff`.

## Pornire pe TUF
```
python3 tools/panou/panou.py            # ascultă pe adresa Tailscale, portul 8765
python3 tools/panou/panou.py --o-data   # o singură citire, tipărește starea (verificare)
```
Pe telefon (aplicația Tailscale pornită, același cont): `http://<adresa Tailscale a TUF>:8765/` (adresa o primește Adrian
în chat, nu stă în repo), sau `http://tuf:8765/` dacă MagicDNS e pornit în Tailscale.
Pornire singură la fiecare pornire a laptopului: `cyber-panou.service` (serviciu de utilizator) — **se instalează doar
după „da”-ul lui Adrian** (pașii sunt în capul fișierului).

## Test
`python3 tools/panou/test_panou.py` — fără rețea, pe datele inventate din `test-date/` (adrese din intervalele de
documentație 192.0.2.0/24 și un MAC local): cititorii, vârsta / tăcerea, ascunderea adreselor, fișiere stricate sau lipsă,
serverul HTTP (pagina, `/stare.json`, 404, antete) și refuzul lui `0.0.0.0`.

## Depinde de
Python 3 (doar biblioteca standard, fără pachete `pip`), `gh` autentificat, `tailscale` pe TUF.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Panourile de stare ale fermelor de test hardware (cartonașe, vârsta datelor, roșu la tăcere); System Monitor din Ubuntu
(ideea #6 din `laborator-tuf/idei-ubuntu.md`, doar ca afișare); API-ul public „contents” al GitHub (documentația GitHub).
