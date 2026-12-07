# Developer-only quick install from a build directory.
# End users should use the VMLH-Setup installer built by installer/tools/build.ps1.
param(
    [string]$Source = '',
    [string]$Source32 = '',
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'Programs/VMLH')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Resolve-Source([string]$candidate) {
    $full = Join-Path $root $candidate
    if (Test-Path (Join-Path $full 'vmlh-run.exe')) { return $full }
    return $null
}

if (-not $Source) {
    foreach ($candidate in @('target\x86_64-pc-windows-gnu\release', 'target\x86_64-pc-windows-gnu\debug', 'target\release', 'target\debug')) {
        $resolved = Resolve-Source $candidate
        if ($resolved) { $Source = $resolved; break }
    }
} else {
    $Source = (Resolve-Path $Source).Path
    if (-not (Test-Path (Join-Path $Source 'vmlh-run.exe'))) {
        throw ('No vmlh-run.exe in ' + $Source)
    }
}
if (-not $Source) { throw 'No build found; run ./scripts/build-gnu.ps1 first.' }

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
foreach ($name in @('vmlh.exe', 'vmlh-run.exe')) {
    if (Test-Path (Join-Path $Source $name)) { Copy-Item (Join-Path $Source $name) $Destination -Force }
}
$hook = Get-ChildItem $Source -Filter 'vmlh*hook.dll' | Select-Object -First 1
if (-not $hook) { throw 'hook DLL not found in build output' }
Copy-Item $hook.FullName (Join-Path $Destination 'vmlh-hook.dll') -Force

# Workstation 25H2 is a 32-bit application and needs the matching runtime.
if (-not $Source32) {
    foreach ($candidate in @('target/i686-pc-windows-gnu/release', 'target/i686-pc-windows-gnu/debug', 'target/i686-pc-windows-msvc/release', 'target/i686-pc-windows-msvc/debug')) {
        $resolved = Resolve-Source $candidate
        if ($resolved) { $Source32 = $resolved; break }
    }
} else {
    $Source32 = (Resolve-Path $Source32).Path
}
if ($Source32) {
    Copy-Item (Join-Path $Source32 'vmlh-run.exe') (Join-Path $Destination 'vmlh-run32.exe') -Force
    $hook32 = Get-ChildItem $Source32 -Filter 'vmlh*hook.dll' | Select-Object -First 1
    if (-not $hook32) { throw ('32-bit hook DLL not found in ' + $Source32) }
    Copy-Item $hook32.FullName (Join-Path $Destination 'vmlh-hook32.dll') -Force
} else {
    Write-Host 'WARNING: no 32-bit build found; 32-bit VMware Workstation will not be localized.'
}
$packs = Join-Path $root 'packs'
if (Test-Path $packs) {
    $destinationPacks = Join-Path $Destination 'packs'
    if (Test-Path $destinationPacks) { Remove-Item $destinationPacks -Recurse -Force }
    Copy-Item $packs $Destination -Recurse -Force
}
# The runtime must not ship VMware-derived resource DLLs.
Get-ChildItem (Join-Path $Destination 'packs') -Directory -ErrorAction SilentlyContinue | ForEach-Object {
    $resources = Join-Path $_.FullName 'resources'
    if (Test-Path $resources) { Remove-Item $resources -Recurse -Force }
}

$vmware = $null
foreach ($key in @('HKLM:\SOFTWARE\VMware, Inc.\VMware Workstation', 'HKLM:\SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation')) {
    try {
        $value = (Get-ItemProperty -Path $key -ErrorAction Stop).InstallPath
        if ($value) {
            $candidate = Join-Path $value 'vmware.exe'
            if (Test-Path $candidate) { $vmware = $candidate; break }
        }
    } catch { }
}

$shortcut = Join-Path ([Environment]::GetFolderPath('Desktop')) 'VMware Workstation.lnk'
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = Join-Path $Destination 'vmlh-run.exe'
$link.WorkingDirectory = $Destination
if ($vmware) { $link.IconLocation = $vmware + ',0' }
$link.Description = 'Launch VMware Workstation with the locale hook'
$link.Save()
Write-Host ('Runtime installed to ' + $Destination)
Write-Host ('Shortcut created at ' + $shortcut)