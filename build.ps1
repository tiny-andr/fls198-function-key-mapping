#requires -Version 7
<#
.SYNOPSIS
Release-build S198 Keymapper, compile its Inno Setup installer, and refresh the
release manifest from the final artifact bytes.

.DESCRIPTION
Version has one source: keymapper/Cargo.toml ([package] version). It feeds Cargo,
the application (CARGO_PKG_VERSION + PE VERSIONINFO), ISCC (/DAppVersion) and the
installer/manifest names. This script never installs, launches, signs or uploads.

.PARAMETER Iscc
Optional path to ISCC.exe. Otherwise $env:ISCC_EXE, PATH and standard locations
are tried.
#>
[CmdletBinding()]
param(
    [string]$Iscc = ''
)

$ErrorActionPreference = 'Stop'

# ============================== PROJECT CONFIG ==============================
$repoRoot = $PSScriptRoot
$readVersion = {
    param([string]$root)
    $cargoToml = Join-Path $root 'keymapper\Cargo.toml'
    $text = Get-Content -LiteralPath $cargoToml -Raw -Encoding utf8
    $match = [regex]::Match($text, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) { throw "Cannot read [package] version from $cargoToml" }
    $match.Groups[1].Value
}
$buildExe = 'cargo'
$buildArgs = @('build', '--release', '--locked', '--manifest-path', 'keymapper\Cargo.toml')
$releaseArtifact = 'keymapper\target\release\keymapper.exe'
$issRelative = 'keymapper.iss'
$outputDir = 'dist'
$installerName = 'keymapper-Setup-v{0}-win-x64.exe'   # <product>-v<version>-<platform>-<arch>.exe; {0} = bare version
$manifestRelative = 'release\latest.json'
$updateBaseUrl = 'https://github.com/tiny-andr/fls198-function-key-mapping/releases/download'
# ============================================================================

function Find-Iscc {
    param([string]$Explicit)
    if ($Explicit) {
        if (Test-Path -LiteralPath $Explicit -PathType Leaf) { return (Resolve-Path -LiteralPath $Explicit).Path }
        throw "ISCC not found at -Iscc path: $Explicit"
    }
    if ($env:ISCC_EXE -and (Test-Path -LiteralPath $env:ISCC_EXE -PathType Leaf)) { return $env:ISCC_EXE }
    $onPath = Get-Command iscc.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    $candidates = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:USERPROFILE\InnoSetup6\ISCC.exe"
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
    }
    throw 'ISCC.exe (Inno Setup 6) not found. Install Inno Setup, or pass -Iscc / set ISCC_EXE.'
}

function Invoke-Native {
    param([string]$Exe, [string[]]$Arguments, [string]$What)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

Push-Location -LiteralPath $repoRoot
try {
    $version = & $readVersion $repoRoot
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Version '$version' is not numeric x.y.z (needed for installer metadata)" }

    $isccPath = Find-Iscc -Explicit $Iscc
    Write-Host "Version $version | ISCC: $isccPath"

    # Step 1: release build with the pinned lock file. Native tools do not throw
    # on non-zero exit, so check explicitly.
    Invoke-Native -Exe $buildExe -Arguments $buildArgs -What 'Release build'

    $releasePath = Join-Path $repoRoot $releaseArtifact
    if (-not (Test-Path -LiteralPath $releasePath -PathType Leaf)) { throw "Release artifact missing after build: $releasePath" }
    if ((Get-Item -LiteralPath $releasePath).Length -le 0) { throw "Release artifact is empty: $releasePath" }

    # Align source timestamps to Inno Setup's 2-second granularity so unchanged
    # bundled files are not needlessly replaced (which would lock wkb\wkbsvc.exe).
    $stampItems = @(Get-Item -LiteralPath $releasePath) + @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'keymapper\vendor\wkb') -File)
    foreach ($item in $stampItems) {
        $t = $item.LastWriteTimeUtc
        $trimmed = $t.AddTicks(-($t.Ticks % 20000000L))
        if ($trimmed -ne $t) { $item.LastWriteTimeUtc = $trimmed }
    }

    # Start from a clean output directory so dist holds only this final installer.
    $distDir = Join-Path $repoRoot $outputDir
    if (Test-Path -LiteralPath $distDir) {
        Remove-Item -LiteralPath $distDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $distDir | Out-Null

    # Step 2: compile the installer with the version from the single source.
    $issPath = Join-Path $repoRoot $issRelative
    if (-not (Test-Path -LiteralPath $issPath -PathType Leaf)) { throw "Installer script missing: $issPath" }
    Invoke-Native -Exe $isccPath -Arguments @("/DAppVersion=$version", $issPath) -What 'Installer compilation (ISCC)'

    # Step 3: prove the expected artifact exists, then fingerprint exactly those bytes.
    $expectedName = $installerName -f $version
    $installerPath = Join-Path $distDir $expectedName
    if (-not (Test-Path -LiteralPath $installerPath -PathType Leaf)) { throw "Expected installer was not produced: $installerPath" }
    $file = Get-Item -LiteralPath $installerPath
    if ($file.Length -le 0) { throw "Installer is empty: $installerPath" }
    $sha = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($sha -notmatch '^[0-9a-f]{64}$') { throw "Invalid SHA-256 for $installerPath" }

    # Step 4: regenerate release/latest.json from the same final bytes. Notes are
    # kept only when rebuilding the same version; a fresh version starts with empty
    # notes for the release owner to fill in before publishing.
    $manifestPath = Join-Path $repoRoot $manifestRelative
    $notes = ''
    if (Test-Path -LiteralPath $manifestPath -PathType Leaf) {
        $old = Get-Content -LiteralPath $manifestPath -Raw -Encoding utf8 | ConvertFrom-Json
        if ([string]$old.version -eq $version -and $old.notes) { $notes = [string]$old.notes }
    }
    $assetUrl = "$updateBaseUrl/v$version/$expectedName"
    $manifest = [ordered]@{
        version = $version
        notes   = $notes
        assets  = @(
            [ordered]@{
                platform = 'windows'
                arch     = 'x64'
                name     = $expectedName
                size     = [int64]$file.Length
                url      = $assetUrl
                sha256   = $sha
            }
        )
    }
    $manifestText = ($manifest | ConvertTo-Json -Depth 6) + "`n"
    [System.IO.File]::WriteAllText($manifestPath, $manifestText, [System.Text.UTF8Encoding]::new($false))

    [pscustomobject][ordered]@{
        Version  = $version
        Path     = $file.FullName
        Size     = $file.Length
        SHA256   = $sha
        Modified = $file.LastWriteTime
    } | Format-List
}
finally {
    Pop-Location
}
