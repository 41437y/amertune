<#
.SYNOPSIS
    Verifie que le lanceur donne les memes variables au natif pour la question, la preparation et la partie.
    A lancer avant chaque version ; -Native : un exe natif de la version, pour comparer aussi l'identite du convertisseur.
#>
[CmdletBinding()]
param([string]$Native = "", [string]$Work = (Join-Path $env:TEMP "amertune-native-env"))
$ErrorActionPreference = "Stop"
$dir = Split-Path -Parent $PSScriptRoot
$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
foreach ($d in "bin", "Jeu") { New-Item -ItemType Directory -Force (Join-Path $Work $d) | Out-Null }
$exe = Join-Path $Work "AmertuneLauncher.exe"
$sources = @("AmertuneLauncher.cs", "Theme.cs", "Report.cs", "PipelineList.cs", "Native.cs", "tests\NativeEnv.cs") | ForEach-Object { Join-Path $dir $_ }
& $csc /nologo /target:exe /main:Amertune.NativeEnvTest "/out:$exe" /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll "/resource:$dir\amertune.ico,amertune.ico" "/resource:$dir\pipelines-connus.bin.gz,amertune_pipelines.bin.gz" $sources
if ($LASTEXITCODE -ne 0) { throw "La compilation a echoue." }
foreach ($f in "alderlake", "x86-64-v2", "x86-64-v3", "x86-64-v4", "znver4") { Copy-Item $exe (Join-Path $Work "bin\amertune-native-$f.exe") -Force; Copy-Item $exe (Join-Path $Work "bin\larp-$f.exe") -Force }
Copy-Item $exe (Join-Path $Work "bin\larp.exe") -Force
Set-Content (Join-Path $Work "Jeu\game_scarlett_master.exe") "x"
Set-Content (Join-Path $Work "game-dir.txt") (Join-Path $Work "Jeu") -Encoding utf8
$env:AMERTUNE_VRAI_NATIF = $Native
try { & $exe; $code = $LASTEXITCODE } finally { $env:AMERTUNE_VRAI_NATIF = $null }
exit $code
