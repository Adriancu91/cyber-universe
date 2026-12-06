# Reguli clean-room (studiu legal și reconstrucție)

Scopul: să înțelegem cum funcționează alte sisteme și să scriem **propria** implementare,
fără să încălcăm drepturi de autor sau licențe.

## Ce AVEM VOIE să folosim
| Sursă | Permis |
|---|---|
| Documentație publică Microsoft (learn.microsoft.com), specificații publicate | Da — citim, înțelegem comportamentul |
| Comportament observat al programelor (ce intră, ce iese) | Da |
| Standarde deschise: UEFI, ACPI, Intel/AMD SDM, USB, PCI, ELF, PE/COFF, FAT32 | Da |
| Wiki-uri educative: OSDev Wiki, cărți și cursuri despre sisteme de operare | Da |
| Cod open source (Linux, ReactOS, Haiku, SerenityOS, Redox) | Citit pentru idei — **DA**. Copiat — **NU** |

## Ce NU avem voie
- Cod sursă Windows scurs, dezasamblat sau decompilat. Niciodată, sub nicio formă.
- Copierea de cod din proiecte GPL/LGPL (ar obliga tot Cyber Universe la acea licență).
- Copierea de cod din orice proiect fără să respectăm licența lui (cod MIT străin: doar cu notificarea lui păstrată).
- Punerea firmware-ului NVIDIA în repo sau în arhivele de stick (îl descarcă Adrian singur; D-015).

## Procedura pentru o funcție nouă
1. **Studiu:** se scrie în `docs/specs/<nume>.md` CE face funcția (intrări, ieșiri, erori, cazuri limită),
   cu sursele folosite (link-uri). Fără cod din alte proiecte în acest fișier.
2. **Implementare:** codul se scrie DOAR pe baza fișierului de specificație.
3. **Test:** testele verifică comportamentul descris în specificație.
4. **Sursa de inspirație** se notează în README-ul modulului.

## Componente terțe folosite ca atare (nu copiate în cod)
| Componentă | Licență | Rol |
|---|---|---|
| Limine | BSD-2-Clause | bootloader |
| OVMF | BSD-2-Clause-Patent | firmware UEFI pentru teste în QEMU |
| Crate-ul generat din antetele NVIDIA (prin Cyber-GPU) | MIT, notificarea NVIDIA păstrată | adrese și câmpuri de registre |
| `zip` 9.4.1 (adaptat, `office/vendor/zip`, P6-TUF-87) | MIT, `LICENSE` păstrat lângă cod, schimbările în `PATCH.md` | arhive zip pentru `.docx` (modulele office K.G.B.) |
| `flate2` 1.1.11 (adaptat, `office/vendor/flate2`, P6-TUF-87) | MIT OR Apache-2.0, licențele păstrate lângă cod, schimbările în `PATCH.md` | compresia deflate a lui `zip` |
| Cutiile folosite neschimbate de modulele office K.G.B. (`hashbrown`, `serde`, `serde_json`, `uuid`, `blake3`, `base64`, `miniz_oxide`, `indexmap`, `memchr` etc.) | MIT / Apache-2.0 / BSD / CC0 / Unlicense; lista: `office/LICENTE.md` | descărcate de Cargo la construire, nu copiate în repo |

Codul nostru: proprietar de la commit-ul de după `0bf1303` (D-015); versiunile anterioare au fost MIT.

_Nu sunt sfaturi juridice; regulile de mai sus sunt prudente intenționat._
