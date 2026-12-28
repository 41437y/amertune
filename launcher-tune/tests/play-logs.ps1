<#
.SYNOPSIS
    Verifie les journaux des parties : dates, nombre, place, raccourci, et ceux qu'un rapport prend. A lancer avant chaque version.
#>
[CmdletBinding()]
param([string]$Work = (Join-Path $env:TEMP "amertune-play-logs"))
$ErrorActionPreference = "Stop"
$dir = Split-Path -Parent $PSScriptRoot
$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$root = Join-Path $Work "amertune (x86)"
New-Item -ItemType Directory -Force $root | Out-Null
$exe = Join-Path $Work "PlayLogsTest.exe"
$sources = @("AmertuneLauncher.cs", "Theme.cs", "Report.cs", "PipelineList.cs", "Native.cs", "tests\PlayLogsTest.cs") | ForEach-Object { Join-Path $dir $_ }
& $csc /nologo /target:exe /main:Amertune.PlayLogsTest "/out:$exe" /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll "/resource:$dir\amertune.ico,amertune.ico" "/resource:$dir\pipelines-connus.bin.gz,amertune_pipelines.bin.gz" $sources
if ($LASTEXITCODE -ne 0) { throw "La compilation a echoue." }
& $exe $root
exit $LASTEXITCODE
