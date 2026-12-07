param(
    [string]$Version = '0.1.0',
    [string]$BaseUrl = 'https://example.com/vmlh'
)
$ErrorActionPreference = 'Stop'
$toolsDir = $PSScriptRoot
$installerDir = Split-Path -Parent $toolsDir
$repoRoot = Split-Path -Parent $installerDir
$dist = Join-Path $repoRoot 'dist'
$manifestUrl = $BaseUrl.TrimEnd('/') + '/update.txt'

& (Join-Path $toolsDir 'build.ps1') -TestMode -Version $Version -UpdateBaseUrl $BaseUrl -UpdateManifestUrl $manifestUrl | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'build failed' }

$setup = Join-Path $dist ('VMLH-Setup-Test-' + $Version + '.exe')
$update = Join-Path $dist 'update.txt'
if (-not (Test-Path $setup)) { throw "setup not found: $setup" }
if (-not (Test-Path $update)) { throw "update.txt not found: $update" }

$lines = Get-Content $update
$values = @{}
foreach ($line in $lines) {
    if ($line -match '^([^=]+)=(.*)$') { $values[$Matches[1].Trim()] = $Matches[2].Trim() }
}
$failures = @()
$expectedUrl = $BaseUrl.TrimEnd('/') + '/' + (Split-Path -Leaf $setup)
$expectedHash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLowerInvariant()
if ($values['version'] -ne $Version) { $failures += ('version mismatch: ' + $values['version']) }
if ($values['url'] -ne $expectedUrl) { $failures += ('url mismatch: ' + $values['url']) }
if ($values['sha256'] -ne $expectedHash) { $failures += ('sha256 mismatch: ' + $values['sha256']) }
if (-not $values['notes']) { $failures += 'notes is empty' }
if (-not $values['published']) { $failures += 'published is empty' }

Write-Host ('Update manifest: ' + $update)
Write-Host ('  version: ' + $values['version'])
Write-Host ('  url: ' + $values['url'])
Write-Host ('  sha256: ' + $values['sha256'])
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAIL: ' + $failure) }
    exit 1
}
Write-Host 'PASS: update manifest matches the generated setup.'
exit 0
