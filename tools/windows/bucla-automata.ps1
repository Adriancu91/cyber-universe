<#
  Bucla automata Cyber Universe (P6-41, comanda C-53) - scriptul pentru Windows de pe workstation.

  Ce face (pe scurt, pentru Adrian):
    .\bucla-automata.ps1 pregateste   -> pune versiunea noua a sistemului pe stick (pastreaza kronos\, firmware\, cyber.rw),
                                         scrie lista de teste auto\teste.txt, cere o singura pornire de pe stick, reporneste.
    .\bucla-automata.ps1 citeste      -> dupa revenirea in Windows: ia rapoartele auto\raport-*.txt de pe stick si le pune
                                         intr-un dosar, gata de trimis in hub (rezultate\).
    .\bucla-automata.ps1 inapoi       -> (P6-461, PLAN-OS 3.3) daca OS-ul a plecat in Windows pentru o fereastra (rand
                                         `windows` din coada hub-ului), la capatul ferestrei, DOAR daca Kronos nu ruleaza,
                                         pune Cyber Universe la loc pe stick si reporneste o data in el. Facut pentru o
                                         sarcina programata la 10 minute (docs/BUCLA_AUTOMATA.md); fara cerere nu face nimic.

  Reguli (DECIZII 1 nov 19:45):
    - lista de teste DOAR citeste; sistemul refuza singur orice scriere in placa video in modul automat;
    - doar ziua (implicit 08:00-22:00), nu in noptile de antrenare Kronos;
    - dreptul de administrator e cerut doar pentru "porneste o data de pe stick" (bcdedit) si repornire;
    - scriptul nu contine si nu cere parole, chei sau tokenuri.

  Exemple:
    .\bucla-automata.ps1 pregateste -DosarRelease C:\cyber\os-213
    .\bucla-automata.ps1 pregateste -DosarRelease C:\cyber\os-213 -Teste C:\cyber\teste.txt -FaraRepornire
    .\bucla-automata.ps1 citeste
    .\bucla-automata.ps1 pregateste -DosarRelease C:\cyber\os-307 -TestPlaca      (P6-96, C-143: testul pe placa, doar cu cheile)
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('pregateste', 'citeste', 'inapoi')]
    [string]$Actiune,

    # Dosarul cu fisierele Release-ului (descarcate de pe GitHub -> Releases): BOOTX64.EFI, kernel, initrd.tar,
    # limine.conf, limine-uefi-cd.bin, VERSIUNE, SHA256SUMS. Gol = se pastreaza sistemul de pe stick.
    [string]$DosarRelease = '',

    # Lista de teste (un rand = o comanda). Gol = lista implicita de mai jos.
    [string]$Teste = '',

    # Identificatorul de firmware al stick-ului ({...}), doar daca mai multe intrari din `bcdedit /enum firmware` sunt pe stick.
    [string]$IdStick = '',

    # Unde pune `citeste` rapoartele.
    [string]$DosarIesire = (Join-Path $HOME 'cyber-bucla\rapoarte'),

    # Nu reporneste (doar pregateste stick-ul si pornirea o data).
    [switch]$FaraRepornire,

    # Ruleaza si in afara orelor 08:00-22:00 (doar daca Adrian a spus ca nu e antrenare in noaptea asta).
    [switch]$SiNoaptea,

    # P6-461: `inapoi` fara sa astepte capatul ferestrei (tot nu reporneste cat ruleaza Kronos).
    [switch]$Acum,

    # P6-96 (C-143): lista = testul pe placa (`test-placa`: gpu recupereaza, lantul cu I9 c135, #513 daca e pe stick, jurnalul in hub).
    # Sistemul il ruleaza DOAR cu cheile lui Adrian (hub\permite-test-placa pe stick + "ciclu-test activat" in DECIZII.md din hub).
    [switch]$TestPlaca
)

$ErrorActionPreference = 'Stop'

# Lista implicita: doar citiri (viteza Kronos, citiri din placa video, raportul).
$ListaImplicita = @'
# lista bucla automata (doar citire); un rand = o comanda; # = comentariu
ceas 15
hw
lspci
gpu identifica
gpu gfw
gpu vbios
gpu fwsec
gpu firmware
gpu pregatire-i6
gpu tur
cpu porneste
run kronos --control
run kronos --profil --fara-ecran --n 64 Buna ziua
raport
'@

