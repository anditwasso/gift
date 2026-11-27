# SPDX-License-Identifier: MPL-2.0
#Requires -Version 5.1
<#
.SYNOPSIS
    Gift (giftc) one-line installer for Windows x86_64.
.DESCRIPTION
    Downloads the Windows x86_64 giftc release archive and SHA256SUMS,
    verifies SHA-256 with Get-FileHash before extracting, installs giftc.exe
    to $env:LOCALAPPDATA\gift\bin, and prints PATH guidance.
#>

[CmdletBinding()]
param(
    [string]$Version = $(if ($env:GIFT_VERSION) { $env:GIFT_VERSION } else { 'v0.1.0' }),
    [string]$Repo = $(if ($env:GIFT_REPO) { $env:GIFT_REPO } else { 'gift-lang/gift' }),
    [string]$InstallDir = $(if ($env:GIFT_INSTALL_DIR) { $env:GIFT_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'gift\bin' }),
    [string]$ReleaseUrl = $env:GIFT_RELEASE_URL
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-WindowsX64 {
    $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    if ($arch -ne [System.Runtime.InteropServices.Architecture]::X64) {
        throw "Unsupported Windows architecture: $arch. Supported: X64 (x86_64-pc-windows-msvc)."
    }
}

function Get-ExpectedSha256 {
    param(
        [Parameter(Mandatory = $true)][string]$SumsPath,
        [Parameter(Mandatory = $true)][string]$ArchiveName
    )

    foreach ($line in (Get-Content -Path $SumsPath -Encoding UTF8)) {
        $trimmed = $line.Trim()
        if (-not $trimmed) {
            continue
        }
        $parts = $trimmed -split '\s+', 2
        if ($parts.Count -ne 2) {
            continue
        }
        $hash = $parts[0].ToLowerInvariant()
        $name = $parts[1].TrimStart('*')
        if ($name -eq $ArchiveName) {
            return $hash
        }
    }

    throw "No SHA-256 entry found for '$ArchiveName' in SHA256SUMS."
}

Assert-WindowsX64

if (-not $Version.StartsWith('v')) {
    $Version = "v$Version"
}

$target = 'x86_64-pc-windows-msvc'
$archiveName = "giftc-$Version-$target.zip"

if ($ReleaseUrl) {
    $baseUrl = $ReleaseUrl.TrimEnd('/')
} else {
    $baseUrl = "https://github.com/$Repo/releases/download/$Version"
}

$archiveUrl = "$baseUrl/$archiveName"
$sumsUrl = "$baseUrl/SHA256SUMS"

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("giftc-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tempDir | Out-Null

try {
    $sumsPath = Join-Path $tempDir 'SHA256SUMS'
    $archivePath = Join-Path $tempDir $archiveName
    $extractDir = Join-Path $tempDir 'extract'

    Write-Host "Installing giftc $Version ($target)..."
    Invoke-WebRequest -Uri $sumsUrl -OutFile $sumsPath -UseBasicParsing
    Invoke-WebRequest -Uri $archiveUrl -OutFile $archivePath -UseBasicParsing

    $expectedHash = Get-ExpectedSha256 -SumsPath $sumsPath -ArchiveName $archiveName
    $actualHash = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()

    if ($actualHash -ne $expectedHash) {
        throw "SHA-256 mismatch for '$archiveName': expected $expectedHash, got $actualHash."
    }
    Write-Host "Verified SHA-256 for $archiveName ($actualHash)"

    Expand-Archive -Path $archivePath -DestinationPath $extractDir -Force

    $binarySource = Join-Path $extractDir 'giftc.exe'
    if (-not (Test-Path -Path $binarySource -PathType Leaf)) {
        throw "Archive '$archiveName' did not contain expected binary 'giftc.exe'."
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $binaryDest = Join-Path $InstallDir 'giftc.exe'
    Copy-Item -Path $binarySource -Destination $binaryDest -Force

    Write-Host "Installed giftc to $binaryDest"

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $pathEntries = @()
    if ($userPath) {
        $pathEntries = $userPath -split ';' | Where-Object { $_ }
    }

    if ($pathEntries -contains $InstallDir) {
        Write-Host "User PATH already includes $InstallDir. Run 'giftc --version' or 'giftc doctor' to verify."
    } else {
        Write-Host ""
        Write-Host "Add $InstallDir to your PATH:"
        Write-Host "  `$env:Path = `"$InstallDir;`$env:Path`""
        Write-Host ""
        Write-Host "To persist for your user account, run:"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"$InstallDir;`" + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
        Write-Host "Then open a new terminal and run 'giftc --version' or 'giftc doctor'."
    }
} finally {
    if (Test-Path -Path $tempDir) {
        Remove-Item -Recurse -Force -Path $tempDir
    }
}
