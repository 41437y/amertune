<#
.SYNOPSIS
    Compile larp.exe une fois par famille de processeur et range chaque exe
    sous le nom bin\larp-<famille>.exe, celui qu'Amertune Launcher choisit.

.DESCRIPTION
    Familles : x86-64-v2 (generique), x86-64-v3 (AVX2), x86-64-v4 (AVX-512),
    znver4 (AMD Zen 4 / Zen 5), alderlake (Intel 12e a 14e gen.).
    Chaque famille a son propre dossier de compilation (target-cpu\<famille>),
    pour que les compilations suivantes ne repartent pas de zero.
    Les chemins de ce PC (dossier du depot, compte Windows) sont remplaces dans les
    exes : ils n'ont pas a partir chez les joueurs.
    --target est indispensable : sans lui, RUSTFLAGS s'appliquerait aussi aux
    scripts de construction, que ce PC doit pouvoir executer.

.EXAMPLE
    .\tools\build-cpu-exes.ps1 -BinDir G:\amer\bin
.EXAMPLE
    .\tools\build-cpu-exes.ps1 -BinDir G:\amer\bin -Families znver4,alderlake
#>
[CmdletBinding()]
param(
    [string]$BinDir = "",
    [string[]]$Families = @("x86-64-v2", "x86-64-v3", "x86-64-v4", "znver4", "alderlake")
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($BinDir)) { $BinDir = Join-Path $repo "dist\bin" }
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

$triple = "x86_64-pc-windows-msvc"
$saved = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $repo
try {
    foreach ($fam in $Families) {
        Write-Host ""
        Write-Host "=== $fam ===" -ForegroundColor Cyan
        # Separateur 0x1f : un chemin avec une espace passe aussi.
        $env:CARGO_ENCODED_RUSTFLAGS = @("-Ctarget-cpu=$fam", "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$repo=src", "-Clink-arg=/PDBALTPATH:%_PDB%") -join [string][char]0x1f
        $targetDir = Join-Path $repo "target-cpu\$fam"
        cargo build --release --bin larp --target $triple --target-dir $targetDir
        if ($LASTEXITCODE -ne 0) { throw "Echec de la compilation pour $fam" }
        $out = Join-Path $BinDir "larp-$fam.exe"
        Copy-Item -LiteralPath (Join-Path $targetDir "$triple\release\larp.exe") -Destination $out -Force
        Get-Item -LiteralPath $out | Select-Object Name, Length, LastWriteTime | Format-Table -AutoSize
    }
}
finally {
    if ($null -eq $saved) { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue } else { $env:CARGO_ENCODED_RUSTFLAGS = $saved }
    Pop-Location
}
