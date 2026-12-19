<#
.SYNOPSIS
    Compte les telechargements des releases d'amertune sur GitHub.
    Utilise l'API publique de GitHub : aucun compte ni jeton necessaire.

.EXAMPLE
    .\tools\count-downloads.ps1
#>
[CmdletBinding()]
param([string]$Repo = "41437y/amertune")

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$releases = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases?per_page=100" -Headers @{ "User-Agent" = "amertune-count" }

if (-not $releases) { Write-Host "Aucune release publiee sur $Repo."; return }

$total = 0
foreach ($r in $releases) {
    $sum = ($r.assets | Measure-Object -Property download_count -Sum).Sum
    if ($null -eq $sum) { $sum = 0 }
    $total += $sum
    Write-Host ""
    Write-Host ("{0}  ({1})  : {2} telechargements" -f $r.tag_name, ([datetime]$r.published_at).ToString("dd/MM/yyyy"), $sum) -ForegroundColor Cyan
    foreach ($a in $r.assets) { Write-Host ("    {0,-40} {1,8}" -f $a.name, $a.download_count) }
}
Write-Host ""
Write-Host ("Total : {0} telechargements" -f $total) -ForegroundColor Green
