<#
Update signing (ASCII-only script for PowerShell 5.1).

VEYRO only installs an update whose description (guncelleme.json: version, file name, size, SHA256) carries a valid
RSA-3072 signature made with the private key below. The key lives ONLY on the publisher's computer, outside the project
and outside any cloud-synced folder; the matching public key is compiled into VEYRO (ui\Engine\UpdateKey.cs). Losing the private key
means older versions can no longer update themselves (users would then install the next version by hand once); keep a
copy on a USB stick or in a password manager. Never commit it, never upload it.

  -NewKey             create the key pair (refuses to overwrite) and write ui\Engine\UpdateKey.cs
  -Installer <exe>    write guncelleme.json + guncelleme.json.sig next to the installer (version from the file name)
#>
param([switch]$NewKey, [string]$Installer)
$ErrorActionPreference = 'Stop'
$keyDir = Join-Path $env:USERPROFILE '.veyro-imza'
$keyFile = Join-Path $keyDir 'guncelleme-ozel-anahtar.xml'
$root = Split-Path -Parent $PSScriptRoot

if ($NewKey) {
    if (Test-Path $keyFile) { throw "a key already exists: $keyFile (it is never overwritten)" }
    New-Item -ItemType Directory -Force $keyDir | Out-Null
    # only the current user (and SYSTEM / Administrators) may read the folder
    $me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    & icacls $keyDir /inheritance:r /grant:r "${me}:(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
    $rsa = New-Object Security.Cryptography.RSACryptoServiceProvider 3072
    try {
        [IO.File]::WriteAllText($keyFile, $rsa.ToXmlString($true))
        $pub = $rsa.ToXmlString($false)
    } finally { $rsa.Dispose() }
    $cs = @"
namespace Veyro.Engine;

/// <summary>Public half of the update signing key (build\Sign-Update.ps1). Only verifies; it cannot sign.</summary>
internal static class UpdateKey
{
    public const string Public = "$pub";
}
"@
    [IO.File]::WriteAllText((Join-Path $root 'ui\Engine\UpdateKey.cs'), $cs.Replace("`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
    Write-Host '  key pair created; public key written to ui\Engine\UpdateKey.cs'
    Write-Host "  PRIVATE KEY: $keyFile  (back it up, never share it)"
    exit 0
}

if (-not $Installer) { throw 'usage: -NewKey | -Installer <path to VEYRO-Kurulum-x.y.z.exe>' }
if (-not (Test-Path $keyFile)) { throw "no private key ($keyFile): run -NewKey once" }
$file = Get-Item $Installer
if ($file.Name -notmatch '^VEYRO-Kurulum-(\d+\.\d+\.\d+)\.exe$') { throw "unexpected installer name: $($file.Name)" }
$version = $Matches[1]
$sha = (Get-FileHash $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
$json = '{"version":"' + $version + '","file":"' + $file.Name + '","size":' + $file.Length + ',"sha256":"' + $sha + '"}'
$bytes = (New-Object Text.UTF8Encoding $false).GetBytes($json)
$rsa = New-Object Security.Cryptography.RSACryptoServiceProvider
try {
    $rsa.FromXmlString([IO.File]::ReadAllText($keyFile))
    $sig = $rsa.SignData($bytes, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    if (-not $rsa.VerifyData($bytes, $sig, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)) { throw 'self-check failed' }
} finally { $rsa.Dispose() }
$dir = $file.DirectoryName
[IO.File]::WriteAllBytes((Join-Path $dir 'guncelleme.json'), $bytes)
[IO.File]::WriteAllText((Join-Path $dir 'guncelleme.json.sig'), [Convert]::ToBase64String($sig), (New-Object Text.UTF8Encoding $false))
Write-Host "  signed $($file.Name) ($version, $($file.Length) bytes)"
