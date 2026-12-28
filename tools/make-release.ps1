<#
.SYNOPSIS
    Prepare l'archive de release d'amertune a partir d'une installation AMER
    qui contient deja les 5 exes (tools\build-cpu-exes.ps1) et Amertune Launcher.

.DESCRIPTION
    Ne prend que ce qui peut etre redistribue, rien de personnel :
      - racine : AmertuneLauncher.exe, version.txt, controls.example.ini, et README.md /
                 CREDITS.md / LICENSE du depot ;
      - bin    : les 5 larp-<famille>.exe, larp.exe (copie de la version x86-64-v3),
                 SDL3.dll, les DLL Visual C++, D3D12\, shader-replace\,
                shader-variants\ (amd\ et standard\, mis en place par le lanceur) ;
      - benchmark : partie\ (la sauvegarde du benchmark) et sequence.txt, rien d'autre.
      - natif : les 5 amertune-native-<famille>.exe de -NativeDir\bin, compares a son SHA256.txt,
                et ATTRIBUTION-native.md a la racine. Rien de ce que le natif fabrique chez le joueur.
    S'arrete si un exe contient un chemin de ce PC, ou si un fichier interdit s'est glisse.
    Jamais : DLSS, Streamline, FSR, MFG Unlocker (telecharges par le lanceur),
    cache, data (sauvegardes, settings.ini), logs, game-dir.txt, amertune-env.ini,
    fichiers .cmd, .bak, .pdb, journaux.
    Ecrit amertune-v<Version>-Win64.zip et SHA256SUMS.txt dans -OutDir.

.EXAMPLE
    .\tools\make-release.ps1 -AmerDir D:\assemblage -NativeDir D:\livraison-native -Version 1.5.2
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$AmerDir,
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$NativeDir,
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path (Split-Path -Parent $repo) "amertune-release" }
$name = "amertune-v$Version-Win64"
$stage = Join-Path $OutDir $name
$zip = Join-Path $OutDir "$name.zip"

