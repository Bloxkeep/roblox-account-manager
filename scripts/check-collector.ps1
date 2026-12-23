# Fails when a full package lacks the stats collector (lib/app/BloxkeepStats.exe): without it Game stats in every copy
# that installs the package says "The stats collector is missing from this installation."
# Fails too when a program in it needs the Visual C++ Redistributable: it wouldn't start on a PC without it.
# Usage: scripts\check-collector.ps1 <path to BloxkeepApp-<version>-full.nupkg>
param([Parameter(Mandatory)][string]$Package)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Package)) { Write-Host "No package at $Package."; exit 1 }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $Package))
try {
    $found = $zip.Entries | Where-Object { $_.FullName -eq 'lib/app/BloxkeepStats.exe' -and $_.Length -gt 0 }
    $needs = foreach ($name in 'Bloxkeep.exe', 'BloxkeepStats.exe') {
        $entry = $zip.GetEntry("lib/app/$name")
        if (-not $entry) { continue }
        $stream = $entry.Open()
        $memory = New-Object IO.MemoryStream
        try { $stream.CopyTo($memory) } finally { $stream.Dispose() }
        # (The name of a library an exe imports stands in it as plain text, ended by a zero.)
        $text = [Text.Encoding]::GetEncoding(28591).GetString($memory.ToArray())
        if ($text.IndexOf("VCRUNTIME140.dll`0", [StringComparison]::OrdinalIgnoreCase) -ge 0) { $name }
    }
} finally {
    $zip.Dispose()
}
if (-not $found) {
    Write-Host "$(Split-Path -Leaf $Package) has no BloxkeepStats.exe: build the collector (E:\Blox Keep\robloxbase-rust) or set BLOXKEEP_STATS_COLLECTOR, then run scripts\build.bat again."
    exit 1
}
if ($needs) {
    Write-Host "$(Split-Path -Leaf $Package): $($needs -join ', ') needs the Visual C++ Redistributable. Build it with crt-static (.cargo\config.toml)."
    exit 1
}
Write-Host "$(Split-Path -Leaf $Package): stats collector inside ($($found.Length) bytes)."
exit 0
