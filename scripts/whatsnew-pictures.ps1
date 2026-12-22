# Copies the pictures (and their clips) of the newest version in RobloxManager\whatsnew.json into the app's wwwroot: the
# What's new box shows the newest version's only, so the older ones aren't packaged.
param([Parameter(Mandatory)][string]$To)
$ErrorActionPreference = 'Stop'
$from = Join-Path $PSScriptRoot '..\RobloxManager'
$newest = (Get-Content -Raw -Encoding UTF8 (Join-Path $from 'whatsnew.json') | ConvertFrom-Json)[0]
foreach ($image in @($newest.highlights | Where-Object { $_.image } | ForEach-Object { $_.image })) {
    foreach ($lang in 'en', 'vi') {
        $picture = $image.Replace('{lang}', $lang)
        $clip = [IO.Path]::ChangeExtension($picture, '.mp4')
        foreach ($file in $picture, $clip) {
            $source = Join-Path (Join-Path $from 'wwwroot') $file
            if (Test-Path $source) {
                $target = Join-Path $To $file
                New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
                Copy-Item $source $target
            } elseif ($file -eq $picture) {
                Write-Host "What's new for $($newest.version) names a picture that isn't there: $file"
                exit 1
            }
        }
    }
}
exit 0
