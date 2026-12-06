# P6-TUF-56 — Ecranul de blocare (coada #54 a laboratorului TUF)

## Scop
Ecranul se blochează la cerere sau singur după un timp fără folosire și se deblochează doar cu parola seifului (#26).
Cât e blocat, nicio fereastră nu se vede și niciuna nu primește taste sau clicuri; programele merg mai departe.

## Pași
1. Serverul de ferestre (`kernel/src/ui/server.rs`): starea `Lock` — desenul ecranului blocat în locul ferestrelor
   (și în capturi), tastele merg doar în câmpul de parolă (cu steluțe), mouse-ul nu ajunge la ferestre.
2. `kernel/src/ui/mod.rs`: `lock_screen` (cere un seif; închide seiful), verificarea parolei în firul de intrare,
   în afara lacătului serverului (Argon2id ~1 s) prin `seif::open`; după 3 greșeli așteptare 30 s, apoi dublă.
   Blocarea automată după `IDLE_LOCK_MS` fără tastă sau mișcare de mouse.
3. `SYS_LOCK` (54): blochează acum, starea, minutele de inactivitate. Deblocarea nu are apel: doar de la tastatură.
4. La pornire: cheia `blocare_dupa` (minute). Setări > Sistem > „Blocare automată”; programul `blocare`
   (`blocare`, `blocare dupa <minute>`), în lansator și în meniul Start; pagina de ajutor.

## Fișiere
`kernel/src/ui/{server.rs,mod.rs}`, `kernel/src/syscall/mod.rs`, `kernel/src/main.rs`, `user/src/lib.rs`,
`user/src/bin/{blocare.rs,settings.rs,lansator.rs}`, `boot/initrd/ajutor/blocare.txt`.

## Test
Scenariul `blocare`: fără seif nu se blochează; cu seif `blocare` blochează și închide seiful; captura unei ferestre e
refuzată; parola greșită lasă blocat, cea bună deblochează și deschide seiful; blocare singură după 2 s (în test);
după 3 parole greșite nici parola bună nu merge până trec 30 s. `setari`, `seif`, `lansator`, `ajutor`, `f1` trec.

## Riscuri
- Parola uitată: ecranul rămâne blocat (programele merg). Repornirea scoate blocarea; seiful rămâne închis.
- Ceasul de pe ecranul blocat folosește fusul orar citit în momentul blocării.

## Surse
Ideea ecranelor de blocare din sistemele de birou; seiful nostru (P6-TUF-28) pentru parolă. Fără cod străin.