# P6-96 (C-143): lista testului pe placa; ceasul de siguranta 40 de minute (lantul + #513 + trimiterea).
$ListaTestPlaca = @'
# test pe placa (P6-96, C-143) - doar cu cheile lui Adrian; un rand = o comanda
ceas 40
test-placa
'@

function Scrie([string]$text) { Write-Host "[bucla] $text" }
function Opreste([string]$text) { Write-Host "[bucla] OPRIT: $text" -ForegroundColor Red; exit 1 }

# Stick-ul Cyber Universe: un volum FAT32 cu boot\kernel si cyber.rw in radacina, pe un disc USB. Trebuie sa fie exact unul.
# P6-570: de cand OS-ul e si pe discul Kingston, partitia lui are aceleasi fisiere; un disc intern nu e niciodata stick-ul.
function Gaseste-Stick {
    $toate = @(Get-Volume | Where-Object {
        $_.DriveLetter -and $_.FileSystem -eq 'FAT32' -and
        (Test-Path "$($_.DriveLetter):\boot\kernel") -and (Test-Path "$($_.DriveLetter):\cyber.rw")
    })
    $gasite = @($toate | Where-Object { "$((Get-Partition -DriveLetter $_.DriveLetter | Get-Disk).BusType)" -eq 'USB' })
    if ($gasite.Count -eq 0 -and $toate.Count -gt 0) {
        Opreste ('Cyber Universe e doar pe un disc intern (' + (($toate | ForEach-Object { "$($_.DriveLetter):" }) -join ', ') + '), nu pe un stick USB. E bagat stick-ul?')
    }
    if ($gasite.Count -eq 0) { Opreste 'nu gasesc stick-ul Cyber Universe (FAT32 cu boot\kernel si cyber.rw). E bagat?' }
    if ($gasite.Count -gt 1) { Opreste ('mai multe stick-uri Cyber Universe: ' + (($gasite | ForEach-Object { "$($_.DriveLetter):" }) -join ', ') + '; lasa unul singur') }
    return "$($gasite[0].DriveLetter):"
}

