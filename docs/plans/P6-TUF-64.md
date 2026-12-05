# P6-TUF-64 — Sarcinile planificate (coada #62 a laboratorului TUF)

## Scop
Ce rulează singur la o oră fixă, într-o listă pe care Adrian o vede și o schimbă din fereastră sau din terminal.
Orice schimbare întreabă întâi „Sigur?” (🟡). Copiile automate ale sistemului (la câteva ore, P6-TUF-41) rămân în
Setări > Pornire; lista le arată ca „sistem”, fără să le schimbe.

## Pași
1. `user/src/planificare.rs`: regulile, comune pentru nucleu (prin `#[path]`) și fereastră, doar text și calcule de timp:
   - când: `zilnic HH:MM`, o zi a săptămânii (`luni` … `duminica`) cu `HH:MM`, `la N ore` (1–168, de la ultima rulare);
   - ce face, doar trei lucruri: `copii` (o copie de rezervă), `amintire <text>` (cel mult 80 de litere),
     `porneste <program>` (un program al OS-ului din /bin; `desktop`, `blocare`, `prima-pornire`, `lansator`, `terminal`,
     `seif` și aplicațiile instalate sunt refuzate). Nicio comandă oarecare din shell;
   - rândul: `nume | cand | ce face | pornit|oprit`, cel mult 32 de sarcini, nume unice;
   - ultima oră planificată de dinainte de acum, „e timpul?”, următoarea rulare, data scrisă `AAAA-LL-ZZ HH:MM`.
2. `kernel/src/planificate.rs`: lista `<config>/planificate.txt` (stick, altfel discul de test), ultima rulare a fiecărei
   sarcini în `planificate.stare`. Un fir de sistem se uită la 30 de secunde (prima dată după un minut). O sarcină văzută
   prima dată începe să numere de atunci (nu rulează în clipa în care e adăugată); una ratată cât calculatorul era oprit
   rulează o singură dată, la prima ocazie. Ora: ceasul calculatorului + `fus_orar` (ca pe bară).
   Shell: `planificate [lista]`, `adauga <nume> <cand> <ce face>`, `sterge|opreste|porneste <nume>` (fiecare cere
   `planificate confirma` sau `renunta`), `ruleaza <nume>` (acum). Fișierele se scriu întâi ca `.nou`, apoi îl înlocuiesc
   pe cel vechi.
3. Amintirea: nucleul scrie `<stick>/amintire.txt` (text, dată, sarcină); desktopul o arată pe bară, după anunțurile de
   cădere și refuz, până la un clic (care o șterge).
4. `user/src/bin/planificate.rs`: fereastra cu lista (când, ce face, următoarea rulare, ultimul rezultat), Ctrl+N =
   formular (nume, când, ce face, verificate cu aceleași reguli), Spațiu = pornește / oprește, Del = șterge; fiecare
   schimbare „Sigur? Enter = da, Esc = nu”.
5. Lansator: „Sarcini planificate”; ajutor `planificate.txt`; comanda în `help`.

## Fișiere
`user/src/planificare.rs`, `user/src/bin/{planificate.rs,desktop.rs,lansator.rs}`, `kernel/src/planificate.rs`,
`kernel/src/{main.rs,shell/mod.rs,shell/copii.rs,ui/mod.rs}`, `kernel/Cargo.toml`, `boot/initrd/ajutor/planificate.txt`,
`tests/scenarios.txt`, `tests/screens/planificate.png`.

## Test
- Pe TUF, nativ, regulile: date, zilnic / săptămânal / la N ore, rânduri greșite, și „ultima oră planificată” față de
  o căutare directă pe 2000 de momente × 7 zile × 3 ore.
- Scenariul QEMU `planificate`: regulile (sâmbătă 2026-12-05), shell-ul cu „Sigur?” (nimic scris înainte de `confirma`,
  `porneste desktop` refuzat, `renunta`), rularea la oră fixă (nimic imediat după adăugare; ca adăugate acum două zile:
  amintirea scrisă și `hello` pornit, o singură dată), fereastra (Spațiu + Enter oprește, sarcina nouă `copie-seara |
  vineri 20:30 | copii`, Del + Esc nu șterge; captura `planificate.png`), apoi desktopul arată amintirea pe bară.
  Trec și `desktop`, `repornire`, `lansator`, `ajutor`, `servicii`, `copii`, `f1`.

## Riscuri
- Ceasul calculatorului greșit = ore greșite (același ceas ca pe bară; fusul orar din Setări).
- `porneste <program>` fără desktop nu deschide nimic (rezultatul arată eroarea).
- Fereastra și nucleul scriu amândouă `planificate.stare`; o scriere în aceeași clipă poate pierde o „ultima dată”
  (cel mult o rulare repetată sau amânată cu 30 de secunde).

## Surse
Ideea programatorului de sarcini al sistemelor de birou (o oră, o repetare, o acțiune, pornit / oprit). Cod scris de la
zero; calculul zilelor din calendar după formulele publice „days from civil” (H. Hinnant, descriere).
