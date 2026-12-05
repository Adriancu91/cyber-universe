# tools/tuf — candidatul de placă pe laptopul TUF (P6-348, comenzile C-177 / C-181)

**Ce face:** `tools/candidat.sh` ia vârful `main` (sau `--commit`), rulează **setul de siguranță al plăcii**
(`tests/set-placa.txt` + scenariile opțiunii schimbate, din rândurile `scenariu-placa: <nume>` ale mesajului de commit)
în mai multe copii ale repo-ului deodată (implicit 6 QEMU, cel mult 2 construcții odată), apoi `verifica-rand` și
`release-files.sh`. Cu `--publica` scoate un **prerelease** `cand-NNNx` (niciodată `os-NNN`; CI-ul complet de pe GitHub
rămâne Release-ul oficial). Doar ultimii 3 candidați rămân pe GitHub.

**De ce depinde:** Ubuntu 24.04 cu pachetele din `tools/env-check.sh` + `build-essential`, KVM (`/dev/kvm` scriibil),
`flock` (util-linux), `gh` autentificat (doar pentru `--publica`). Fără parole sau chei în repo.

**Instalare (o dată, pe TUF, ca utilizatorul `adrian`):**
```
mkdir -p ~/proiecte && cd ~/proiecte && git clone https://github.com/Adriancu91/cyber-universe
mkdir -p ~/.config/systemd/user
cp cyber-universe/tools/tuf/cyber-candidat.{service,timer} ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now cyber-candidat.timer
loginctl enable-linger adrian      # ca să meargă și fără utilizator logat
```
Oprire: `systemctl --user disable --now cyber-candidat.timer`. Jurnal: `~/cyber-candidat/candidat.log`.

**Cum se testează:** `tools/candidat.sh --set <fișier cu „boot”> --locuri 2` (o probă scurtă, fără publicare) →
„CANDIDAT BUN” și `~/cyber-candidat/s1/build/release/CANDIDAT`. Setul întreg pe TUF: ~8–10 min.

**Reparațiile de mediu din raportul TUF (4 dec):** limba (`LC_ALL=C.UTF-8` în `build.sh`, `test.sh`, `candidat.sh`),
`asteapta=` în `qemutest.py` (textul se caută de la tasta trimisă înainte), testele de procesor (`-cpu qemu64` la
`fpu-fx`, `kronos-calcul-1`, `kronos-kgr-1`), construcțiile limitate (`CYBER_BUILD_LOCKS` în `test.sh`).

Sursă de inspirație: planul P6-332 și scriptul de măsurare al laboratorului TUF (descris în raport, nu copiat).
