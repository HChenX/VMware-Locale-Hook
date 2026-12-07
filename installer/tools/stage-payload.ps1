param(
    [string]$RuntimeDir = '',
    [string]$RuntimeDir32 = '',
    [string]$PacksDir = '',
    [string]$OutDir = '',
    [string]$Version = '',
    [string]$ManifestPath = ''
)
$ErrorActionPreference = 'Stop'

$toolsDir = $PSScriptRoot
$installerDir = Split-Path -Parent $toolsDir
$repoRoot = Split-Path -Parent $installerDir

if (-not $PacksDir) { $PacksDir = Join-Path $repoRoot 'packs' }
if (-not $OutDir) { $OutDir = Join-Path $installerDir 'obj\payload' }
if (-not $ManifestPath) { $ManifestPath = Join-Path (Split-Path -Parent $OutDir) 'payload-manifest.json' }
if (-not $Version) {
    $versionFile = Join-Path $installerDir 'version.txt'
    if (-not (Test-Path $versionFile)) { throw "Version file not found: $versionFile" }
    $Version = (Get-Content $versionFile -Raw).Trim()
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Invalid version '$Version'; expected major.minor.patch with digits only."
}
$PacksDir = (Resolve-Path $PacksDir).Path

function Get-PeMachine([string]$Path) {
    $stream = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
    try {
        $reader = New-Object System.IO.BinaryReader($stream)
        $stream.Position = 0x3C
        $peOffset = $reader.ReadInt32()
        $stream.Position = $peOffset
        $signature = $reader.ReadUInt32()
        if ($signature -ne [uint32]0x00004550) {
            throw ("not a PE file: $Path")
        }
        return [int]$reader.ReadUInt16()
    } finally {
        $stream.Dispose()
    }
}

function Assert-Arch([string]$Path, [int]$Machine, [string]$Expected) {
    $actual = Get-PeMachine $Path
    if ($actual -ne $Machine) {
        throw ("$Path is not {2} (PE machine 0x{0:X4}, expected 0x{1:X4})." -f $actual, $Machine, $Expected)
    }
}

function Copy-PayloadFile([string]$Source, [string]$Relative) {
    $destination = Join-Path $OutDir $Relative
    $parent = Split-Path -Parent $destination
    if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
    Copy-Item $Source $destination -Force
}

function Find-HookDll([string]$Directory) {
    foreach ($name in @('vmlh-hook.dll', 'vmlh_hook.dll')) {
        $candidate = Join-Path $Directory $name
        if (Test-Path $candidate) { return $candidate }
    }
    throw "Hook DLL (vmlh-hook.dll or vmlh_hook.dll) not found in $Directory"
}

$runtimeCandidates = @(
    'target\x86_64-pc-windows-gnu\release',
    'target\x86_64-pc-windows-gnu\debug',
    'target\release',
    'target\debug',
    'build\runtime'
)
if (-not $RuntimeDir) {
    foreach ($candidate in $runtimeCandidates) {
        $full = Join-Path $repoRoot $candidate
        if ((Test-Path (Join-Path $full 'vmlh-run.exe')) -and (Test-Path (Join-Path $full 'vmlh.exe'))) {
            $RuntimeDir = $full
            break
        }
    }
}
if (-not $RuntimeDir) {
    throw 'No runtime build found. Run scripts/build-gnu.ps1 -Release first or pass -RuntimeDir.'
}
$RuntimeDir = (Resolve-Path $RuntimeDir).Path
foreach ($name in @('vmlh.exe', 'vmlh-run.exe')) {
    if (-not (Test-Path (Join-Path $RuntimeDir $name))) { throw "$name not found in $RuntimeDir" }
}
$hook = Find-HookDll $RuntimeDir

