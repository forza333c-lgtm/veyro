<#
Builds VEYRO with the Rust engine into app-rust\artifacts\dist. The original app\ folder is only read.
Gates (any failure stops the build):
  1. Release build (engine + window, x64)   2. WinDivert 2.2.2 hashes   3. privacy scan   4. VEYRO.exe --selftest (no admin needed)
Usage: powershell -ExecutionPolicy Bypass -File app-rust\build\build.ps1 [-Version 2.5.3] [-SkipOnlineSelfTest]
(ASCII-only script for PowerShell 5.1)
#>
param([string]$Version = '2.5.3', [switch]$SkipOnlineSelfTest)
$ErrorActionPreference = 'Stop'
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'; $env:DOTNET_NOLOGO = '1'
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root 'artifacts\dist'
$work = Join-Path $env:USERPROFILE '.veyro-build'          # outside the cloud-synced folder, ASCII path
function Step($m) { Write-Host "`n== $m" -ForegroundColor Cyan }
function Die($m) { Write-Host "BUILD FAILED: $m" -ForegroundColor Red; exit 1 }

$env:CARGO_TARGET_DIR = Join-Path $work 'target-app-rust'
$home2 = $env:USERPROFILE -replace '\\', '/'
$env:RUSTFLAGS = "--remap-path-prefix=$($env:USERPROFILE)=~ --remap-path-prefix=$home2=~"   # no user name in the binary
Push-Location (Join-Path $root 'engine')
try {
    $ErrorActionPreference = 'Continue'   # cargo reports progress on stderr
    Step 'Rust engine (release)'
    cargo build --release --locked --offline -p veyro-engine -q
    if ($LASTEXITCODE -ne 0) { Die 'rust build' }
} finally { Pop-Location; $ErrorActionPreference = 'Stop' }

Step 'Window (WPF, .NET Framework 4.7.2, x64)'
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
dotnet publish (Join-Path $root 'ui\Veyro.csproj') -c Release -o $out --nologo -v q "-p:Version=$Version" "-p:BaseOutputPath=$work\ui\bin\" "-p:BaseIntermediateOutputPath=$work\ui\obj\"
if ($LASTEXITCODE -ne 0) { Die 'window build' }
Get-ChildItem $out -File | Where-Object { $_.Extension -in '.pdb', '.xml' } | Remove-Item -Force
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\veyro_engine.dll') $out
Copy-Item (Join-Path $root 'native\WinDivert.dll'), (Join-Path $root 'native\WinDivert64.sys') $out

Step 'WinDivert 2.2.2 hashes'
foreach ($line in Get-Content (Join-Path $root 'native\SHA256SUMS')) {
    if ($line -notmatch '^([0-9a-f]{64}) \*?(.+)$') { continue }
    $f = Join-Path $out $Matches[2]
    if ((Get-FileHash $f -Algorithm SHA256).Hash -ne $Matches[1].ToUpper()) { Die "hash mismatch $($Matches[2])" }
    Write-Host "  ok  $($Matches[2])"
}
# The list "Sorun kontrolü" compares the installed files with (missing or changed file = antivirus or a broken copy).
$sums = Get-ChildItem $out -File | Where-Object Name -ne 'dosyalar.txt' | Sort-Object Name | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllLines((Join-Path $out 'dosyalar.txt'), $sums)
Write-Host "  file list for the self check: $($sums.Count) files"

Step 'Third-party notices'
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'Write-ThirdPartyNotices.ps1') -Check
if ($LASTEXITCODE -ne 0) { Die 'third-party notices out of date: run build\Write-ThirdPartyNotices.ps1' }
foreach ($f in 'UCUNCU-TARAF-LISANSLARI.txt', 'RUST-STANDART-KUTUPHANE-LISANSLARI.txt') { if (-not (Test-Path (Join-Path $PSScriptRoot "..\installer\$f"))) { Die "missing installer\$f" } }
if (-not (Test-Path (Join-Path $PSScriptRoot '..\LISANS.txt'))) { Die 'missing LISANS.txt' }
# The update key compiled into VEYRO must be the PUBLIC half only (build\Sign-Update.ps1 keeps the private one outside).
$uk = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\ui\Engine\UpdateKey.cs'))
if ($uk -notmatch '<Modulus>' -or $uk -match '<(D|P|Q|DP|DQ|InverseQ)>') { Die 'ui\Engine\UpdateKey.cs must contain only the public update key' }