# Le jeu affiche ce numero a la place du sien (menu pause, page Partie).
$shown = Join-Path $repo "crates\larp-hle\src\version_text.rs"
if (-not (Select-String -LiteralPath $shown -SimpleMatch "pub const VERSION: &str = `"$Version`";" -Quiet)) { throw "$shown ne porte pas la version $Version : corrige-le et reconstruis les exe." }
if (Test-Path -LiteralPath $stage) { throw "Le dossier $stage existe deja : renomme-le ou choisis une autre version." }
if (Test-Path -LiteralPath $zip) { throw "L'archive $zip existe deja : renomme-la ou choisis une autre version." }

$bin = Join-Path $AmerDir "bin"
$families = @("x86-64-v2", "x86-64-v3", "x86-64-v4", "znver4", "alderlake")
$missing = @()
foreach ($f in $families) { if (-not (Test-Path -LiteralPath (Join-Path $bin "larp-$f.exe"))) { $missing += "bin\larp-$f.exe" } }
foreach ($f in @("AmertuneLauncher.exe", "benchmark\sequence.txt", "benchmark\partie")) { if (-not (Test-Path -LiteralPath (Join-Path $AmerDir $f))) { $missing += $f } }
$sumsFile = Join-Path $NativeDir "SHA256.txt"
foreach ($f in @("SHA256.txt", "ATTRIBUTION-native.md")) { if (-not (Test-Path -LiteralPath (Join-Path $NativeDir $f))) { $missing += "natif : $f" } }
foreach ($f in $families) { if (-not (Test-Path -LiteralPath (Join-Path $NativeDir "bin\amertune-native-$f.exe"))) { $missing += "natif : amertune-native-$f.exe" } }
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

# bin
foreach ($f in $families) { Copy-One (Join-Path $bin "larp-$f.exe") (Join-Path $stage "bin\larp-$f.exe") }
Copy-One (Join-Path $bin "larp-x86-64-v3.exe") (Join-Path $stage "bin\larp.exe")
# Mode natif : les exes livres, tels quels.
$nativeSums = Get-Content -LiteralPath $sumsFile -Raw
foreach ($f in $families) {
    $n = "amertune-native-$f.exe"; $to = Join-Path $stage "bin\$n"
    Copy-One (Join-Path $NativeDir "bin\$n") $to
    $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $to).Hash
    if ($nativeSums -notmatch ("(?im)^" + $h + "\s.*" + [regex]::Escape($n) + "\s*$")) { throw "$n n'a pas l'empreinte ecrite dans SHA256.txt" }
}
Copy-One (Join-Path $NativeDir "ATTRIBUTION-native.md") (Join-Path $stage "ATTRIBUTION-native.md")
foreach ($f in @("SDL3.dll", "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll")) { Copy-One (Join-Path $bin $f) (Join-Path $stage "bin\$f") }
foreach ($d in @("D3D12", "shader-replace", "shader-variants")) {
    $src = Join-Path $bin $d
    if (Test-Path -LiteralPath $src) { Copy-Item -LiteralPath $src -Destination (Join-Path $stage "bin") -Recurse -Force }
}

# Le zip part avec les shaders standard en place, et les variantes completes : chaque
# source de shaders\replace-amd, pour les deux tailles de tas, dans amd\ et dans standard\.
$live = Join-Path $stage "bin\shader-replace"; $variants = Join-Path $stage "bin\shader-variants"; $count = 0
foreach ($s in Get-ChildItem -LiteralPath (Join-Path $repo "shaders\replace-amd") -Filter "*.hlsl" -File) {
    foreach ($d in @("", "heap-2097152\")) {
        $f = "$d$($s.BaseName).dxil"; $count++
        foreach ($v in @("amd", "standard")) { if (-not (Test-Path -LiteralPath "$variants\$v\$f")) { throw "Shader manquant : shader-variants\$v\$f" } }
        $h = (Get-FileHash -LiteralPath "$live\$f").Hash
        if ($h -ne (Get-FileHash -LiteralPath "$variants\standard\$f").Hash) { throw "shader-replace\$f n'est pas le shader standard" }
        if ($h -eq (Get-FileHash -LiteralPath "$variants\amd\$f").Hash) { throw "shader-variants\amd\$f est le shader standard" }
    }
}
foreach ($v in @("amd", "standard")) { if (@(Get-ChildItem -LiteralPath "$variants\$v" -Recurse -File).Count -ne $count) { throw "Fichier en trop dans shader-variants\$v" } }

# benchmark : ses resultats et ses copies de travail restent ici.
New-Item -ItemType Directory -Force -Path (Join-Path $stage "benchmark") | Out-Null
Copy-Item -LiteralPath (Join-Path $AmerDir "benchmark\partie") -Destination (Join-Path $stage "benchmark") -Recurse -Force
Copy-One (Join-Path $AmerDir "benchmark\sequence.txt") (Join-Path $stage "benchmark\sequence.txt")

# Seulement ce qui est prevu : tout autre fichier arrete l'archive.
$allowed = "^(AmertuneLauncher\.exe|version\.txt|controls\.example\.ini|README\.md|CREDITS\.md|ATTRIBUTION-native\.md|LICENSE\.txt|" +
    "bin\\(larp|amertune-native)-(x86-64-v[234]|znver4|alderlake)\.exe|bin\\larp\.exe|bin\\(SDL3|msvcp140|vcruntime140|vcruntime140_1)\.dll|" +
    "bin\\D3D12\\D3D12Core\.dll|bin\\shader-(replace|variants)\\.+|benchmark\\sequence\.txt|benchmark\\partie\\.+)$"
foreach ($e in Get-ChildItem -LiteralPath $stage -Recurse -File) {
    $rel = $e.FullName.Substring($stage.Length + 1)
    if ($rel -notmatch $allowed) { throw "Fichier non prevu dans l'archive : $rel" }
}

# Rien de personnel ni d'interdit dans ce qui part.
$latin = [Text.Encoding]::GetEncoding(28591)
$private = @($env:USERPROFILE, (Split-Path -Parent $repo)) | ForEach-Object { $_; $_.Replace("\", "/") }
foreach ($e in Get-ChildItem -LiteralPath $stage -Recurse -File) {
    if ($e.Name -match "^(nvngx|sl\.|nvlowlatency|amd_fidelityfx|ffx_|libxess|rtxmfg|dlssg|game_scarlett)|\.(rpf|pdb|cmd|bak|log|lnk)$") { throw "Fichier a ne pas livrer : $($e.FullName)" }
    if ($e.Name -notmatch "^(larp.*|amertune-native.*|AmertuneLauncher)\.exe$|\.(md|txt|ini)$" -and $e.FullName -notlike "*\benchmark\*") { continue }
    $text = $latin.GetString([IO.File]::ReadAllBytes($e.FullName))
    foreach ($p in $private) {
        $wide = $latin.GetString([Text.Encoding]::Unicode.GetBytes($p))
        if ($text.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or $text.IndexOf($wide, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "Un chemin de ce PC est dans $($e.Name) : $p" }
    }
}

Compress-Archive -Path $stage -DestinationPath $zip -CompressionLevel Optimal

# larp.exe, l'exe de secours, doit etre la version x86-64-v3 du meme zip : relu dans l'archive.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    $sums = foreach ($n in @("larp.exe", "larp-x86-64-v3.exe")) {
        $entry = @($archive.Entries | Where-Object { $_.FullName.Replace("\", "/") -eq "$name/bin/$n" })
        if ($entry.Count -ne 1) { throw "bin\$n : $($entry.Count) fois dans l'archive" }
        $stream = $entry[0].Open()
        try { (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash } finally { $stream.Dispose() }
    }
} finally { $archive.Dispose() }
if ($sums[0] -ne $sums[1]) { throw "bin\larp.exe n'est pas la copie de bin\larp-x86-64-v3.exe : $zip est a jeter" }

$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash
"$hash  $name.zip" | Set-Content -LiteralPath (Join-Path $OutDir "SHA256SUMS.txt") -Encoding ASCII

Get-Item -LiteralPath $zip | Select-Object FullName, @{ n = "Mo"; e = { [math]::Round($_.Length / 1MB, 1) } }
Write-Host "SHA-256 : $hash"
