param(
    [string]$Locale = 'zh_CN',
    [string]$Pack = '',
    [int]$WaitSeconds = 20
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Resolve-InstallDir {
    foreach ($key in @('HKLM:\SOFTWARE\VMware, Inc.\VMware Workstation', 'HKLM:\SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation')) {
        try {
            $value = (Get-ItemProperty -Path $key -ErrorAction Stop).InstallPath
            if ($value) {
                $candidate = $value.TrimEnd('\', '/')
                if (Test-Path (Join-Path $candidate 'vmware.exe')) { return $candidate }
            }
        } catch { }
    }
    throw 'VMware Workstation installation not found in the registry.'
}

function Resolve-Binary([string]$name) {
    foreach ($key in @('HKCU:\Software\VMwareLocaleHook', 'HKLM:\Software\VMwareLocaleHook', 'HKLM:\Software\WOW6432Node\VMwareLocaleHook')) {
        try {
            $installed = (Get-ItemProperty -Path $key -ErrorAction Stop).InstallDir
            if ($installed) {
                $candidate = Join-Path $installed $name
                if (Test-Path $candidate) { return $candidate }
            }
        } catch { }
    }
    foreach ($programs in @('VMware Locale Hook', 'VMLH')) {
        $candidate = Join-Path (Join-Path $env:LOCALAPPDATA 'Programs') (Join-Path $programs $name)
        if (Test-Path $candidate) { return $candidate }
    }
    foreach ($profile in @('x86_64-pc-windows-gnu\release', 'x86_64-pc-windows-gnu\debug', 'release', 'debug')) {
        $candidate = Join-Path $root (Join-Path ('target\' + $profile) $name)
        if (Test-Path $candidate) { return $candidate }
    }
    throw ('missing ' + $name + '; run ./scripts/build-gnu.ps1 first')
}

# Prefer a staged payload: it mirrors the installed layout (x64 entry point plus
# the 32-bit sibling), so delegation and 32-bit injection are exercised too.
$staged = $null
$stageScript = Join-Path $root 'installer/tools/stage-payload.ps1'
if (Test-Path $stageScript) {
    try {
        & $stageScript -OutDir (Join-Path $root 'build/payload') -ManifestPath (Join-Path $root 'build/payload-manifest.json') | Out-Null
        if (Test-Path (Join-Path $root 'build/payload/vmlh-run.exe')) { $staged = Join-Path $root 'build/payload' }
    } catch {
        Write-Host ('WARNING: payload staging failed; falling back to the build output: ' + $_.Exception.Message)
    }
}

$install = Resolve-InstallDir
$messages = Join-Path $install 'messages'
$vmlh = if ($staged) { Join-Path $staged 'vmlh.exe' } else { Resolve-Binary 'vmlh.exe' }
$runner = if ($staged) { Join-Path $staged 'vmlh-run.exe' } else { Resolve-Binary 'vmlh-run.exe' }
$reference = Join-Path $root 'reference.json'
$packPath = if ($Pack) { (Resolve-Path $Pack).Path } elseif ($staged) { Join-Path $staged ('packs/' + $Locale) } else { (Resolve-Path (Join-Path $root ('packs/' + $Locale))).Path }

$before = Get-ChildItem $messages -Recurse -File | Get-FileHash -Algorithm SHA256 | Sort-Object Path | ConvertTo-Json -Compress
if (-not (Test-Path $reference)) {
    & $vmlh extract --out $reference
    if ($LASTEXITCODE -ne 0) { throw 'extract failed' }
}
& $vmlh check --pack $packPath --reference $reference
if ($LASTEXITCODE -ne 0) { throw 'check failed' }
& $vmlh build --pack $packPath --reference $reference --out (Join-Path $root 'build\smoke.vmsg')
if ($LASTEXITCODE -ne 0) { throw 'build failed' }

$logDir = Join-Path $env:LOCALAPPDATA 'VMwareLocaleHook\logs'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$existing = @(Get-ChildItem $logDir -Filter 'hook-*.jsonl' -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
$launcher = Start-Process -FilePath $runner -ArgumentList @('--locale', $Locale, '--pack', $packPath) -PassThru
Start-Sleep -Seconds $WaitSeconds

$newLogs = @(Get-ChildItem $logDir -Filter 'hook-*.jsonl' -ErrorAction SilentlyContinue | Where-Object { $existing -notcontains $_.Name })
$redirects = @()
foreach ($log in $newLogs) { $redirects += Select-String -Path $log.FullName -Pattern 'redirect_create_file.*messages.*vmware.vmsg' -ErrorAction SilentlyContinue }
Get-Process vmware -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if (-not $redirects) { throw 'assertion failed: vmsg redirect not observed' }
Write-Host ('redirects observed: ' + $redirects.Count)

$after = Get-ChildItem $messages -Recurse -File | Get-FileHash -Algorithm SHA256 | Sort-Object Path | ConvertTo-Json -Compress
if ($before -ne $after) { throw 'installation directory contents changed' }
Write-Host 'installation directory unchanged'
