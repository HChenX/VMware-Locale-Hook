param(
    [switch]$Release,
    [string]$MingwRoot = $env:VMLH_MINGW_ROOT
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $MingwRoot) {
    $gcc = Get-Command 'x86_64-w64-mingw32-gcc.exe' -ErrorAction SilentlyContinue
    if ($gcc) { $MingwRoot = Split-Path -Parent $gcc.Source }
}
if (-not $MingwRoot) {
    throw 'MinGW-w64 not found. Set VMLH_MINGW_ROOT or pass -MingwRoot <bin directory>.'
}
$gcc = Join-Path $MingwRoot 'x86_64-w64-mingw32-gcc.exe'
$ar = Join-Path $MingwRoot 'ar.exe'
if (-not (Test-Path $gcc) -or -not (Test-Path $ar)) {
    throw "MinGW-w64 is incomplete under $MingwRoot"
}

$tmp = Join-Path $root 'target\tmp'
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$env:TEMP = $tmp
$env:TMP = $tmp
$env:PATH = $MingwRoot + ';' + (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH
$env:CC_x86_64_pc_windows_gnu = $gcc
$env:AR_x86_64_pc_windows_gnu = $ar
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $gcc
$env:RUSTFLAGS = '-C target-feature=+crt-static'

$target = 'x86_64-pc-windows-gnu'
if ($Release) {
    cargo +stable-x86_64-pc-windows-gnu build --release --target $target
    $out = Join-Path $root "target\$target\release"
} else {
    cargo +stable-x86_64-pc-windows-gnu build --target $target
    $out = Join-Path $root "target\$target\debug"
}
if ($LASTEXITCODE -ne 0) { throw ('cargo build failed with exit code ' + $LASTEXITCODE) }
Write-Host ''
Write-Host ('Artifacts in ' + $out)
Get-ChildItem $out -Filter 'vmlh*' | Where-Object { -not $_.PSIsContainer } | ForEach-Object { '  ' + $_.Name }
