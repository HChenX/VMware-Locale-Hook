param(
    [string]$InnoVersion = '6.7.4',
    [string]$InnoSetupPath = '',
    [switch]$Force
)
$ErrorActionPreference = 'Stop'

$toolsDir = $PSScriptRoot
$installerDir = Split-Path -Parent $toolsDir
$toolsRoot = Join-Path $installerDir '.tools'
$cacheDir = Join-Path $toolsRoot 'cache'
$tempDir = Join-Path $toolsRoot 'temp'
$localDir = Join-Path $toolsRoot 'InnoSetup6'
$rawDir = Join-Path $toolsRoot 'InnoSetup6-raw'
$pf86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')

$downloads = @{
    '6.7.4' = @{
        Url = 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe'
        Sha256 = 'a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c'
    }
}

# ISCC does not expose its engine version without compiling a script and its
# file version resource is empty, so validate the compiler with a small probe.
function Test-IsccCompiler([string]$IsccPath) {
    if (-not $IsccPath -or -not (Test-Path $IsccPath)) { return $null }
    $compilerDir = Split-Path -Parent $IsccPath
    if (-not (Test-Path (Join-Path $compilerDir 'ISCmplr.dll'))) { return $null }
    New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
    $probe = Join-Path $tempDir ('iscc-probe-' + [guid]::NewGuid().ToString('N'))
    try {
        New-Item -ItemType Directory -Force -Path $probe | Out-Null
        $script = Join-Path $probe 'probe.iss'
        $out = Join-Path $probe 'out'
        $app = Join-Path $probe 'app'
        $lines = @(
            '[Setup]',
            'AppName=VMLH ISCC Probe',
            'AppVersion=1.0.0',
            ('DefaultDirName=' + $app),
            ('OutputDir=' + $out),
            'OutputBaseFilename=probe',
            'Uninstallable=no',
            '[Files]'
        )
        Set-Content -Path $script -Value $lines -Encoding UTF8
        $output = (& $IsccPath $script 2>&1 | Out-String)
        if ($LASTEXITCODE -ne 0) { return $null }
        if (-not (Test-Path (Join-Path $out 'probe.exe'))) { return $null }
        if ($output -match 'Compiler engine version:\s*Inno Setup\s+([0-9]+(?:\.[0-9]+)+)') {
            return [version]$Matches[1]
        }
        return $null
    } catch {
        return $null
    } finally {
        if (Test-Path $probe) { Remove-Item $probe -Recurse -Force -ErrorAction SilentlyContinue }
    }
}

function Find-Iscc {
    $candidates = @()
    if ($InnoSetupPath) { $candidates += $InnoSetupPath }
    $candidates += @(
        (Join-Path $localDir 'ISCC.exe'),
        (Join-Path $pf86 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path $pf86 'Inno Setup 7\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 7\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 7\ISCC.exe')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path $candidate)) {
            $version = Test-IsccCompiler $candidate
            if ($version -and $version -ge [version]'6.3') {
                return [pscustomobject]@{ Path = (Resolve-Path $candidate).Path; Version = $version }
            }
        }
    }
    return $null
}

$existing = Find-Iscc
if ($existing -and -not $Force) {
    Write-Host ("Using Inno Setup {0}: {1}" -f $existing.Version, $existing.Path)
    Write-Output $existing.Path
    return
}

if (-not $downloads.ContainsKey($InnoVersion)) {
    throw "Unsupported Inno Setup version '$InnoVersion'. Supported: $($downloads.Keys -join ', ')"
}
$info = $downloads[$InnoVersion]
New-Item -ItemType Directory -Force -Path $cacheDir,$tempDir | Out-Null
$installerExe = Join-Path $cacheDir ("innosetup-{0}.exe" -f $InnoVersion)

