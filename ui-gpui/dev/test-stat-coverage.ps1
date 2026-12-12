# Offline only. Snapshots stay local. Cargo must already have the locked dependencies.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SnapshotDir,
    [string]$CollectorDir,
    [string]$ExpectedNumber,
    [string]$KnownPeer
)
$ErrorActionPreference = 'Stop'
$SnapshotDir = (Resolve-Path -LiteralPath $SnapshotDir).Path
if ($CollectorDir) { $CollectorDir = (Resolve-Path -LiteralPath $CollectorDir).Path }
$seen = Join-Path $SnapshotDir 'game-stats-setups'
foreach ($name in @('game-stats-v2.json', 'game-items.json', 'game-stats-setups')) {
    if (-not (Test-Path -LiteralPath (Join-Path $SnapshotDir $name))) { throw "Missing $name" }
}
if (($ExpectedNumber -or $KnownPeer) -and -not $CollectorDir) { throw 'Pass CollectorDir for collector assertions.' }

function Invoke-StatCoverageTests([string[]]$Arguments) {
    $output = & cargo test --locked --offline @Arguments
    if ($LASTEXITCODE -ne 0) {
        $output | Write-Output
        throw 'Stat coverage tests failed.'
    }
    if (-not ($output -match '^test result: ok\. [1-9]')) { throw 'No matching test ran.' }
    $output | Where-Object { $_ -match '^(test result:|snapshots=|games=|raw_items=)' }
}

$previous = @{}
foreach ($key in @('RUST_MIN_STACK','BLOXKEEP_REPLAY_DIR','BK_EVIDENCE_SNAPSHOTS','BK_EVIDENCE_CARD','BK_EVIDENCE_PEER')) {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key)
}
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    $env:RUST_MIN_STACK = '268435456'
    $env:BLOXKEEP_REPLAY_DIR = $SnapshotDir
    $ui = @('-p','bk-base','-p','bloxkeep-ui','--features','core')
    Invoke-StatCoverageTests -Arguments ($ui + @('--','game_stats::','pages::farm::tests::'))
    Invoke-StatCoverageTests -Arguments ($ui + @('replay_saved_overviews','--','--ignored','--nocapture'))
    if ($CollectorDir) {
        Set-Location -LiteralPath $CollectorDir
        $env:BK_EVIDENCE_SNAPSHOTS = $seen
        $env:BK_EVIDENCE_CARD = if ($ExpectedNumber) { $ExpectedNumber } else { $null }
        $env:BK_EVIDENCE_PEER = if ($KnownPeer) { $KnownPeer } else { $null }
        Invoke-StatCoverageTests -Arguments @('--lib','setup::')
        Invoke-StatCoverageTests -Arguments @('--lib','setup::evidence::tests::replay_snapshots','--','--ignored','--nocapture')
    }
} finally {
    Pop-Location
    foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key, $previous[$key]) }
}