function Este-Administrator {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

# Verifica sumele SHA-256 din SHA256SUMS pentru fisierele pe care le copiem.
function Verifica-Release([string]$dosar, [string[]]$fisiere) {
    $sume = Join-Path $dosar 'SHA256SUMS'
    if (-not (Test-Path $sume)) { Opreste "lipseste $sume (descarca tot Release-ul)" }
    $asteptat = @{}
    foreach ($rand in Get-Content $sume) {
        $parti = $rand -split '\s+', 2
        if ($parti.Count -eq 2) { $asteptat[$parti[1].Trim().TrimStart('*')] = $parti[0].ToLower() }
    }
    foreach ($f in $fisiere) {
        $cale = Join-Path $dosar $f
        if (-not (Test-Path $cale)) { Opreste "lipseste $cale" }
        if (-not $asteptat.ContainsKey($f)) { Opreste "$f nu e in SHA256SUMS" }
        $suma = (Get-FileHash -Algorithm SHA256 $cale).Hash.ToLower()
        if ($suma -ne $asteptat[$f]) { Opreste "suma SHA-256 gresita la $f (fisier stricat sau din alta versiune)" }
    }
    Scrie "Release verificat: $($fisiere.Count) fisiere, sumele SHA-256 bune"
}

function Copiaza-Release([string]$dosar, [string]$stick) {
    # Varianta B din docs/USB.md: fisierele in dosarele lor; restul stick-ului (kronos\, firmware\, raport\, cyber.rw) ramane.
    $harta = [ordered]@{
        'BOOTX64.EFI'        = 'EFI\BOOT\BOOTX64.EFI'
        'kernel'             = 'boot\kernel'
        'initrd.tar'         = 'boot\initrd.tar'
        'limine.conf'        = 'boot\limine\limine.conf'
        'limine-uefi-cd.bin' = 'boot\limine\limine-uefi-cd.bin'
        'VERSIUNE'           = 'VERSIUNE'
    }
    Verifica-Release $dosar @($harta.Keys)
    foreach ($f in $harta.Keys) {
        $tinta = Join-Path $stick $harta[$f]
        New-Item -ItemType Directory -Force -Path (Split-Path $tinta) | Out-Null
        Copy-Item -Force (Join-Path $dosar $f) $tinta
    }
    if (-not (Test-Path "$stick\cyber.rw") -and (Test-Path (Join-Path $dosar 'cyber.rw'))) {
        Copy-Item (Join-Path $dosar 'cyber.rw') "$stick\cyber.rw"
    }
    $versiune = (Get-Content "$stick\VERSIUNE" -TotalCount 1)
    Scrie "sistemul nou e pe stick ($versiune); kronos\, firmware\ si cyber.rw au ramas neatinse"
}

# Intrarile de firmware din textul lui `bcdedit /enum firmware`: identificatorul, discul (`partition=D:`) si textul lor.
# bcdedit vorbeste limba Windows-ului (identifier/identificator, device/dispozitiv): cautam doar forma valorilor.
function Citeste-IntrariFirmware([string]$text) {
    foreach ($b in (($text -replace "`r", '') -split "`n\s*`n")) {
        $id = [regex]::Match($b, '\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}').Value
        $primul = [regex]::Match($b, '\{[^}]+\}').Value
        if (-not $id -or $primul -ne $id) { continue }   # blocul {fwbootmgr} incepe cu {fwbootmgr}, nu cu un GUID
        $disc = [regex]::Match($b, '(?im)\spartition=(\S+)\s*$').Groups[1].Value
        $desc = (($b -split "`n") | Where-Object { $_ -match 'USB|UEFI|Removable|Cyber|Boot Manager' } | Select-Object -Last 1)
        [pscustomobject]@{ Id = $id; Disc = $disc; Descriere = "$desc".Trim() }
    }
}

# Intrarea de firmware a stick-ului, pentru `bootsequence` (pornire o singura data).
# P6-570: se alege dupa PARTITIA stick-ului gasit, nu dupa nume (numele se potriveste si cu discul Kingston) si nu dupa un
# identificator tinut minte (BIOS-ul il schimba cand stick-ul se muta in alt port). Daca nu e exact una, nu porneste nimic.
function Gaseste-IntrareStick([string]$stick) {
    $toate = @(Citeste-IntrariFirmware ((& bcdedit /enum firmware) -join "`n"))
    $bune = @($toate | Where-Object { $_.Disc -eq $stick })
    if ($IdStick) { $bune = @($bune | Where-Object { $_.Id -eq $IdStick }) }
    if ($bune.Count -ne 1) {
        Scrie "intrarile de firmware gasite (bcdedit /enum firmware); stick-ul e $stick"
        $toate | ForEach-Object { Scrie "  $($_.Id)  disc: $(if ($_.Disc) { $_.Disc } else { 'necunoscut' })  $($_.Descriere)" }
        if ($IdStick) { Opreste "$IdStick nu e o intrare de pe $stick; nu pornesc alt disc in loc" }
        if ($bune.Count -eq 0) { Opreste "nicio intrare de firmware nu e pe $stick; nu pornesc alt disc in loc (scoate si baga stick-ul, reporneste, incearca din nou)" }
        Opreste "mai multe intrari sunt pe $stick; ruleaza din nou cu -IdStick {...}, una dintre ele"
    }
    Scrie "intrarea stick-ului: $($bune[0].Id) (pe $stick; $($bune[0].Descriere))"
    return $bune[0].Id
}

function Pregateste {
    $ora = (Get-Date).Hour
    if (-not $SiNoaptea -and ($ora -lt 8 -or $ora -ge 22)) { Opreste "e $((Get-Date).ToString('HH:mm')): bucla ruleaza doar ziua (08:00-22:00), nu in noptile de antrenare" }
    if (-not (Este-Administrator)) { Opreste 'trebuie pornit ca administrator (doar pentru pornirea o data de pe stick si repornire)' }

    $stick = Gaseste-Stick
    Scrie "stick-ul: $stick"
    if ($DosarRelease) { Copiaza-Release $DosarRelease $stick } else { Scrie 'fara -DosarRelease: sistemul de pe stick ramane cel de acum' }

    $auto = Join-Path $stick 'auto'
    New-Item -ItemType Directory -Force -Path $auto | Out-Null
    # Un marcaj ramas de la o rulare intrerupta ar face sistemul sa trateze lista noua ca intrerupta: il mutam deoparte.
    $marcaj = Join-Path $auto 'in-lucru.txt'
    if (Test-Path $marcaj) {
        $vechi = "in-lucru-vechi-$((Get-Date).ToString('yyyyMMdd-HHmm')).txt"
        Rename-Item $marcaj $vechi
        Scrie "ATENTIE: rularea trecuta n-a terminat (marcajul mutat in auto\$vechi); vezi raportul ei cu: bucla-automata.ps1 citeste"
    }
    if (Test-Path (Join-Path $auto 'teste.txt')) { Scrie 'ATENTIE: o lista veche nerulata (auto\teste.txt) se inlocuieste' }

    if ($TestPlaca -and $Teste) { Opreste '-TestPlaca si -Teste nu merg impreuna' }
    if ($TestPlaca -and -not (Test-Path (Join-Path $stick 'hub\permite-test-placa'))) {
        Opreste 'lipseste hub\permite-test-placa pe stick: fara cheia lui Adrian testul pe placa ar fi refuzat'
    }
    $lista = if ($TestPlaca) { $ListaTestPlaca } elseif ($Teste) { Get-Content -Raw $Teste } else { $ListaImplicita }
    foreach ($rand in ($lista -split "`r?`n")) {
        $r = ($rand -split '#')[0].Trim()
        if ($r -match '--scrie' -or $r -match '^gpu\s+i6\b' -or $r -match '^gpu\s+lant\b' -or $r -match '^reboot\b') { Opreste "lista are o comanda care nu e voie in modul automat: $r" }
    }
    # ASCII cu sfarsit de rand LF: sistemul citeste textul simplu.
    [IO.File]::WriteAllText((Join-Path $auto 'teste.txt'), ($lista -replace "`r`n", "`n"), [Text.Encoding]::ASCII)
    Scrie "lista scrisa: $auto\teste.txt"

    $id = Gaseste-IntrareStick $stick
    & bcdedit /set '{fwbootmgr}' bootsequence $id | Out-Host
    if ($LASTEXITCODE -ne 0) { Opreste 'bcdedit nu a putut seta pornirea o data de pe stick' }
    Scrie 'pornirea urmatoare: o singura data de pe stick; dupa ea, calculatorul revine singur in Windows'

    if ($FaraRepornire) { Scrie 'fara repornire (-FaraRepornire): reporneste cand vrei'; return }
    Scrie 'repornesc in 15 secunde (Ctrl+C ca sa opresti)'
    Start-Sleep -Seconds 15
    Restart-Computer -Force
}

function Citeste {
    $stick = Gaseste-Stick
    $auto = Join-Path $stick 'auto'
    if (-not (Test-Path $auto)) { Opreste "pe stick nu exista dosarul auto\ (nicio rulare)" }
    New-Item -ItemType Directory -Force -Path $DosarIesire | Out-Null
    $citite = Join-Path $DosarIesire 'citite.txt'
    $deja = @(); if (Test-Path $citite) { $deja = @(Get-Content $citite) }
    $noi = @(Get-ChildItem $auto -Filter 'raport-*.txt' | Where-Object { $deja -notcontains $_.Name } | Sort-Object Name)
    if ($noi.Count -eq 0) { Scrie 'niciun raport nou pe stick'; return }
    foreach ($r in $noi) {
        # Numele pentru hub: AAAA-LL-ZZ_HHMM_cyber-universe_auto.txt (din numele raportului: raport-AAAALLZZ-HHMM.txt).
        $m = [regex]::Match($r.Name, 'raport-(\d{4})(\d{2})(\d{2})-(\d{4})')
        $nume = if ($m.Success) { "$($m.Groups[1].Value)-$($m.Groups[2].Value)-$($m.Groups[3].Value)_$($m.Groups[4].Value)_cyber-universe_auto.txt" } else { "cyber-universe_auto_$($r.Name)" }
        Copy-Item $r.FullName (Join-Path $DosarIesire $nume)
        $rezultat = Select-String -Path $r.FullName -Pattern '^REZULTAT:|== INTRERUPT ==' | Select-Object -Last 1
        $text = if ($rezultat) { $rezultat.Line } else { 'fara REZULTAT (rularea nu a terminat?)' }
        Scrie "$nume  ->  $text"
        Add-Content $citite $r.Name
    }
    Scrie "rapoartele sunt in $DosarIesire (de pus in hub, la rezultate\)"
}

# P6-461 (PLAN-OS 3.3): intoarcerea din fereastra Windows ceruta de OS.
# Pe stick: boot\windows-o-data.txt (scris de OS: `Q-<nr>` si `minute: <N>`); scriptul scrie boot\windows-intrat.txt (ora
# intrarii in Windows, la prima rulare) si, la intoarcere, boot\windows-intors.txt (OS-ul il citeste si scrie GATA in hub).
function Kronos-Ruleaza {
    $p = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
        $_.CommandLine -and $_.CommandLine -match '(-m\s+kronos\b)|(\\kronos\\)|(/kronos/)'
    })
    return $p.Count -gt 0
}

