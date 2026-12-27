<#
.SYNOPSIS
    Verifie qu'une construction avec profil (PGO) s'est vraiment servie du profil.

.DESCRIPTION
    Le compilateur ne dit rien quand aucune fonction n'est reconnue : il suffit d'une
    fonctionnalite de plus demandee a windows ou windows-sys pour renommer toutes les
    fonctions, et l'exe sort sans optimisation (arrive le 26/12/2026). Deux controles :
      - les crates du projet portent encore le nom que le profil connait. Ces noms sont lus
        dans le journal d'une construction bonne, faite avec le meme profil ;
      - le journal montre quelques fonctions sans profil, mais pas trop. Aucune n'est un
        signe de panne : le code change toujours un peu entre le profil et la version.
    Le journal doit venir d'une construction faite dans un dossier vide.
    Sort en erreur si un controle echoue.

.EXAMPLE
    .\tools\check-pgo.ps1 -TargetDir target\pgo-5\alderlake -Log target\pgo-5\alderlake.log -Reference D:\journaux\build-1.4.4-alderlake.log
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$TargetDir,
    [Parameter(Mandatory = $true)][string]$Log,
    [Parameter(Mandatory = $true)][string]$Reference,
    [int]$Most = 90
)

$ErrorActionPreference = "Stop"
$bad = @()

$known = @{}
foreach ($m in Select-String -LiteralPath $Reference -Pattern "(Cs[0-9A-Za-z]+_)(\d+)(larp_[a-z]+)" -AllMatches | ForEach-Object { $_.Matches }) {
    # (Le nombre est la longueur du nom : ce qui suit n'en fait pas partie.)
    $crate = $m.Groups[3].Value
    if ([int]$m.Groups[2].Value -eq $crate.Length) { $known[$crate] = $m.Groups[1].Value + $m.Groups[2].Value + $crate }
}
if ($known.Count -lt 3) { throw "Le journal de reference ne donne que $($known.Count) nom(s) de crate : $Reference" }
$deps = Join-Path $TargetDir "x86_64-pc-windows-msvc\release\deps"
foreach ($crate in $known.Keys | Sort-Object) {
    $libs = @(Get-ChildItem -LiteralPath $deps -Filter "lib$crate-*.rlib" -File)
    if ($libs.Count -ne 1) { $bad += "$crate : $($libs.Count) fichier .rlib au lieu d'un (le dossier etait-il vide ?)"; continue }
    & "$env:SystemRoot\System32\findstr.exe" /m /l "/c:$($known[$crate])" $libs[0].FullName | Out-Null
    if ($LASTEXITCODE -ne 0) { $bad += "$crate a change de nom : le profil ne connait plus aucune de ses fonctions" }
}

$lost = @(Select-String -LiteralPath $Log -Pattern "control flow change").Count
$built = @(Select-String -LiteralPath $Log -Pattern "^\s+Compiling ").Count
if ($built -lt 50) { $bad += "le journal ne montre que $built crates compiles : il vient d'une construction partielle, son compte ne dit rien" }
if ($lost -eq 0) { $bad += "aucune fonction signalee sans profil : le profil n'a sans doute pas servi" }
if ($lost -gt $Most) { $bad += "$lost fonctions sans profil, plus de $Most" }

if ($bad.Count -gt 0) { throw ("Profil (PGO) non applique ou perdu :`n  - " + ($bad -join "`n  - ")) }
Write-Host "Profil applique : $($known.Count) crates reconnus, $lost fonctions sans profil, $built crates compiles."
