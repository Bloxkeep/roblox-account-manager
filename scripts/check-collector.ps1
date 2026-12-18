# Fails when a full package lacks the stats collector (lib/app/BloxkeepStats.exe): without it Game stats in every copy
# that installs the package says "The stats collector is missing from this installation."
# Usage: scripts\check-collector.ps1 <path to BloxkeepApp-<version>-full.nupkg>
param([Parameter(Mandatory)][string]$Package)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Package)) { Write-Host "No package at $Package."; exit 1 }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $Package))
try {
    $found = $zip.Entries | Where-Object { $_.FullName -eq 'lib/app/BloxkeepStats.exe' -and $_.Length -gt 0 }
} finally {
    $zip.Dispose()
}
if (-not $found) {
    Write-Host "$(Split-Path -Leaf $Package) has no BloxkeepStats.exe: build the collector (E:\Blox Keep\robloxbase-rust) or set BLOXKEEP_STATS_COLLECTOR, then run scripts\build.bat again."
    exit 1
}
Write-Host "$(Split-Path -Leaf $Package): stats collector inside ($($found.Length) bytes)."
exit 0
