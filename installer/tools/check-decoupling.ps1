param(
    [string]$InstallerDir = ''
)
$ErrorActionPreference = 'Stop'
if (-not $InstallerDir) { $InstallerDir = Split-Path -Parent $PSScriptRoot }
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$failures = @()
$scanned = @()

$files = @(Get-ChildItem $InstallerDir -Recurse -File -Include '*.iss','*.ps1','*.md' |
    Where-Object { $_.Name -ne 'check-decoupling.ps1' -and $_.FullName -notmatch '\\\.tools\\' -and $_.FullName -notmatch '\\obj\\' -and $_.FullName -notmatch '\\generated\\' })
foreach ($file in $files) {
    $scanned += $file.FullName
    $text = Get-Content $file.FullName -Raw
    if ($text -match 'vmlh[-_]core|crates[\\/]+vmlh|Cargo\.toml') {
        $failures += ($file.FullName + ' references core workspace files')
    }
}
if ($scanned.Count -eq 0) { $failures += 'No installer source files were scanned.' }

$cargoPath = Join-Path $repoRoot 'Cargo.toml'
if (Test-Path $cargoPath) {
    $cargo = Get-Content $cargoPath -Raw
    if ($cargo -match 'installer') { $failures += 'Cargo.toml references the installer directory.' }
} else {
    $failures += 'Cargo.toml not found.'
}

Write-Host ('Scanned {0} installer source files.' -f $scanned.Count)
foreach ($file in $scanned) { Write-Host ('  ' + $file) }
if ($failures.Count -gt 0) {
    Write-Host ''
    foreach ($failure in $failures) { Write-Host ('FAIL: ' + $failure) }
    exit 1
}
Write-Host 'PASS: installer sources are decoupled from the Rust core.'
exit 0
