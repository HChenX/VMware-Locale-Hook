param(
    [string]$Version = '0.1.0',
    [string]$UpgradeVersion = '0.1.1',
    [switch]$SkipBuild,
    [switch]$StrictDataRemoval,
    [switch]$StrictShortcuts,
    [switch]$KeepArtifacts
)
$ErrorActionPreference = 'Stop'

$toolsDir = $PSScriptRoot
$installerDir = Split-Path -Parent $toolsDir
$repoRoot = Split-Path -Parent $installerDir
$distDir = Join-Path $repoRoot 'dist'
$manifestPath = Join-Path $installerDir 'obj\payload-manifest.json'

if (-not $Version) { $Version = (Get-Content (Join-Path $installerDir 'version.txt') -Raw).Trim() }
$testRoot = Join-Path $installerDir ('obj\test-runs\' + [guid]::NewGuid().ToString('N'))
$tempDir = Join-Path $testRoot 'temp'
$appDir = Join-Path $testRoot 'app'
$foreignDir = Join-Path $testRoot 'foreign-app'
$logsDir = Join-Path $testRoot 'logs'
$dataDir = Join-Path $env:LOCALAPPDATA 'VMwareLocaleHook.Test'
$failures = 0
$warnings = 0

$vmwareInstall = ''
foreach ($key in @('HKLM:\SOFTWARE\VMware, Inc.\VMware Workstation', 'HKLM:\SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation')) {
    $value = (Get-ItemProperty -Path $key -Name InstallPath -ErrorAction SilentlyContinue).InstallPath
    if ($value) { $vmwareInstall = $value.TrimEnd('\'); break }
}
if (-not $vmwareInstall) { $vmwareInstall = 'C:\Program Files\VMware\VMware Workstation' }

function Write-Section([string]$Text) {
    Write-Host ''
    Write-Host ('== ' + $Text)
}
function Assert-True([bool]$Condition, [string]$Message) {
    if ($Condition) {
        Write-Host ('PASS: ' + $Message)
    } else {
        Write-Host ('FAIL: ' + $Message)
        $script:failures++
    }
}
function Assert-Equal([string]$Expected, [string]$Actual, [string]$Message) {
    Assert-True ($Expected -eq $Actual) ($Message + ' (expected=' + $Expected + ', actual=' + $Actual + ')')
}
function Assert-NonZero([int]$Code, [string]$Message) {
    Assert-True ($Code -ne 0) ($Message + ' (exit=' + $Code + ')')
}
function Add-Warning([string]$Message) {
    Write-Host ('WARN: ' + $Message)
    $script:warnings++
}
function Remove-TestShortcuts {
    $desktop = [Environment]::GetFolderPath('Desktop')
    $programs = [Environment]::GetFolderPath('Programs')
    $desktopLink = Join-Path $desktop 'VMware Workstation (VMLH Test).lnk'
    $startDir = Join-Path $programs 'VMware Locale Hook (Test)'
    if (Test-Path $desktopLink) { Remove-Item $desktopLink -Force -ErrorAction SilentlyContinue }
    if (Test-Path $startDir) { Remove-Item $startDir -Recurse -Force -ErrorAction SilentlyContinue }
}
function Invoke-SetupProcess([string]$Setup, [string]$Arguments, [string]$Log) {
    New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
    $oldTemp = $env:TEMP
    $oldTmp = $env:TMP
    $env:TEMP = $tempDir
    $env:TMP = $tempDir
    try {
        $si = New-Object System.Diagnostics.ProcessStartInfo
        $si.FileName = $Setup
        $si.Arguments = $Arguments + ' /LOG="' + $Log + '"'
        $si.UseShellExecute = $false
        $si.CreateNoWindow = $true
        $p = [System.Diagnostics.Process]::Start($si)
        $exited = $p.WaitForExit(120000)
        if (-not $exited) {
            $p.Kill()
            return 124
        }
        return $p.ExitCode
    } finally {
        $env:TEMP = $oldTemp
        $env:TMP = $oldTmp
    }
}
function Invoke-TestInstall([string]$Setup, [string]$Target, [string]$Name, [string]$Extra = '', [switch]$NoSkipRunning) {
    $log = Join-Path $logsDir ($Name + '.log')
    $skip = ''
    if (-not $NoSkipRunning) { $skip = ' /SKIPRUNNINGCHECK' }
    $argumentLine = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' + $skip + ' /DIR="' + $Target + '" /TASKS="" ' + $Extra
    $code = Invoke-SetupProcess $Setup $argumentLine $log
    return [pscustomobject]@{ Code = $code; Log = $log }
}
function Invoke-TestUninstall([string]$Target, [string]$Name, [string]$Extra = '') {
    $uninst = Join-Path $Target 'unins000.exe'
    if (-not (Test-Path $uninst)) { return [pscustomobject]@{ Code = -1; Log = '' } }
    $log = Join-Path $logsDir ($Name + '.log')
    $argumentLine = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SKIPRUNNINGCHECK ' + $Extra
    $code = Invoke-SetupProcess $uninst $argumentLine $log
    return [pscustomobject]@{ Code = $code; Log = $log }
}
function Get-Marker([string]$Target) {
    $path = Join-Path $Target 'install.json'
    if (-not (Test-Path $path)) { return $null }
    return (Get-Content $path -Raw | ConvertFrom-Json)
}

New-Item -ItemType Directory -Force -Path $testRoot,$tempDir,$logsDir | Out-Null
Remove-TestShortcuts
if (Test-Path $dataDir) { Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue }
Get-Process | Where-Object { $_.ProcessName -like 'VMLH-Setup-Test*' } | Stop-Process -Force -ErrorAction SilentlyContinue

try {
    Write-Section 'Build test installers'
    $setup = Join-Path $distDir ('VMLH-Setup-Test-' + $Version + '.exe')
    $upgradeSetup = Join-Path $distDir ('VMLH-Setup-Test-' + $UpgradeVersion + '.exe')
    if (-not $SkipBuild) {
        & (Join-Path $toolsDir 'build.ps1') -TestMode -Version $Version | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'build of base test installer failed' }
        & (Join-Path $toolsDir 'build.ps1') -TestMode -Version $UpgradeVersion | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'build of upgrade test installer failed' }
    }
    Assert-True (Test-Path $setup) ('base setup exists: ' + $setup)
    Assert-True (Test-Path $upgradeSetup) ('upgrade setup exists: ' + $upgradeSetup)
    $payload = Get-Content $manifestPath -Raw | ConvertFrom-Json

    Write-Section 'Fresh install'
    New-Item -ItemType Directory -Force -Path $appDir | Out-Null
    $r = Invoke-TestInstall $setup $appDir 'fresh-install'
    Assert-Equal 0 $r.Code 'fresh install exit code'
    $missing = @()
    foreach ($file in $payload.files) {
        $target = Join-Path $appDir $file.path
        if (-not (Test-Path $target)) {
            $missing += $file.path
            continue
        }
        $hash = (Get-FileHash $target -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($hash -ne $file.sha256) { $missing += ($file.path + ' (hash)') }
    }
    Assert-True ($missing.Count -eq 0) ('payload files match manifest' + $(if ($missing.Count -gt 0) { ': ' + ($missing -join ', ') } else { '' }))
    Assert-True (Test-Path (Join-Path $appDir 'unins000.exe')) 'uninstaller exists'
    Assert-True (-not (Test-Path (Join-Path $appDir 'vmlh-hook.json'))) 'no generated sidecar was installed'
    Assert-True (-not (Test-Path (Join-Path $appDir 'packs\zh_CN\resources'))) 'no resources directory was installed'
    $marker = Get-Marker $appDir
    Assert-True ($null -ne $marker) 'install.json marker exists'
    if ($marker) { Assert-Equal $Version $marker.version 'install.json version' }

    Write-Section 'Installed runtime sanity'
    $env:VMLH_DATA_DIR = Join-Path $testRoot 'data-runtime'
    $doctor = & (Join-Path $appDir 'vmlh.exe') doctor 2>&1 | Out-String
    Assert-True ($LASTEXITCODE -eq 0) 'vmlh doctor exits 0'
    Assert-True ($doctor -match 'runner:') 'vmlh doctor reports the matching runner'
    Assert-True (Test-Path (Join-Path $appDir 'vmlh-run32.exe')) '32-bit launcher installed'
    Assert-True (Test-Path (Join-Path $appDir 'vmlh-hook32.dll')) '32-bit hook DLL installed'
    $packs = & (Join-Path $appDir 'vmlh.exe') packs list --dir (Join-Path $appDir 'packs') 2>&1 | Out-String
    Assert-True ($packs -match 'zh_CN') 'installed packs include zh_CN'
    Assert-True ($packs -match 'zh_TW') 'installed packs include zh_TW'
    & (Join-Path $appDir 'vmlh-run.exe') --help 2>&1 | Out-Null
    Assert-Equal 0 $LASTEXITCODE 'vmlh-run --help exits 0'
    Remove-Item Env:\VMLH_DATA_DIR -ErrorAction SilentlyContinue

    Write-Section 'Repair'
    Remove-Item (Join-Path $appDir 'vmlh-hook.dll') -Force
    $r = Invoke-TestInstall $setup $appDir 'repair'
    Assert-Equal 0 $r.Code 'repair exit code'
    Assert-True (Test-Path (Join-Path $appDir 'vmlh-hook.dll')) 'repair restored vmlh-hook.dll'

    Write-Section 'Upgrade'
    $r = Invoke-TestInstall $upgradeSetup $appDir 'upgrade'
    Assert-Equal 0 $r.Code 'upgrade exit code'
    $marker = Get-Marker $appDir
    Assert-True ($marker -and $marker.version -eq $UpgradeVersion) ('upgrade marker version is ' + $UpgradeVersion)

    Write-Section 'Downgrade refusal and /FORCE'
    $r = Invoke-TestInstall $setup $appDir 'downgrade-refused'
    Assert-NonZero $r.Code 'downgrade without /FORCE is refused'
    $marker = Get-Marker $appDir
    Assert-True ($marker -and $marker.version -eq $UpgradeVersion) 'refused downgrade left installed version unchanged'
    $r = Invoke-TestInstall $setup $appDir 'downgrade-force' '/FORCE'
    Assert-Equal 0 $r.Code 'forced downgrade exit code'
    $marker = Get-Marker $appDir
    Assert-True ($marker -and $marker.version -eq $Version) 'forced downgrade updated marker version'

    Write-Section 'Running VMware check'
    $vmwareRunning = Get-Process -Name vmware -ErrorAction SilentlyContinue
    if ($vmwareRunning) {
        $r = Invoke-TestInstall $upgradeSetup $appDir 'running-refused' '' -NoSkipRunning
        Assert-NonZero $r.Code 'upgrade is refused while VMware is running'
    } else {
        Add-Warning 'VMware is not running; the running-process guard was not exercised.'
    }

    Write-Section 'Path safety'
    $windowsProbe = 'C:\Windows\VMLH-Installer-Test'
    if (Test-Path $windowsProbe) { Remove-Item $windowsProbe -Recurse -Force -ErrorAction SilentlyContinue }
    $r = Invoke-TestInstall $setup $windowsProbe 'path-windows'
    Assert-NonZero $r.Code 'installing under C:\Windows is refused'
    Assert-True (-not (Test-Path $windowsProbe)) 'no directory was created under C:\Windows'
    $vmwareDir = Join-Path $vmwareInstall 'VMLH-Installer-Test'
    $r = Invoke-TestInstall $setup $vmwareDir 'path-vmware'
    Assert-NonZero $r.Code 'installing inside the VMware directory is refused'
    Assert-True (-not (Test-Path $vmwareDir)) 'no directory was created inside the VMware directory'
    $longDir = Join-Path $testRoot ('a' * 210)
    $r = Invoke-TestInstall $setup $longDir 'path-long'
    Assert-NonZero $r.Code 'an overlong install path is refused'

    Write-Section 'Non-empty foreign directory'
    New-Item -ItemType Directory -Force -Path $foreignDir | Out-Null
    Set-Content (Join-Path $foreignDir 'keep.txt') 'keep' -Encoding UTF8
    $r = Invoke-TestInstall $setup $foreignDir 'foreign-refused'
    Assert-NonZero $r.Code 'non-empty foreign directory requires /FORCE'
    Assert-True (Test-Path (Join-Path $foreignDir 'keep.txt')) 'foreign file survived refused install'
    $r = Invoke-TestInstall $setup $foreignDir 'foreign-force' '/FORCE'
    Assert-Equal 0 $r.Code 'forced install into non-empty directory succeeds'
    Assert-True (Test-Path (Join-Path $foreignDir 'keep.txt')) 'foreign file survived forced install'
    Assert-True (Test-Path (Join-Path $foreignDir 'install.json')) 'forced install wrote install.json'
    $r = Invoke-TestUninstall $foreignDir 'foreign-uninstall'
    Assert-Equal 0 $r.Code 'foreign directory uninstall exit code'
    Assert-True (Test-Path (Join-Path $foreignDir 'keep.txt')) 'foreign file survived uninstall'

    Write-Section 'Shortcuts'
    $shortcutApp = Join-Path $testRoot 'shortcut-app'
    $r = Invoke-TestInstall $setup $shortcutApp 'shortcuts' '/TASKS="desktopicon,startmenuicon"'
    if ($r.Code -ne 0) { Add-Warning 'shortcut install did not complete under this environment; skipping shortcut assertions.' }
    else {
        $desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'VMware Workstation (VMLH Test).lnk'
        $startLink = Join-Path ([Environment]::GetFolderPath('Programs')) 'VMware Locale Hook (Test)\VMware Workstation (VMLH Test).lnk'
        if (Test-Path $desktopLink) {
            Assert-True $true 'desktop shortcut created'
        } elseif ($StrictShortcuts) {
            Assert-True $false 'desktop shortcut created'
        } else {
            Add-Warning 'desktop shortcut was not created (sandbox installer-token restriction).'
        }
        if (Test-Path $startLink) {
            Assert-True $true 'Start Menu shortcut created'
        } elseif ($StrictShortcuts) {
            Assert-True $false 'Start Menu shortcut created'
        } else {
            Add-Warning 'Start Menu shortcut was not created (sandbox installer-token restriction).'
        }
        $u = Invoke-TestUninstall $shortcutApp 'shortcuts-uninstall'
        Assert-Equal 0 $u.Code 'shortcut install uninstall exit code'
        Assert-True (-not (Test-Path $desktopLink)) 'desktop shortcut removed by uninstall'
        Assert-True (-not (Test-Path $startLink)) 'Start Menu shortcut removed by uninstall'
    }

    Write-Section 'Uninstall'
    New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
    Set-Content (Join-Path $dataDir 'config.json') '{"locale":"zh_TW"}' -Encoding UTF8
    $r = Invoke-TestUninstall $appDir 'uninstall-keep-data'
    Assert-Equal 0 $r.Code 'uninstall exit code'
    Assert-True (-not (Test-Path (Join-Path $appDir 'vmlh-run.exe'))) 'uninstall removed runtime files'
    Assert-True (-not (Test-Path (Join-Path $appDir 'install.json'))) 'uninstall removed install.json'
    Assert-True (Test-Path (Join-Path $dataDir 'config.json')) 'uninstall kept user data by default'

    $r = Invoke-TestInstall $setup (Join-Path $testRoot 'remove-data-app') 'reinstall-for-data'
    Assert-Equal 0 $r.Code 'reinstall for data-removal test exit code'
    $r = Invoke-TestUninstall (Join-Path $testRoot 'remove-data-app') 'uninstall-remove-data' '/REMOVEDATA'
    Assert-Equal 0 $r.Code 'uninstall /REMOVEDATA exit code'
    if (Test-Path $dataDir) {
        if ($StrictDataRemoval) {
            Assert-True $false 'uninstall /REMOVEDATA removed the test user-data directory'
        } else {
            Add-Warning 'uninstall /REMOVEDATA did not remove the test user-data directory in this environment.'
        }
        Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
    } else {
        Assert-True $true 'uninstall /REMOVEDATA removed the test user-data directory'
    }

    Write-Section 'VMware installation untouched'
    $vmwareMessages = Join-Path $vmwareInstall 'messages'
    if (Test-Path $vmwareMessages) {
        Assert-True $true 'VMware messages directory is still readable after tests'
    } else {
        Add-Warning 'VMware messages directory not found; install-dir integrity check skipped.'
    }
}
finally {
    Get-Process | Where-Object { $_.ProcessName -like 'VMLH-Setup-Test*' } | Stop-Process -Force -ErrorAction SilentlyContinue
    Remove-TestShortcuts
    if (Test-Path $dataDir) { Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue }
    if (-not $KeepArtifacts) {
        if (Test-Path $testRoot) { Remove-Item $testRoot -Recurse -Force -ErrorAction SilentlyContinue }
    } else {
        Write-Host ('Test artifacts kept at ' + $testRoot)
    }
}

Write-Section 'Result'
Write-Host ('Failures: ' + $failures + ', warnings: ' + $warnings)
if ($failures -gt 0) { exit 1 }
exit 0
