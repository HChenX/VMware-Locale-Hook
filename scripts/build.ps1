# Release is the default; pass -Release:$false to build a debug binary.
param(
    [switch]$Release = $true
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH

function Build-Target([string]$Target, [bool]$AsRelease) {
    $arguments = @('build')
    if ($AsRelease) { $arguments += '--release' }
    $where = ''
    if ($Target) {
        $arguments += @('--target', $Target)
        $where = ' --target ' + $Target
    }
    & cargo @arguments
    if ($LASTEXITCODE -ne 0) { throw ('cargo build' + $where + ' failed with exit code ' + $LASTEXITCODE) }

    $out = Join-Path $root 'target'
    if ($Target) { $out = Join-Path $out $Target }
    $out = Join-Path $out $(if ($AsRelease) { 'release' } else { 'debug' })
    Write-Host ''
    Write-Host ('Artifacts in ' + $out)
    Get-ChildItem $out -Filter 'vmlh*' -File | ForEach-Object { '  ' + $_.FullName }
}

# Workstation 25H2 is a 32-bit application, so the release payload needs both
# architectures. The 64-bit runtime is the entry point; the 32-bit one is used
# when vmware.exe is 32-bit.
Build-Target '' ([bool]$Release)
$targets = (& rustup target list --installed) -join ' '
if ($targets -match 'i686-pc-windows-msvc') {
    Build-Target 'i686-pc-windows-msvc' ([bool]$Release)
} else {
    Write-Host ''
    Write-Host 'WARNING: the i686-pc-windows-msvc target is not installed; only the 64-bit runtime was built.'
    Write-Host 'WARNING: run "rustup target add i686-pc-windows-msvc" to build the 32-bit runtime the installer needs.'
}
