<#
.SYNOPSIS
    Compile Amertune Launcher (AmertuneLauncher.exe) avec le csc.exe de
    .NET Framework 4.8 livre avec Windows : rien a installer.
    L'exe est ecrit a la racine du depot, a cote de AmerLauncher.exe.
#>
[CmdletBinding()]
param([string]$OutputPath = "")

$ErrorActionPreference = "Stop"
$dir = $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutputPath)) { $OutputPath = Join-Path (Split-Path -Parent $dir) "AmertuneLauncher.exe" }
$src = Join-Path $dir "AmertuneLauncher.cs"
$ico = Join-Path $dir "amertune.ico"
$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path -LiteralPath $csc)) { throw "csc.exe (.NET Framework 4.8) introuvable : $csc" }

$cscArgs = @(
    "/nologo", "/target:winexe", "/optimize+", "/platform:anycpu",
    "/out:$OutputPath",
    "/r:System.Windows.Forms.dll", "/r:System.Drawing.dll",
    "/r:System.IO.Compression.dll", "/r:System.IO.Compression.FileSystem.dll"
)
if (Test-Path -LiteralPath $ico) { $cscArgs += "/win32icon:$ico"; $cscArgs += "/resource:$ico,amertune.ico" }
# Listes de pipelines fournies avec AMER : une premiere installation a deja de quoi compiler.
$seedDir = Join-Path (Split-Path -Parent $dir) "launcher"
foreach ($seed in @(@("pipeline-seed-drawn.txt.gz", "amer_seed_drawn.txt.gz"), @("pipeline-seed-quad.txt.gz", "amer_seed_quad.txt.gz"))) {
    $seedFile = Join-Path $seedDir $seed[0]
    if (Test-Path -LiteralPath $seedFile) { $cscArgs += "/resource:$seedFile,$($seed[1])" }
}
$cscArgs += $src
$cscArgs += (Join-Path $dir "Theme.cs")
$cscArgs += (Join-Path $dir "Report.cs")
$cscArgs += (Join-Path $dir "PipelineList.cs")
$cscArgs += (Join-Path $dir "Native.cs")
# Pipelines connus (empreintes et etats, aucun shader du jeu) : ajoutes a la liste du joueur.
$known = Join-Path $dir "pipelines-connus.bin.gz"
if (-not (Test-Path -LiteralPath $known)) { throw "Liste des pipelines introuvable : $known" }
$cscArgs += "/resource:$known,amertune_pipelines.bin.gz"

& $csc @cscArgs
if ($LASTEXITCODE -ne 0) { throw "La compilation a echoue." }
Get-Item -LiteralPath $OutputPath | Select-Object FullName, Length, LastWriteTime