# VMware Workstation 25H2 is a 32-bit application, so the payload must carry a
# matching 32-bit launcher and hook DLL.
$runtimeCandidates32 = @(
    'target/i686-pc-windows-msvc/release',
    'target/i686-pc-windows-msvc/debug',
    'target/i686-pc-windows-gnu/release',
    'target/i686-pc-windows-gnu/debug'
)
if (-not $RuntimeDir32) {
    foreach ($candidate in $runtimeCandidates32) {
        $full = Join-Path $repoRoot $candidate
        if ((Test-Path (Join-Path $full 'vmlh-run.exe')) -and (Test-Path (Join-Path $full 'vmlh_hook.dll'))) {
            $RuntimeDir32 = $full
            break
        }
    }
}
if (-not $RuntimeDir32) {
    throw 'No 32-bit runtime build found. Run scripts/build-gnu.ps1 (which builds both architectures) or pass -RuntimeDir32.'
}
$RuntimeDir32 = (Resolve-Path $RuntimeDir32).Path
if (-not (Test-Path (Join-Path $RuntimeDir32 'vmlh-run.exe'))) { throw "vmlh-run.exe not found in $RuntimeDir32" }
$hook32 = Find-HookDll $RuntimeDir32
if ($RuntimeDir -like '*\debug') {
    Write-Host 'WARNING: staging a debug runtime; release builds should use target\x86_64-pc-windows-gnu\release.'
}

if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
if (Test-Path $ManifestPath) { Remove-Item $ManifestPath -Force }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-PayloadFile (Join-Path $RuntimeDir 'vmlh.exe') 'vmlh.exe'
Copy-PayloadFile (Join-Path $RuntimeDir 'vmlh-run.exe') 'vmlh-run.exe'
Copy-PayloadFile $hook 'vmlh-hook.dll'
Copy-PayloadFile (Join-Path $RuntimeDir32 'vmlh-run.exe') 'vmlh-run32.exe'
Copy-PayloadFile $hook32 'vmlh-hook32.dll'
Assert-Arch (Join-Path $OutDir 'vmlh.exe') 0x8664 'x64'
Assert-Arch (Join-Path $OutDir 'vmlh-run.exe') 0x8664 'x64'
Assert-Arch (Join-Path $OutDir 'vmlh-hook.dll') 0x8664 'x64'
Assert-Arch (Join-Path $OutDir 'vmlh-run32.exe') 0x014c 'x86'
Assert-Arch (Join-Path $OutDir 'vmlh-hook32.dll') 0x014c 'x86'

$packDirs = @(Get-ChildItem $PacksDir -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'pack.json') } | Sort-Object Name)
if ($packDirs.Count -eq 0) { throw "No language packs found in $PacksDir" }
$packNames = @($packDirs | ForEach-Object { $_.Name })
if ($packNames -notcontains 'zh_CN') { throw 'The zh_CN language pack is required (the launcher default locale).' }

