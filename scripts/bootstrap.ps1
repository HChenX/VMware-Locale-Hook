param(
    [switch]$SkipVisualStudio
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Ensure-Rust {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (-not (Test-Path $cargo)) {
        Write-Host 'Installing Rust (stable MSVC toolchain)...'
        $rustup = Join-Path $env:TEMP 'rustup-init.exe'
        if (-not (Test-Path $rustup)) {
            Invoke-WebRequest 'https://win.rustup.rs/x86_64' -OutFile $rustup -UseBasicParsing
        }
        & $rustup -y --default-toolchain stable-x86_64-pc-windows-msvc --profile minimal --no-modify-path
        if ($LASTEXITCODE -ne 0) { throw 'Rust installation failed.' }
    }
    $env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH
    & cargo -V
    if ($LASTEXITCODE -ne 0) { throw 'cargo is not available.' }
}

function Ensure-Msvc {
    if ($SkipVisualStudio) { return }
    $vsRoot = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\2022\BuildTools'
    $tools = Join-Path $vsRoot 'VC\Tools\MSVC'
    if (Test-Path $tools) { return }
    Write-Host 'Installing Visual Studio Build Tools (C++ workload)...'
    $vs = Join-Path $env:TEMP 'vs_BuildTools.exe'
    if (-not (Test-Path $vs)) {
        Invoke-WebRequest 'https://aka.ms/vs/17/release/vs_BuildTools.exe' -OutFile $vs -UseBasicParsing
    }
    Start-Process -FilePath $vs -ArgumentList @(
        '--quiet', '--wait', '--norestart', '--nocache',
        '--add', 'Microsoft.VisualStudio.Workload.VCTools', '--includeRecommended'
    ) -Wait
    if (-not (Test-Path $tools)) { throw 'MSVC toolchain installation failed or was cancelled.' }
}

Ensure-Rust
Ensure-Msvc
Write-Host 'Toolchain ready. Run ./scripts/build.ps1 next.'
