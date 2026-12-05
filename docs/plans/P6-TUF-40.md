# P6-TUF-40 — gestionarul de pornire (coada #38)

## Scop
Adrian vede ce pornește odată cu OS-ul și poate opri sau porni fiecare lucru (🟡: întâi „Sigur?”). Ce ține de
siguranță se vede, dar nu se oprește de aici.

## Ce pornește cu OS-ul
| nume | ce e | se poate opri |
|---|---|---|
| `desktop` | desktopul grafic (oprit = consola text) | da |
| `actualizari` | verificarea actualizărilor, în fundal (P6-TUF-25) | da |
| `consola` | consola de la distanță, când există `remote.porneste` (P6-49) | da |
| `hub` | comenzile din hub, când există `hub/la-pornire` (P6-64) | da |
| `seif` | fereastra seifului la pornirea desktopului (P6-TUF-28) | da |
| `teste-automate` | lista automată de teste (`auto/teste.txt`) | nu (placa) |
| `revenire` | revenirea la versiunea veche dacă cea nouă nu pornește | nu (siguranță) |

Când `panou` (P6-TUF-03, alt branch) se unește, intră și el în listă (`panou-la-pornire`).

## Pași
1. `kernel/src/servicii.rs`: lista, `enabled(nume)` (citește `pornire_<nume>` din setări; lipsă = pornit), `set`
   (schimbă doar rândul lui, restul fișierului rămâne), comanda `servicii` (listă / `opreste` / `porneste`).
2. `main.rs`: fiecare serviciu pornește doar dacă e pornit; jurnalul spune ce e oprit.
3. `user/src/settings.rs`: aceeași listă (`SERVICES`) și `service_on`; desktopul nu mai deschide fereastra seifului
   dacă `seif` e oprit.
4. Setări > panoul nou „Pornire”: câte un rând pe serviciu, cu butonul Oprește / Pornește. Prima apăsare îl face
   „Sigur? Da” (galben), a doua salvează.

## Test
QEMU `servicii`: comanda din shell (oprit, pornit la loc, celelalte rânduri păstrate, refuzul pentru `revenire` și
pentru un nume necunoscut), apoi Setări > Pornire: prima apăsare nu schimbă nimic, a doua oprește `seif`, iar nucleul
citește aceeași cheie. Captura `tests/screens/servicii.png`. Regresii: desktop, setari, drepturi-setari, seif,
prima-pornire.

## Riscuri
Un desktop oprit lasă consola text: Adrian îl pornește la loc cu `servicii porneste desktop`, apoi repornire.

## Surse
Lista de pornire a oricărui sistem de birou (pornit / oprit pe rând); cod scris de la zero.
