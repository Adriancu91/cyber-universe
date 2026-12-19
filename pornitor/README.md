# `pornitor` — primul program de pe discul propriu al OS-ului (P6-553)

**Ce face.** Pe SSD, `EFI/BOOT/BOOTX64.EFI` e programul acesta, nu Limine. Alege una din cele două copii ale OS-ului și o pornește:
cea din `boot/` (prin `EFI/cyber/limine.efi`) sau cea dinainte, din `boot/vechi/` (cu Limine și configurarea ei).

**Cum alege.** Fără marcajul unei actualizări (`boot/incercare.txt`) pornește copia din `boot/` și nu scrie nimic. Cu marcaj, scrie întâi
ce pornește (`boot/pornitor.txt`), apoi pornește. O versiune care n-a ajuns să citească discul se vede la pornirea următoare:

| Marcajul | Prima pornire | Apoi, cât timp marcajul rămâne |
|---|---|---|
| `de-incercat` (pusă, nepornită) | versiunea nouă, o dată | cea veche, de 3 ori; apoi iar cea nouă |
| `in-incercare` (a pornit, neconfirmată) și `se-pune` (actualizare tăiată) | cea veche | la fel |

Dacă versiunea aleasă nu preia calculatorul în 120 de secunde (de exemplu Limine s-a oprit cu o eroare), calculatorul repornește singur.
Pornitorul nu mută și nu șterge nimic: fișierele le pune la loc nucleul vechi (`kernel/src/revenire.rs`).

**Ce nu poate.** Un nucleu care pornește și apoi îngheață sau cade înainte de a citi discul: ceasul firmware-ului nu mai există atunci. E nevoie
de o apăsare pe buton; pornirea următoare e cea veche. Pe stick nu e pus: acolo pornește tot Limine, ca până acum.

**De ce depinde.** De nimic (tabelele UEFI sunt scrise aici). Ajunge în initrd ca `/etc/pornitor.efi`; îl pune pe disc `instaleaza-os scrie`.
O actualizare înlocuiește Limine, niciodată pornitorul.

**Cum se testează.** `tools/pornitor.sh --test` (decizia, pe calculatorul gazdă); `tools/banc-actualizare.sh --kingston` (porniri adevărate, în QEMU);
scenariul `instaleaza-os`.

**Surse.** Specificația UEFI 2.10 (tabelele, evenimentele, imaginile, fișierele); `CONFIG.md` al Limine. Ideea copiilor A și B cu încercare: telefoanele.
Codul e al nostru.
