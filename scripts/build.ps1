param(
    [switch]$Release = $true
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH

if ($Release) {
    cargo build --release
} else {
    cargo build
}

$out = if ($Release) { Join-Path $root 'target\release' } else { Join-Path $root 'target\debug' }
Write-Host ''
Write-Host 'Artifacts:'
Get-ChildItem $out -Filter 'vmlh*' | ForEach-Object { '  ' + $_.FullName }
