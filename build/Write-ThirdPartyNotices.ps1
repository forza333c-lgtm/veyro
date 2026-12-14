<#
Writes installer\UCUNCU-TARAF-LISANSLARI.txt: the license notices of every third-party component that ends up in the
VEYRO installer (WinDivert, the Rust crates compiled into veyro_engine.dll, the Rust standard library, the toolchain
runtime). Run it again whenever Cargo.lock or the Rust toolchain changes; build.ps1 fails if the crate list no longer
matches the file. Reads only local files (cargo registry cache, rustup docs): no network. (ASCII-only script for PS 5.1)
Usage: powershell -ExecutionPolicy Bypass -File app-rust\build\Write-ThirdPartyNotices.ps1 [-Check]
#>
param([switch]$Check)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$engine = Join-Path $root 'engine'
$out = Join-Path $root 'installer\UCUNCU-TARAF-LISANSLARI.txt'
$outStd = Join-Path $root 'installer\RUST-STANDART-KUTUPHANE-LISANSLARI.txt'
$target = 'x86_64-pc-windows-gnu'

# crates compiled into the DLL for Windows (normal dependencies only: no build tools, no test-only crates)
Push-Location $engine
try {
    $tree = cargo tree --offline -e normal --target $target -p veyro-engine --prefix none --format '{p}' 2>$null
    $meta = cargo metadata --offline --format-version 1 2>$null | ConvertFrom-Json
} finally { Pop-Location }
$crates = @($tree | ForEach-Object { ($_ -replace ' \(\*\)$', '') -replace ' \(.*\)$', '' } | Where-Object { $_ -and $_ -notlike 'veyro*' } | Sort-Object -Unique)
if ($crates.Count -eq 0) { throw 'cargo tree returned nothing' }
$list = ($crates -join "`n")

if ($Check) {
    if (-not (Test-Path $out)) { Write-Host '  missing installer\UCUNCU-TARAF-LISANSLARI.txt' -ForegroundColor Red; exit 1 }
    $text = [IO.File]::ReadAllText($out)
    $missing = @($crates | Where-Object { -not $text.Contains("== $_ ==") })
    if ($missing) { Write-Host ("  notices out of date, missing: " + ($missing -join ', ')) -ForegroundColor Red; exit 1 }
    Write-Host "  notices cover all $($crates.Count) crates"; exit 0
}

$registry = Get-ChildItem (Join-Path $env:USERPROFILE '.cargo\registry\src') -Directory | Select-Object -First 1
$nl = "`r`n"
$sb = New-Object Text.StringBuilder
function Add([string]$s) { [void]$sb.Append($s.Replace("`r`n", "`n").Replace("`n", $nl)); [void]$sb.Append($nl) }
function Rule { Add ('=' * 78) }

$mitText = @'
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
'@

Add 'VEYRO - UCUNCU TARAF LISANS BILDIRIMLERI / THIRD-PARTY NOTICES'
Rule
Add @'
VEYRO, asagidaki ucuncu taraf bilesenlerini kullanir. Her bilesen kendi lisansina
tabidir; VEYRO'nun kendi lisansi (LISANS.txt) bu bilesenlerin lisanslarini
degistirmez veya kisitlamaz.

VEYRO uses the third-party components listed below. Each component is subject to
its own license; VEYRO's own license (LISANS.txt) does not change or restrict
these licenses.

Icindekiler / Contents
  1. WinDivert 2.2.2 (WinDivert.dll, WinDivert64.sys) - LGPL-3.0 (veya GPL-2.0)
  2. veyro_engine.dll icine derlenen Rust kutuphaneleri / Rust crates
  3. Rust standart kutuphanesi / Rust standard library
  4. Derleyici calisma zamani / Toolchain runtime (MinGW-w64, libgcc)
'@
Rule
Add '1. WinDivert 2.2.2'
Rule
Add @'
Dosyalar / Files : WinDivert.dll, WinDivert64.sys (kurulum klasorunde / in the
                   installation folder). Resmi WinDivert 2.2.2 paketinden
                   degistirilmeden alinmistir / taken unmodified from the official
                   WinDivert 2.2.2 release.
