# Seiful (`seif.cus`, versiunea 1) — P6-TUF-28

Un singur fișier criptat pe stick (`/usb/seif.cus`) sau pe disc (`/disk/seif.cus`). Ține fișierele secrete: tokenuri și chei.

## Formatul
| octeți | ce |
|---|---|
| 0–7 | `CYBSEIF1` |
| 8–11 | versiunea, 1 (u32, little-endian) |
| 12–23 | Argon2id: memoria în KiB, trecerile, benzile (câte un u32) |
| 24–39 | sarea (16 octeți aleatori, nouă la fiecare parolă) |
| 40–51 | nonce-ul ChaCha20-Poly1305 (12 octeți aleatori, nou la fiecare scriere) |
| 52–55 | zero |
| 56–… | intrările criptate cu ChaCha20-Poly1305 (RFC 8439); antetul de 56 de octeți e datele asociate |
| ultimii 16 | eticheta Poly1305 |

- **Cheia** = Argon2id(parola, sarea, date asociate `cyber-universe seif v1`), 32 de octeți (RFC 9106, versiunea 0x13).
  Seiful nou: 64 MiB, 3 treceri, 1 bandă. Antetul nu poate cere mai mult de 1 GiB, 10 treceri sau 8 benzi.
- **Intrările**, una după alta, fiecare cu:
  - lungimea numelui (u16);
  - numele, adică calea secretului (ex. `/usb/github.token`);
  - lungimea valorii (u32);
  - valoarea.
- Orice octet schimbat e prins de Poly1305: seiful nu se deschide și nu se citește nimic.
- **Scrierea:** întâi `seif.cus.nou`, citit înapoi și verificat, apoi vechiul șters și noul redenumit. Dacă scrierea se oprește
  între ultimii doi pași, la următoarea căutare `seif.cus.nou` (deja verificat) e pus la loc ca `seif.cus` (P6-356).
- **Memoria Argon2** (64 MiB la seiful nou) e suprascrisă cu zero imediat după calculul cheii, nu doar eliberată (P6-356).

## Cine ce vede
- **Cheia și valorile** stau doar în memoria nucleului (`kernel/src/seif.rs`). La închidere sunt șterse, suprascrise cu zero.
- **Un program** primește o valoare doar dacă:
  - a cerut secretul (`SYS_SECRET`, P6-23);
  - apoi deschide calea lui.
  Sunt aceleași reguli ca pentru fișierele text de dinainte.
- **`SYS_SEIF`** (51): stare, deschide, închide, creează, pune, listă (doar nume), schimbă parola, scoate, închide-după (8: minute fără folosire, 0 = niciodată; setarea `seif_inchide_dupa`, pusă de `seif` la fiecare deschidere).
  E permis doar programelor fără limite, adică programelor sistemului. Nu dă niciodată valori.
- **Pornirile fără om** (decizia lui Adrian, (a)): un token separat, cu drepturi minime (doar rapoartele în hub), rămâne în afara seifului.
