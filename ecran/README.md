# ecran — plăcile ecranului la distanță (C-189, P6-399 pasul 1)

**Ce face:** taie ecranul (pixeli BGRA pe 32 de biți, cum îi ține nucleul) în plăci de 64×64, ține minte o sumă pentru fiecare
placă trimisă și, la cadrul următor, alege doar plăcile schimbate. Mesajul de cadru (`Frame::encode` / `Frame::decode`) e
formatul nostru: număr de cadru, mărimea ecranului, apoi fiecare placă (poziție + pixeli). Partea de cealaltă parte
(`Screen::apply`) reface ecranul din plăci.

**De ce depinde:** de nimic (`no_std` + `alloc`), ca să-l poată folosi nucleul (serviciul `telecomanda`, pasul 2) și să se
testeze pe gazdă.

**Cum se testează:** `cd ecran && cargo test --release` — 200 de perechi de ecrane aleatoare: ecranul refăcut din plăci e identic
cu al doilea, iar plăcile neschimbate nu se trimit; mesaje stricate sunt refuzate.

**Sursa ideii:** împărțirea în dreptunghiuri seamănă cu RFB (RFC 6143), dar protocolul și codul sunt ale noastre (clean-room,
fără cod copiat). La pasul 2 s-a adăugat forma comprimată `CEC2` (`Frame::encode_packed`): fiecare placă e trimisă fie
brută, fie ca serii de aceeași culoare — care e mai mică; `screen_hash` / `Screen::hash` = suma întregului ecran, ca ambele părți să
verifice că copia e exactă. Serviciul care o folosește: `kernel/src/net/telecomanda.rs`.
