<#
build.ps1 (all gates), then Inno Setup. Output: app-rust\artifacts\installer\VEYRO-Kurulum-<version>.exe
Usage: powershell -ExecutionPolicy Bypass -File app-rust\build\installer.ps1 [-Version 2.5.2]   (ASCII-only script)
#>
param([string]$Version = '2.5.2')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build.ps1') -Version $Version
if ($LASTEXITCODE -ne 0) { exit 1 }
# Inno Setup reads scripts and .txt as ANSI unless they carry a UTF-8 BOM.
foreach ($t in 'BILGI.txt', 'KULLANIM.txt', 'VEYRO.iss') {
    $p = Join-Path $root "installer\$t"
    $b = [IO.File]::ReadAllBytes($p)
    if (-not ($b.Length -ge 3 -and $b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF)) {
        [IO.File]::WriteAllText($p, [Text.Encoding]::UTF8.GetString($b), (New-Object Text.UTF8Encoding($true)))
    }
}
$iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { Write-Host 'Inno Setup 6 not found.' -ForegroundColor Red; exit 1 }
& $iscc /Q "/DAppVersion=$Version" (Join-Path $root 'installer\VEYRO.iss')
if ($LASTEXITCODE -ne 0) { Write-Host 'Inno Setup failed' -ForegroundColor Red; exit 1 }
$setup = Get-Item (Join-Path $root "artifacts\installer\VEYRO-Kurulum-$Version.exe")
'{0}  {1:N0} bytes  SHA256 {2}' -f $setup.FullName, $setup.Length, (Get-FileHash $setup.FullName).Hash