function Inapoi {
    $stick = Gaseste-Stick
    $cerere = Join-Path $stick 'boot\windows-o-data.txt'
    if (-not (Test-Path $cerere)) { Scrie 'nicio fereastra Windows ceruta de OS (boot\windows-o-data.txt lipseste): nimic de facut'; return }
    $randuri = @(Get-Content $cerere)
    $rand = ($randuri | Select-Object -First 1).Trim()
    $m = [regex]::Match(($randuri -join "`n"), 'minute:\s*(\d+)')
    if ($rand -notmatch '^Q-\d+$' -or -not $m.Success) { Opreste "boot\windows-o-data.txt are alta forma (astept `Q-<nr>` si `minute: <N>`)" }
    $minute = [int]$m.Groups[1].Value

    $intrat = Join-Path $stick 'boot\windows-intrat.txt'
    if (-not (Test-Path $intrat)) {
        [IO.File]::WriteAllText($intrat, (Get-Date).ToString('yyyy-MM-dd HH:mm') + "`n", [Text.Encoding]::ASCII)
    }
    $start = [datetime]::ParseExact((Get-Content $intrat | Select-Object -First 1).Trim(), 'yyyy-MM-dd HH:mm', $null)
    $capat = $start.AddMinutes($minute)
    if (-not $Acum -and (Get-Date) -lt $capat) {
        Scrie "$rand`: fereastra Windows pana la $($capat.ToString('HH:mm')) ($minute min de la $($start.ToString('HH:mm'))); nimic de facut acum"
        return
    }
    if (Kronos-Ruleaza) { Scrie "$rand`: fereastra s-a terminat, dar Kronos ruleaza: nu repornesc (incerc la rularea urmatoare)"; return }
    if (-not (Este-Administrator)) { Opreste 'trebuie pornit ca administrator (pornirea o data de pe stick si repornirea)' }
    $id = Gaseste-IntrareStick $stick

    # limine.conf: fara `default_entry:`, Limine porneste prima intrare = Cyber Universe. Scris alaturi, citit inapoi, apoi mutat.
    $conf = Join-Path $stick 'boot\limine\limine.conf'
    $text = [IO.File]::ReadAllText($conf)
    $nou = (($text -split "`n") | Where-Object { $_ -notmatch '^\s*default_entry:' }) -join "`n"
    if ($nou -ne $text) {
        [IO.File]::WriteAllText("$conf.nou", $nou, [Text.Encoding]::ASCII)
        if ([IO.File]::ReadAllText("$conf.nou") -ne $nou) { Opreste 'limine.conf.nou: ce am citit inapoi nu e ce am scris; nimic schimbat' }
        Move-Item -Force "$conf.nou" $conf
    }
    $acum = (Get-Date).ToString('yyyy-MM-dd HH:mm')
    [IO.File]::WriteAllText((Join-Path $stick 'boot\windows-intors.txt'), "$rand - intrat $($start.ToString('yyyy-MM-dd HH:mm')) - intors $acum (ora Windows)`n", [Text.Encoding]::ASCII)
    Move-Item -Force $cerere (Join-Path $stick 'boot\windows-o-data-folosit.txt')
    Move-Item -Force $intrat (Join-Path $stick 'boot\windows-intrat-folosit.txt')

    & bcdedit /set '{fwbootmgr}' bootsequence $id | Out-Host
    if ($LASTEXITCODE -ne 0) { Opreste 'bcdedit nu a putut seta pornirea o data de pe stick (stick-ul are deja Cyber Universe implicit)' }
    Scrie "$rand`: intorc in Cyber Universe (pornirea urmatoare: o data de pe stick)"
    if ($FaraRepornire) { Scrie 'fara repornire (-FaraRepornire): reporneste cand vrei'; return }
    Scrie 'repornesc in 15 secunde (Ctrl+C ca sa opresti)'
    Start-Sleep -Seconds 15
    Restart-Computer -Force
}

switch ($Actiune) {
    'pregateste' { Pregateste }
    'citeste' { Citeste }
    'inapoi' { Inapoi }
}