Step 'Privacy scan'
# Anything that could point to this computer or its owner: names, e-mail, account id, Wi-Fi names, addresses, folders.
$wifi = @(netsh wlan show profiles 2>$null) + @(netsh wlan show interfaces 2>$null) | Where-Object { $_ -match '(Profil|SSID)\s*:\s*\S' -and $_ -notmatch 'BSSID' } | ForEach-Object { ($_ -split ':', 2)[1].Trim() }
$addr = @(Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' } | ForEach-Object IPAddress) +
        @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object MacAddress | ForEach-Object { $_.MacAddress; $_.MacAddress.Replace('-', ':') })
$mail = git config user.email 2>$null
# Folder names of this computer that must never leak (cloud folder, project folders): one per line in a local file that is
# never committed, so the public sources do not name them either.
$localList = Join-Path $PSScriptRoot 'privacy-words.local.txt'
$local = if (Test-Path $localList) { @(Get-Content $localList -Encoding UTF8 | Where-Object { $_.Trim() -and -not $_.StartsWith('#') } | ForEach-Object { $_.Trim() }) } else { @() }
$needles = @($env:USERNAME, $env:COMPUTERNAME, $env:USERPROFILE, $mail, ($mail -split '@')[0], [Security.Principal.WindowsIdentity]::GetCurrent().User.Value,
              'C:\Users\', 'C:/Users/', 'Desktop\') + $wifi + $addr + $local | Where-Object { $_ -and $_.Length -ge 4 } | Select-Object -Unique
$allowed = @('https://github.com/forza333c-lgtm/veyro',  # exact public URL only (BILGI.txt), never an account name on its own
             'C:\Users\Public\Desktop\Discord.lnk', 'Desktop\Discord.lnk',    # where Discord's shortcut is looked for
             '2026 Shadow')    # the author's signature ("© 2026 Shadow"), asked for by the user; the computer name anywhere else still fails
$bad = @()
foreach ($file in @(Get-ChildItem $out -Recurse -File) + @(Get-ChildItem (Join-Path $PSScriptRoot "..\installer") -Filter *.txt -File)) {
    if ($file.Extension -in '.log', '.pdb', '.json') { $bad += "unexpected file $($file.Name)" }
    $bytes = [IO.File]::ReadAllBytes($file.FullName)
    foreach ($text in [Text.Encoding]::ASCII.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes)) {
        foreach ($w in $allowed) { $text = $text.Replace($w, '') }
        foreach ($n in $needles) {
            if ([regex]::IsMatch($text, '(?i)(?<![A-Za-z0-9])' + [regex]::Escape($n) + '(?![A-Za-z0-9])')) { $bad += "$($file.Name) contains personal data (needle #$([array]::IndexOf($needles, $n)))" }
        }
    }
}
if ($bad) { $bad | Select-Object -Unique | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }; Die 'privacy scan' }
Write-Host "  clean ($((Get-ChildItem $out -File).Count) files)"

Step 'Self-test of the built program'
$st = @('--selftest'); if ($SkipOnlineSelfTest) { $st += '--offline' }
$report = Join-Path $env:LOCALAPPDATA 'VEYRO-RS\selftest.txt'
Remove-Item $report -ErrorAction SilentlyContinue
$p = Start-Process (Join-Path $out 'VEYRO.exe') -ArgumentList $st -Wait -PassThru -WindowStyle Hidden
if (Test-Path $report) { Get-Content $report -Encoding UTF8 | ForEach-Object { "  $_" } }
if ($p.ExitCode -ne 0) { Die 'self-test' }

Step 'Result'
Get-ChildItem $out -File | ForEach-Object { '  {0,-30} {1,10:N0} bytes' -f $_.Name, $_.Length }
Write-Host "`nOK -> $out" -ForegroundColor Green
exit 0
