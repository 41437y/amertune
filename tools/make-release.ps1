<#
.SYNOPSIS
    Prepare l'archive de release d'amertune a partir d'une installation AMER
    qui contient deja les 5 exes (tools\build-cpu-exes.ps1) et Amertune Launcher.

.DESCRIPTION
    Ne prend que ce qui peut etre redistribue, rien de personnel :
      - racine : AmertuneLauncher.exe, version.txt, controls.example.ini, et README.md /
                 CREDITS.md / LICENSE du depot ;
      - bin    : les 5 larp-<famille>.exe, larp.exe (copie de la version x86-64-v3),
                 SDL3.dll, les DLL Visual C++, D3D12\, shader-replace\.
    Jamais : DLSS, Streamline, FSR, MFG Unlocker (telecharges par le lanceur),
    cache, data (sauvegardes, settings.ini), logs, game-dir.txt, amertune-env.ini,
    fichiers .cmd, .bak, .pdb, journaux.
    Ecrit amertune-v<Version>-Win64.zip et SHA256SUMS.txt dans -OutDir.

.EXAMPLE
    .\tools\make-release.ps1 -AmerDir G:\amer -Version 1.0.0
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$AmerDir,
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path (Split-Path -Parent $repo) "amertune-release" }
$name = "amertune-v$Version-Win64"
$stage = Join-Path $OutDir $name
$zip = Join-Path $OutDir "$name.zip"

if (Test-Path -LiteralPath $stage) { throw "Le dossier $stage existe deja : renomme-le ou choisis une autre version." }
if (Test-Path -LiteralPath $zip) { throw "L'archive $zip existe deja : renomme-la ou choisis une autre version." }

$bin = Join-Path $AmerDir "bin"
$families = @("x86-64-v2", "x86-64-v3", "x86-64-v4", "znver4", "alderlake")
$missing = @()
foreach ($f in $families) { if (-not (Test-Path -LiteralPath (Join-Path $bin "larp-$f.exe"))) { $missing += "bin\larp-$f.exe" } }
foreach ($f in @("AmertuneLauncher.exe")) { if (-not (Test-Path -LiteralPath (Join-Path $AmerDir $f))) { $missing += $f } }
if ($missing.Count -gt 0) { throw ("Fichiers manquants dans $AmerDir : " + ($missing -join ", ")) }

New-Item -ItemType Directory -Force -Path (Join-Path $stage "bin") | Out-Null

function Copy-One([string]$from, [string]$to) {
    if (Test-Path -LiteralPath $from) {
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to) | Out-Null
        Copy-Item -LiteralPath $from -Destination $to -Force
    }
}

# Racine
Copy-One (Join-Path $AmerDir "AmertuneLauncher.exe") (Join-Path $stage "AmertuneLauncher.exe")
Copy-One (Join-Path $AmerDir "controls.example.ini") (Join-Path $stage "controls.example.ini")
Copy-One (Join-Path $repo "README.md") (Join-Path $stage "README.md")
Copy-One (Join-Path $repo "CREDITS.md") (Join-Path $stage "CREDITS.md")
Copy-One (Join-Path $repo "LICENSE") (Join-Path $stage "LICENSE.txt")
# Version installee, lue par le lanceur pour proposer les mises a jour.
Set-Content -LiteralPath (Join-Path $stage "version.txt") -Value $Version -Encoding ASCII -NoNewline
# Derniere version qui demande de recompiler les shaders (traducteur ou pack changes) :
# le lanceur le signale tant qu'aucune compilation n'a ete faite depuis.
Copy-One (Join-Path $repo "launcher-tune\shader-compile.txt") (Join-Path $stage "shader-compile.txt")

# bin
foreach ($f in $families) { Copy-One (Join-Path $bin "larp-$f.exe") (Join-Path $stage "bin\larp-$f.exe") }
Copy-One (Join-Path $bin "larp-x86-64-v3.exe") (Join-Path $stage "bin\larp.exe")
foreach ($f in @("SDL3.dll", "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll")) { Copy-One (Join-Path $bin $f) (Join-Path $stage "bin\$f") }
foreach ($d in @("D3D12", "shader-replace")) {
    $src = Join-Path $bin $d
    if (Test-Path -LiteralPath $src) { Copy-Item -LiteralPath $src -Destination (Join-Path $stage "bin") -Recurse -Force }
}

Compress-Archive -Path $stage -DestinationPath $zip -CompressionLevel Optimal
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash
"$hash  $name.zip" | Set-Content -LiteralPath (Join-Path $OutDir "SHA256SUMS.txt") -Encoding ASCII

Get-Item -LiteralPath $zip | Select-Object FullName, @{ n = "Mo"; e = { [math]::Round($_.Length / 1MB, 1) } }
Write-Host "SHA-256 : $hash"
