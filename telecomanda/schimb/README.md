# schimb — textul copiat și fișierele, partea OS-ului (T4)

**Ce face:** `Exchange` citește rândurile din `../PROTOCOL.md` §10 și scrie răspunsurile. Ce are nevoie de la OS (memoria de copiere, un singur dosar) cere prin trăsătura `Store`.
**De ce depinde:** de nimic. `no_std + alloc`, fără `unsafe`. Suma o socotește singură.
**Memoria:** o bucată (cel mult 4 KB) sau un text (cel mult 256 KB, sau cât spune `clipboard_limit`). Fișierul nu stă niciodată întreg în memorie.

**Cum se folosește în OS:**
- la fiecare rând, doar în `MOD control`: `Exchange::knows(cuvânt)`, apoi `row(rând, &mut store, &mut răspunsuri)`; `Err` → `TXT REFUZAT: rand gresit`;
- între două cadre: `if ready() { next(&mut store) }`, câte o bucată;
- la ieșirea din control și la orice capăt al sesiunii: `release(&mut store)`;
- când un program din OS copiază ceva (nu când scrie `set_clipboard`): mesajul `COP `, doar în control.

**Ce garantează lui `Store`:** numele sunt deja verificate (un nume, niciodată o cale); un singur fișier deschis la scris și unul la citit; fiecare `create` se încheie cu `keep` sau `discard`, iar fiecare `open` reușit cu `close`; `keep` primește un nume liber.
**Ce rămâne al OS-ului:** la pornire, să șteargă un fișier început care a rămas după o pană de curent.

**Cum se verifică:** `cargo test --release` (8 probe, una cu 1 milion de rânduri stricate); fără sistem: `cargo build --release --target x86_64-unknown-none`. Un `Store` întreg, pentru probă: `../simulator/src/dosar.rs`.