function Test-Hash([string]$Path) {
    if (-not (Test-Path $Path)) { return $false }
    $actual = (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    return $actual -eq $info.Sha256.ToLowerInvariant()
}

if (-not (Test-Hash $installerExe)) {
    Write-Host ("Downloading Inno Setup {0}..." -f $InnoVersion)
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $info.Url -OutFile $installerExe -UseBasicParsing
    if (-not (Test-Hash $installerExe)) {
        Remove-Item $installerExe -Force -ErrorAction SilentlyContinue
        throw "Inno Setup download SHA-256 mismatch for $($info.Url)"
    }
}

function Invoke-NormalInstall {
    if (Test-Path $localDir) { Remove-Item $localDir -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $localDir | Out-Null
    $log = Join-Path $toolsRoot ("inno-install-{0}.log" -f $InnoVersion)
    $oldTemp = $env:TEMP
    $oldTmp = $env:TMP
    try {
        $env:TEMP = $tempDir
        $env:TMP = $tempDir
        $arguments = @(
            '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOICONS',
            '/CURRENTUSER',
            ('/LOG=' + $log),
            ('/DIR=' + $localDir)
        )
        $process = Start-Process -FilePath $installerExe -ArgumentList $arguments -Wait -PassThru
        Write-Host ("Inno Setup installer exit code: {0}" -f $process.ExitCode)
    } catch {
        Write-Host ('Normal Inno Setup install failed: ' + $_.Exception.Message)
    } finally {
        $env:TEMP = $oldTemp
        $env:TMP = $oldTmp
    }
    $iscc = Join-Path $localDir 'ISCC.exe'
    return ((Test-Path $iscc) -and ((Test-IsccCompiler $iscc) -ne $null))
}

function Invoke-MirrorInstall {
    Write-Host 'Normal install unavailable; extracting the Inno Setup compiler files...'
    foreach ($dir in @($rawDir, $localDir)) {
        if (Test-Path $dir) { Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
    $log = Join-Path $toolsRoot ("inno-extract-{0}.log" -f $InnoVersion)
    $oldTemp = $env:TEMP
    $oldTmp = $env:TMP
    try {
        $env:TEMP = $tempDir
        $env:TMP = $tempDir
        $arguments = @(
            '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOICONS',
            '/NOREDIRECTIONGUARD', '/CURRENTUSER',
            ('/LOG=' + $log),
            ('/DIR=' + $rawDir)
        )
        $process = Start-Process -FilePath $installerExe -ArgumentList $arguments -PassThru
        $linked = @{}
        $watch = [Diagnostics.Stopwatch]::StartNew()
        # The official installer copies the compiler into the target directory
        # and only then fails in environments that block its uninstall registry
        # write, after which it rolls the files back. Hardlink each file as it
        # appears so the payload survives the rollback without copying races.
        while (-not $process.HasExited -and $watch.ElapsedMilliseconds -lt 20000) {
            try {
                foreach ($file in Get-ChildItem $rawDir -File -ErrorAction SilentlyContinue) {
                    if ($linked.ContainsKey($file.Name)) { continue }
                    $target = Join-Path $localDir $file.Name
                    try {
                        New-Item -ItemType HardLink -Path $target -Target $file.FullName -ErrorAction Stop | Out-Null
                        $linked[$file.Name] = 1
                    } catch {
                        try {
                            Copy-Item $file.FullName $target -Force -ErrorAction Stop
                            $linked[$file.Name] = 1
                        } catch { }
                    }
                }
                $languages = Join-Path $rawDir 'Languages'
                if (Test-Path $languages) {
                    $languagesOut = Join-Path $localDir 'Languages'
                    if (-not (Test-Path $languagesOut)) { New-Item -ItemType Directory -Force -Path $languagesOut | Out-Null }
                    foreach ($file in Get-ChildItem $languages -File -ErrorAction SilentlyContinue) {
                        $target = Join-Path $languagesOut $file.Name
                        if (Test-Path $target) { continue }
                        try {
                            New-Item -ItemType HardLink -Path $target -Target $file.FullName -ErrorAction Stop | Out-Null
                        } catch {
                            try { Copy-Item $file.FullName $target -Force -ErrorAction Stop } catch { }
                        }
                    }
                }
            } catch { }
        }
        if (-not $process.HasExited) {
            Write-Host 'Inno Setup installer did not exit; stopping it after extraction.'
            taskkill.exe /PID $process.Id /T /F 2>&1 | Out-Null
        }
        Start-Sleep -Milliseconds 400
    } catch {
        Write-Host ('Compiler extraction failed: ' + $_.Exception.Message)
    } finally {
        $env:TEMP = $oldTemp
        $env:TMP = $oldTmp
    }

    # Drop the installer's private temp files and uninstaller; they are not
    # needed by ISCC and only add noise to the cached tool directory.
    Get-ChildItem $localDir -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -like 'is-*.tmp' -or $_.Name -like 'unins000.*' } |
        Remove-Item -Force -ErrorAction SilentlyContinue
    if (Test-Path $rawDir) { Remove-Item $rawDir -Recurse -Force -ErrorAction SilentlyContinue }

    $iscc = Join-Path $localDir 'ISCC.exe'
    return ((Test-Path $iscc) -and ((Test-IsccCompiler $iscc) -ne $null))
}

if (Test-Path $installerExe) {
    if (-not (Invoke-NormalInstall)) {
        Invoke-MirrorInstall | Out-Null
    }
}

$found = Find-Iscc
if ($found) {
    Write-Host ("Ready: Inno Setup {0} at {1}" -f $found.Version, $found.Path)
    Write-Output $found.Path
    return
}
throw 'Unable to install or extract Inno Setup 6.3+. Download and install Inno Setup 6 manually, then rerun with -InnoSetupPath <path to ISCC.exe>.'