Yazar / Author   : Basil (basil00) - https://reqrypt.org/windivert.html
                   "Copyright (C) Basil" (WinDivert kaynak dosyalari / source files)
Lisans / License : GNU LGPL v3 veya / or GNU GPL v2 (dual license). VEYRO, LGPL v3
                   kosullarini kullanir. Lisans metinlerinin tamami / full texts:
                   lisanslar\LICENSE-WinDivert.txt (LGPLv3, GPLv3, GPLv2).

Kaynak kodu / Source code (Corresponding Source):
  WinDivert 2.2.2 kaynak kodunun degistirilmemis kopyasi uc yerde sunulur /
  an unmodified copy of the WinDivert 2.2.2 source code is provided in three places:
  - kurulum klasorunde / in the installation folder:
    lisanslar\WinDivert-2.2.2-kaynak.zip
  - VEYRO deposunda / in the VEYRO repository:
    https://github.com/forza333c-lgtm/veyro/tree/main/third_party
  - her VEYRO surumunun indirme sayfasinda / on every VEYRO release page:
    https://github.com/forza333c-lgtm/veyro/releases
  Arsiv / archive: resmi depo / official repository https://github.com/basil00/WinDivert,
  etiket / tag v2.2.2, commit 1789526ecfb9ff5397c94f9f54c1a3dc2fb60440,
  SHA256 65ec79c9e6afa99f648a3f4d1f6db794640b40d0b65bd438770ea503ee14ecb7.

Degistirme hakkiniz / Your right to modify:
  VEYRO, WinDivert.dll dosyasini calisirken ayri bir paylasimli kutuphane olarak
  yukler ve dosyanin kendisini dogrulamaz. Kurulum klasorundeki WinDivert.dll
  dosyasini, ayni arayuzu saglayan degistirilmis bir surumle degistirebilirsiniz.
  VEYRO lisansi, bu tur degisiklikler icin tersine muhendislik ve hata ayiklamayi
  yasaklamaz.
  VEYRO loads WinDivert.dll at run time as a separate shared library and does not
  verify the file. You may replace WinDivert.dll in the installation folder with a
  modified version that provides the same interface. VEYRO's license does not
  prohibit reverse engineering for debugging such modifications.
