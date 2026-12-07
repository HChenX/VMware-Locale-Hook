param(
    [switch]$Release,
    [string]$MingwRoot = $env:VMLH_MINGW_ROOT,
    [string]$MingwRoot32 = $env:VMLH_MINGW_ROOT32
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Resolve-Mingw([string]$Root, [string]$Triple) {
    if (-not $Root) {
        $gcc = Get-Command ($Triple + '-gcc.exe') -ErrorAction SilentlyContinue
        if ($gcc) { $Root = Split-Path -Parent $gcc.Source }
    }
    if (-not $Root) {
        throw ('MinGW-w64 for ' + $Triple + ' not found. Set VMLH_MINGW_ROOT / VMLH_MINGW_ROOT32 or pass -MingwRoot / -MingwRoot32.')
    }
    $gcc = Join-Path $Root ($Triple + '-gcc.exe')
    $ar = Join-Path $Root ($Triple + '-ar.exe')
    if (-not (Test-Path $ar)) { $ar = Join-Path $Root 'ar.exe' }
    if (-not (Test-Path $gcc) -or -not (Test-Path $ar)) {
        throw ('MinGW-w64 is incomplete under ' + $Root + ' (need ' + $Triple + '-gcc.exe and an ar.exe).')
    }
    return [pscustomobject]@{ Root = (Resolve-Path $Root).Path; Gcc = $gcc; Ar = $ar }
}

$toolchain64 = Resolve-Mingw $MingwRoot 'x86_64-w64-mingw32'
$toolchain32 = $null
try {
    $toolchain32 = Resolve-Mingw $MingwRoot32 'i686-w64-mingw32'
} catch {
    Write-Host ('WARNING: ' + $_.Exception.Message)
    Write-Host 'WARNING: only the 64-bit runtime will be built; the installer payload needs both.'
}

$tmp = Join-Path $root 'target/tmp'
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$env:TEMP = $tmp
$env:TMP = $tmp
$env:PATH = $toolchain64.Root + ';' + (Join-Path $env:USERPROFILE '.cargo/bin') + ';' + $env:PATH
if ($toolchain32) { $env:PATH = $toolchain32.Root + ';' + $env:PATH }

# Toolchain selection is per target, not per run: cargo also builds host (x64)
# build scripts while targeting i686, and those must link with the 64-bit compiler.
$env:CC_x86_64_pc_windows_gnu = $toolchain64.Gcc
$env:AR_x86_64_pc_windows_gnu = $toolchain64.Ar
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $toolchain64.Gcc
if ($toolchain32) {
    $env:CC_i686_pc_windows_gnu = $toolchain32.Gcc
    $env:AR_i686_pc_windows_gnu = $toolchain32.Ar
    $env:CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER = $toolchain32.Gcc
}
$env:RUSTFLAGS = '-C target-feature=+crt-static'

function Build-Target([string]$Triple) {
    $arguments = @('+stable-x86_64-pc-windows-gnu', 'build')
    if ($Release) { $arguments += '--release' }
    $arguments += @('--target', $Triple)
    & cargo @arguments
    if ($LASTEXITCODE -ne 0) { throw ('cargo build failed for ' + $Triple + ' with exit code ' + $LASTEXITCODE) }

    $profile = if ($Release) { 'release' } else { 'debug' }
    $out = Join-Path $root ('target/' + $Triple + '/' + $profile)
    Write-Host ''
    Write-Host ('Artifacts in ' + $out)
    Get-ChildItem $out -Filter 'vmlh*' -File | ForEach-Object { '  ' + $_.Name }
}

Build-Target 'x86_64-pc-windows-gnu'
if ($toolchain32) { Build-Target 'i686-pc-windows-gnu' }
