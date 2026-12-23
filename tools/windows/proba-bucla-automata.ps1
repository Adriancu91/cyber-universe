# P6-570: offline test of the stick / firmware-entry selection in bucla-automata.ps1.
# Runs anywhere PowerShell 7 runs (also Linux). Nothing is real: volumes, disks and the
# `bcdedit /enum firmware` text are invented; bcdedit, Restart-Computer and the disk cmdlets
# are replaced by functions, so nothing on the machine is read or changed.
# Usage: pwsh -NoProfile -File tools/windows/proba-bucla-automata.ps1   (exit 0 = all cases pass)

$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'bucla-automata.ps1'

# Load only the function definitions of the script (its param block and the final switch are not run).
$ast = [System.Management.Automation.Language.Parser]::ParseFile($script, [ref]$null, [ref]$null)
$functii = $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $false)
foreach ($f in $functii) { . ([scriptblock]::Create($f.Extent.Text)) }

# Opreste exits the process in the real script; here it throws so a case can check the message.
function Opreste([string]$text) { throw "OPRIT: $text" }
function Scrie([string]$text) { $script:jurnal += $text }
function Restart-Computer { throw 'Restart-Computer called in a test' }

# Invented machine: letter -> @{ Bus; Cyber (has boot\kernel and cyber.rw) }
$script:Masina = @{}
function Get-Volume { $script:Masina.Keys | ForEach-Object { [pscustomobject]@{ DriveLetter = $_; FileSystem = 'FAT32' } } }
function Get-Partition([string]$DriveLetter) { [pscustomobject]@{ DriveLetter = $DriveLetter } }
function Get-Disk { param([Parameter(ValueFromPipeline = $true)]$p) process { [pscustomobject]@{ BusType = $script:Masina[$p.DriveLetter].Bus } } }
function Test-Path([string]$Path) {
    $l = $Path.Substring(0, 1)
    return [bool]($script:Masina.ContainsKey($l) -and $script:Masina[$l].Cyber)
}
$script:Bcd = ''
function bcdedit { $script:Bcd -split "`n" }

$en = @'
Firmware Boot Manager
---------------------
identifier              {fwbootmgr}
displayorder            {11111111-1111-1111-1111-111111111111}
                        {22222222-2222-2222-2222-222222222222}

Windows Boot Manager
--------------------
identifier              {bootmgr}
device                  partition=C:
description             Windows Boot Manager

Firmware Application (101fffff)
-------------------------------
identifier              {11111111-1111-1111-1111-111111111111}
device                  partition=D:
description             UEFI: KINGSTON SA400S37480G

Firmware Application (101fffff)
-------------------------------
identifier              {22222222-2222-2222-2222-222222222222}
device                  partition=E:
description             UEFI: SanDisk Cruzer, Partition 1
'@

# Same machine, Windows in Romanian (bcdedit translates the field names, not the values).
$ro = $en -replace 'identifier', 'identificator' -replace 'device ', 'dispozitiv ' -replace 'description', 'descriere'

$script:rezultate = @()
function Caz([string]$nume, [scriptblock]$fa, [string]$asteptat) {
    $script:jurnal = @()
    try { $r = "$(& $fa)" } catch { $r = "$($_.Exception.Message)" }
    $ok = $r -like $asteptat
    $script:rezultate += [pscustomobject]@{ Caz = $nume; Ok = $ok }
    Write-Host ("{0}  {1}`n      primit:   {2}`n      asteptat: {3}" -f ($(if ($ok) { 'DA ' } else { 'NU ' }), $nume, $r, $asteptat))
}

# --- Gaseste-Stick ---
$script:Masina = @{ 'C' = @{ Bus = 'NVMe'; Cyber = $false }; 'D' = @{ Bus = 'SATA'; Cyber = $true }; 'E' = @{ Bus = 'USB'; Cyber = $true } }
Caz 'stick USB + Kingston cu aceleasi fisiere: alege stick-ul' { Gaseste-Stick } 'E:'
$script:Masina = @{ 'C' = @{ Bus = 'NVMe'; Cyber = $false }; 'D' = @{ Bus = 'SATA'; Cyber = $true } }
Caz 'doar Kingston, fara stick: refuz, nu scrie pe Kingston' { Gaseste-Stick } 'OPRIT: Cyber Universe e doar pe un disc intern (D:)*'
$script:Masina = @{ 'C' = @{ Bus = 'NVMe'; Cyber = $false }; 'E' = @{ Bus = 'USB'; Cyber = $true }; 'F' = @{ Bus = 'USB'; Cyber = $true } }
Caz 'doua stick-uri: refuz' { Gaseste-Stick } 'OPRIT: mai multe stick-uri*'
$script:Masina = @{ 'C' = @{ Bus = 'NVMe'; Cyber = $false }; 'E' = @{ Bus = 'USB'; Cyber = $false } }
Caz 'niciun stick Cyber: refuz' { Gaseste-Stick } 'OPRIT: nu gasesc stick-ul*'

# --- Gaseste-IntrareStick ---
$IdStick = ''
$script:Bcd = $en
Caz 'intrarea dupa partitia stick-ului (E:), nu Kingston' { Gaseste-IntrareStick 'E:' } '{22222222-2222-2222-2222-222222222222}'
$script:Bcd = $ro
Caz 'la fel cu Windows in romana' { Gaseste-IntrareStick 'E:' } '{22222222-2222-2222-2222-222222222222}'
$script:Bcd = $en
Caz 'stick-ul in alt port (F:), intrarea lui inca nevazuta: refuz' { Gaseste-IntrareStick 'F:' } 'OPRIT: nicio intrare de firmware nu e pe F:*'
$IdStick = '{11111111-1111-1111-1111-111111111111}'
Caz '-IdStick al Kingston-ului: refuzat' { Gaseste-IntrareStick 'E:' } 'OPRIT: {11111111-1111-1111-1111-111111111111} nu e o intrare de pe E:*'
$IdStick = '{99999999-9999-9999-9999-999999999999}'
Caz '-IdStick vechi (alt port): refuzat' { Gaseste-IntrareStick 'E:' } 'OPRIT: {99999999-9999-9999-9999-999999999999} nu e o intrare de pe E:*'
$IdStick = ''
$script:Bcd = $en + @'


Firmware Application (101fffff)
-------------------------------
identifier              {33333333-3333-3333-3333-333333333333}
device                  partition=E:
description             UEFI: SanDisk Cruzer, Partition 1 (2)
'@
Caz 'doua intrari pe stick, fara -IdStick: refuz' { Gaseste-IntrareStick 'E:' } 'OPRIT: mai multe intrari sunt pe E:*'
$IdStick = '{33333333-3333-3333-3333-333333333333}'
Caz 'doua intrari pe stick, -IdStick una dintre ele: aceea' { Gaseste-IntrareStick 'E:' } '{33333333-3333-3333-3333-333333333333}'
$IdStick = ''
$script:Bcd = ($en -split "`n" | Where-Object { $_ -notmatch 'partition=E:' }) -join "`n"
Caz 'intrare fara rand de disc: nu e aleasa dupa nume' { Gaseste-IntrareStick 'E:' } 'OPRIT: nicio intrare de firmware nu e pe E:*'

$picate = @($script:rezultate | Where-Object { -not $_.Ok }).Count
Write-Host ("PROBA BUCLA-AUTOMATA: {0} / {1} DA" -f ($script:rezultate.Count - $picate), $script:rezultate.Count)
if ($picate -gt 0) { exit 1 }
exit 0