$packSummaries = @()
foreach ($packDir in $packDirs) {
    $name = $packDir.Name
    $packJsonPath = Join-Path $packDir.FullName 'pack.json'
    $manifest = Get-Content $packJsonPath -Raw | ConvertFrom-Json
    if (-not $manifest.id -or -not $manifest.locale) { throw "pack.json in $name is missing id or locale" }
    if ($manifest.locale -ne $name) { throw "pack.json locale '$($manifest.locale)' does not match directory '$name'" }
    if ($manifest.resources -and $manifest.resources.PSObject.Properties.Count -gt 0) {
        throw "Pack '$name' declares resources; release payloads must not ship VMware-derived resource DLLs."
    }

    $destPack = Join-Path $OutDir ('packs\' + $name)
    New-Item -ItemType Directory -Force -Path $destPack | Out-Null
    Copy-PayloadFile $packJsonPath ('packs\' + $name + '\pack.json')

    $glossary = Join-Path $packDir.FullName 'glossary.json'
    if (Test-Path $glossary) { Copy-PayloadFile $glossary ('packs\' + $name + '\glossary.json') }

    $textMap = Join-Path $packDir.FullName 'text-map.json'
    if (Test-Path $textMap) {
        Copy-PayloadFile $textMap ('packs\' + $name + '\text-map.json')
    } else {
        Write-Host ("WARNING: pack '{0}' has no text-map.json; legacy UI text will not be translated." -f $name)
    }

    $rawVmsg = Join-Path $packDir.FullName 'vmware.vmsg'
    if (Test-Path $rawVmsg) { Copy-PayloadFile $rawVmsg ('packs\' + $name + '\vmware.vmsg') }

    $stringsDir = Join-Path $packDir.FullName 'strings'
    $stringFiles = @()
    if (Test-Path $stringsDir) {
        $stringFiles = @(Get-ChildItem $stringsDir -Recurse -File -Filter '*.jsonl' | Sort-Object FullName)
    }
    if ($stringFiles.Count -eq 0 -and -not (Test-Path $rawVmsg)) {
        throw "Pack '$name' has neither strings/*.jsonl nor vmware.vmsg."
    }
    foreach ($file in $stringFiles) {
        $relative = $file.FullName.Substring($stringsDir.Length).TrimStart('\')
        Copy-PayloadFile $file.FullName ('packs\' + $name + '\strings\' + $relative)
    }

    $resourcesDir = Join-Path $packDir.FullName 'resources'
    if (Test-Path $resourcesDir) {
        $resourceFiles = @(Get-ChildItem $resourcesDir -Recurse -File -ErrorAction SilentlyContinue)
        if ($resourceFiles.Count -gt 0) {
            Write-Host ("WARNING: pack '{0}' has a resources directory with {1} file(s); it will not be packaged." -f $name, $resourceFiles.Count)
        }
    }

    $packSummaries += [pscustomobject]@{
        id = $name
        locale = $manifest.locale
        displayName = $manifest.displayName
        version = $manifest.version
        strings = $stringFiles.Count
        hasTextMap = (Test-Path $textMap)
    }
}

$forbidden = @(Get-ChildItem $OutDir -Recurse -File | Where-Object {
    $_.Name -match '^vmui-.*\.dll$' -or $_.Name -match '^vmappsdk-.*\.dll$' -or $_.Name -eq 'vmlh-hook-harness.exe'
})
if ($forbidden.Count -gt 0) {
    throw ('Forbidden files in payload: ' + (($forbidden | ForEach-Object { $_.FullName }) -join ', '))
}

$files = @(Get-ChildItem $OutDir -Recurse -File | Sort-Object FullName | ForEach-Object {
    $relative = $_.FullName.Substring($OutDir.Length).TrimStart('\')
    [pscustomobject]@{
        path = $relative
        size = $_.Length
        sha256 = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
})

$builder = New-Object System.Text.StringBuilder
foreach ($file in $files) { [void]$builder.Append($file.path).Append([char]0).Append($file.sha256).Append([char]10) }
$sha = [System.Security.Cryptography.SHA256]::Create()
try {
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($builder.ToString())
    $payloadId = ([System.BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-', '').ToLowerInvariant()
} finally {
    $sha.Dispose()
}

$totalSize = ($files | Measure-Object -Property size -Sum).Sum
if (-not $totalSize) { $totalSize = 0 }
$manifestObject = [pscustomobject]@{
    schema = 1
    product = 'VMware-Locale-Hook'
    version = $Version
    payloadId = $payloadId
    totalSize = [int64]$totalSize
    fileCount = $files.Count
    runtimeDir = $RuntimeDir
    runtimeDir32 = $RuntimeDir32
    packsDir = $PacksDir
    stagedAt = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
    packs = $packSummaries
    files = $files
}
$manifestDir = Split-Path -Parent $ManifestPath
if (-not (Test-Path $manifestDir)) { New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null }
$manifestObject | ConvertTo-Json -Depth 8 | Set-Content -Path $ManifestPath -Encoding UTF8

Write-Host ("Payload staged: {0} files, {1:N2} MB -> {2}" -f $files.Count, ($totalSize / 1MB), $OutDir)
Write-Host ("Payload ID: {0}" -f $payloadId)
Write-Host ("Manifest: {0}" -f $ManifestPath)
foreach ($pack in $packSummaries) {
    Write-Host ("  pack {0} ({1}) strings={2} textMap={3}" -f $pack.id, $pack.version, $pack.strings, $pack.hasTextMap)
}
Write-Output $ManifestPath
