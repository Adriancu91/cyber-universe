# P6-TUF-55 — Setările de rețea (coada #53 a laboratorului TUF)

## Scop
Din fereastra „Rețea”: adresă de la DHCP sau fixă, server DNS ales de mână, schimbarea aplicată pe loc și păstrată
la pornire (🟡: întâi „Sigur?”), plus un test de conexiune pe pași care spune ce nu merge.

## Pași
1. Nucleu (`net/mod.rs`): `Mode` = DHCP (cu DNS ales opțional) sau adresă fixă; `set_mode` aplică imediat;
   firul DHCP așteaptă cât e adresă fixă și o ia de la capăt când DHCP revine; `apply_lease` folosește o închiriere
   doar cu DHCP pornit (și cu DNS-ul ales). Alt server DNS → răspunsurile ținute minte se uită.
2. Apelul `SYS_NET_MODE` (53): citire pentru orice program cu rețea; schimbare doar pentru programele sistemului (nu
   pentru aplicațiile instalate). Nucleul verifică masca, adresa și ruta (aceeași rețea).
3. La pornire (`apply_settings`): cheile `retea`, `retea_ip`, `retea_masca`, `retea_ruta`, `retea_dns`; o setare fixă
   incompletă e ignorată (rămâne DHCP).
4. Fereastra `network` (Rețea): starea, ping, alegerea modului, câmpurile, „Aplică” (de două ori), „Test conexiune”:
   placă și adresă → ruta (ping) → DNS (github.com) → internet (TCP 443).

## Fișiere
`kernel/src/net/{mod.rs,dhcp.rs,dns.rs}`, `kernel/src/syscall/{mod.rs,net.rs}`, `kernel/src/proc/rights.rs`,
`kernel/src/main.rs`, `user/src/net.rs`, `user/src/lib.rs`, `user/src/bin/network.rs`, `boot/initrd/ajutor/retea.txt`.

## Test
Scenariul `retea-setari`: adresa fixă 10.0.2.50 din fereastră (fără al doilea Enter nu se aplică), folosită de nucleu
și scrisă în setări; testul de conexiune (placă, ruta răspunde, DNS); DHCP din nou cu un DNS greșit (pasul DNS
„nu a răspuns”); înapoi la DHCP din fereastră, cu DNS-ul routerului; citirea cheilor la pornire. `appnet`, `dns`,
`tcp`, `web` trec neschimbate.

## Riscuri
- O adresă fixă greșită taie rețeaua: „Test conexiune” arată pasul care cade; DHCP se poate alege oricând înapoi.
- Conexiunile deschise la schimbarea adresei se pot rupe (se spune la „Sigur?”).

## Surse
RFC 2131/2132 (DHCP), RFC 1035 (DNS), deja folosite în nucleu; ideea panourilor de rețea din sistemele de birou
(câmpurile și verificarea pe pași). Fără cod străin.