'@
Rule
Add '2. Rust kutuphaneleri / Rust crates (veyro_engine.dll)'
Rule
Add @'
Asagidaki kutuphaneler veyro_engine.dll icine derlenmistir. Birden fazla lisans
secenegi sunan kutuphaneler icin VEYRO, MIT lisansini secer.
The crates below are compiled into veyro_engine.dll. Where a crate offers a choice
of licenses, VEYRO elects the MIT license.
'@
foreach ($c in $crates) {
    if ($c -notmatch '^(?<name>\S+) v(?<ver>\S+)$') { throw "unexpected crate line: $c" }
    $name = $Matches.name; $ver = $Matches.ver
    $pkg = $meta.packages | Where-Object { $_.name -eq $name -and $_.version -eq $ver } | Select-Object -First 1
    $dir = Join-Path $registry.FullName "$name-$ver"
    $files = @(Get-ChildItem $dir -File -ErrorAction SilentlyContinue)
    $expr = [string]$pkg.license
    $useMit = $expr -match 'MIT'
    $pick = $null
    if ($useMit) { $pick = $files | Where-Object { $_.Name -match '^LICEN[SC]E[-_]MIT(\.(md|txt))?$' } | Select-Object -First 1 }
    if (-not $pick) { $pick = $files | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING)(\.(md|txt))?$' } | Select-Object -First 1 }
    $authors = (@($pkg.authors) | ForEach-Object { $_ -replace '\s*<[^>]*>', '' }) -join ', '
    if ($pick) { $body = [IO.File]::ReadAllText($pick.FullName).Trim() } else { $body = $mitText.Trim() }
    if ($useMit -and $body -notmatch '(?im)^\s*copyright\s+(\(c\)|\u00a9|[0-9])') {
        $holder = if ($authors) { $authors } else { "the $name authors" }
        $body = "Copyright (c) $holder`n`n" + $body
    }
    Add ''
    Add "== $name v$ver =="
    Add ("Lisans / License : " + $expr + $(if ($useMit -and $expr -ne 'MIT') { '  (MIT secildi / MIT elected)' } else { '' }))
    if ($pkg.repository) { Add ("Kaynak / Source  : " + $pkg.repository) }
    if ($authors) { Add ("Yazarlar / Authors: " + $authors) }
    Add ''
    Add $body
}
Add ''
Rule
Add '3. Rust standart kutuphanesi / Rust standard library'
Rule
$rustDoc = Get-ChildItem (Join-Path $env:USERPROFILE ".rustup\toolchains") -Directory | Where-Object { $_.Name -like 'stable-*-windows-gnu' } | Select-Object -First 1
$copyHtml = Join-Path $rustDoc.FullName 'share\doc\rust\COPYRIGHT-library.html'
$rustc = (rustc --version) 2>$null
Add "Derleyici / Compiler: $rustc ($target)"
Add 'Rust standart kutuphanesi MIT veya Apache-2.0 lisanslidir (VEYRO MIT''i secer). Resmi bildirim dosyasinin'
Add '(COPYRIGHT-library) tamami: lisanslar\RUST-STANDART-KUTUPHANE-LISANSLARI.txt'
Add 'The Rust standard library is licensed under MIT or Apache-2.0 (VEYRO elects MIT). The complete official'
Add 'notice file (COPYRIGHT-library): lisanslar\RUST-STANDART-KUTUPHANE-LISANSLARI.txt'
Add ''
$html = [IO.File]::ReadAllText($copyHtml)
$text = [regex]::Replace($html, '(?s)<(script|style)[^>]*>.*?</\1>', '')
$text = [regex]::Replace($text, '<br\s*/?>|</(p|div|li|h\d|pre|tr)>', "`n")
$text = [regex]::Replace($text, '<[^>]+>', '')
$text = [Net.WebUtility]::HtmlDecode($text)
$text = (($text -split "`n") | ForEach-Object { $_.TrimEnd() }) -join "`n"
$text = [regex]::Replace($text, "\n{2,}", "`n").Trim()
$std = "Rust standart kutuphanesi - resmi bildirim dosyasi / Rust standard library - official notice file`n" + "$rustc ($target)`n`n" + $text + "`n"
[IO.File]::WriteAllText($outStd, $std.Replace("`n", "`r`n"), (New-Object Text.UTF8Encoding $true))
Add ''
Add 'MIT lisansi metni (Rust standart kutuphanesi icin secilen) / MIT license text (elected for the Rust standard library):'
Add 'Copyright (c) The Rust Project Developers'
Add ''
Add $mitText.Trim()
Add ''
Rule
Add '4. Derleyici calisma zamani / Toolchain runtime'
Rule
Add @'
veyro_engine.dll, x86_64-pc-windows-gnu hedefiyle derlenir. Bu nedenle MinGW-w64
baslangic kodu ve libgcc parcalari icerebilir:
  - libgcc: GNU GPL v3 + GCC Runtime Library Exception 3.1. Istisna, bu parcalari
    iceren programlarin dagitimina ek bir kosul getirmez.
  - MinGW-w64 calisma zamani: kamu mali (public domain) ve ZPL 2.1 / MIT turu izin
    veren lisanslar.
Calisirken disaridan yalnizca Windows'un kendi msvcrt.dll dosyasi kullanilir.

veyro_engine.dll is built for x86_64-pc-windows-gnu and may therefore contain
MinGW-w64 startup code and parts of libgcc:
  - libgcc: GNU GPL v3 with the GCC Runtime Library Exception 3.1, which places no
    additional conditions on distributing programs that contain these parts.
  - MinGW-w64 runtime: public domain and ZPL 2.1 / MIT style permissive licenses.
At run time only Windows' own msvcrt.dll is used from outside.
'@

$content = $sb.ToString()
[IO.File]::WriteAllText($out, $content, (New-Object Text.UTF8Encoding $true))
Write-Host "  wrote $outStd ($([int]($std.Length / 1KB)) KB)"
Write-Host "  wrote $out ($($crates.Count) crates, $([int]($content.Length / 1KB)) KB)"
