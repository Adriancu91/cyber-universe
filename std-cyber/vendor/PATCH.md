# std-cyber/vendor — cutii de pe crates.io cu o schimbare pentru Cyber Universe OS

Cu `std`-ul adevărat (P6-TUF-89), aproape toate cutiile merg neschimbate. Aici stau doar cele care aleg singure
sistemul după nume și nu știu de `target_os = "cyber"`. Fiecare e copia întreagă a versiunii de pe crates.io, cu
licențele ei neatinse, plus schimbarea de mai jos. Programele o iau prin `[patch.crates-io]`.

## stacker 0.1.25 (MIT / Apache-2.0) — pentru `typst` (`pdf-std`)
- **Ce face:** mărește stiva când o funcție recursivă se apropie de capăt (`typst-eval`).
- **De ce nu merge neschimbată:** pe orice sistem în afară de wasm, Hermit și Motor OS ia stiva nouă cu `libc::mmap`
  și pune o pagină de pază cu `mprotect`; `libc` nu are aceste funcții pentru noi.
- **Schimbarea (2 rânduri, `src/lib.rs`):** `target_os = "cyber"` adăugat în lista lui Hermit / Motor OS. Stiva nouă
  vine atunci din alocatorul obișnuit (`std::alloc`), fără pagină de pază: ramura pe care cutia o are deja.
- **La o versiune nouă:** se copiază versiunea nouă și se adaugă din nou același nume în aceeași listă.
