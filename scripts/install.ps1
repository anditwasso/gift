# SPDX-License-Identifier: MPL-2.0
#Requires -Version 5.1
<#
.SYNOPSIS
    Gift (giftc, gift-verifier & gift-ops) one-line installer for Windows x86_64.
.DESCRIPTION
    Downloads and verifies the Windows x86_64 Gift release with authenticated GitHub CLI.
    Checks SHA-256 before installing giftc.exe, gift-verifier.exe, and gift-ops.exe.
#>

[CmdletBinding()]
param(
    [string]$Version = $env:GIFT_VERSION,
    [string]$Repo = $(if ($env:GIFT_REPO) { $env:GIFT_REPO } else { 'sec-platform/gift' }),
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

function Assert-SafeVersion {
    param([Parameter(Mandatory = $true)][string]$Value)

    if ($Value -match '[\r\n]') {
        throw "Invalid GIFT_VERSION: newline characters are forbidden."
    }
    if ($Value.Contains('..') -or $Value.Contains('/') -or $Value.Contains('\')) {
        throw "Invalid GIFT_VERSION '$Value': path traversal characters are forbidden."
    }
    if ($Value -notmatch '\Av[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?\z') {
        throw "Invalid GIFT_VERSION '$Value': expected a SemVer tag such as v1.2.3."
    }
}

function Assert-SafeRepo {
    param([Parameter(Mandatory = $true)][string]$Value)

    if ($Value -match '[\r\n]') {
        throw "Invalid GIFT_REPO: newline characters are forbidden."
    }
    if ($Value.Contains('..') -or $Value.Contains('\')) {
        throw "Invalid GIFT_REPO '$Value': path traversal characters are forbidden."
    }
    if ($Value -notmatch '\A[A-Za-z0-9._-]+/[A-Za-z0-9._-]+\z') {
        throw "Invalid GIFT_REPO '$Value': expected '<owner>/<repo>'."
    }
}

function Assert-HttpsUrl {
    param([Parameter(Mandatory = $true)][string]$Url)

    $parsed = $null
    if (-not [Uri]::TryCreate($Url, [UriKind]::Absolute, [ref]$parsed) -or $parsed.Scheme -ne 'https') {
        throw "Invalid download URL '$Url': https:// is strictly required."
    }
}

function Assert-NotReparsePoint {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw "Refusing to use symlink or reparse point: $Path"
        }
    }
}

function Enable-ModernTls {
    # Add TLS 1.2 (and TLS 1.3 when supported) without overwriting or disabling TLS 1.3.
    $proto = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    if ([enum]::GetNames([Net.SecurityProtocolType]) -contains 'Tls13') {
        $proto = $proto -bor [Net.SecurityProtocolType]::Tls13
    }
    [Net.ServicePointManager]::SecurityProtocol = $proto
}

function Invoke-HttpsDownload {
    param(
        [Parameter(Mandatory = $true)][string]$Uri,
        [Parameter(Mandatory = $true)][string]$OutFile,
        [int]$MaxRedirects = 10,
        [int]$TimeoutMs = 300000
    )

    $currentUri = $Uri
    for ($hop = 0; $hop -le $MaxRedirects; $hop++) {
        Assert-HttpsUrl -Url $currentUri
        $request = [System.Net.HttpWebRequest]::Create($currentUri)
        $request.AllowAutoRedirect = $false
        $request.Timeout = $TimeoutMs
        $request.ReadWriteTimeout = $TimeoutMs
        $request.UserAgent = 'gift-installer'

        $response = $null
        try {
            $response = [System.Net.HttpWebResponse]$request.GetResponse()
        } catch [System.Net.WebException] {
            if ($_.Exception.Response -is [System.Net.HttpWebResponse]) {
                $response = [System.Net.HttpWebResponse]$_.Exception.Response
            } else {
                throw
            }
        }

        try {
            $statusCode = [int]$response.StatusCode
            if ($statusCode -in @(301, 302, 303, 307, 308)) {
                $location = $response.Headers['Location']
                if (-not $location) {
                    throw "Redirect response ($statusCode) from '$currentUri' missing Location header."
                }
                $nextUri = New-Object System.Uri([System.Uri]$currentUri, $location)
                if ($nextUri.Scheme -ne 'https') {
                    throw "Refusing insecure redirect from '$currentUri' to non-HTTPS URL '$($nextUri.AbsoluteUri)'."
                }
                $currentUri = $nextUri.AbsoluteUri
                continue
            }
            if ($statusCode -lt 200 -or $statusCode -ge 300) {
                throw "Failed to download '$currentUri': HTTP $statusCode $($response.StatusDescription)."
            }
            $inStream = $response.GetResponseStream()
            try {
                $outStream = [System.IO.File]::Create($OutFile)
                try {
                    $inStream.CopyTo($outStream)
                } finally {
                    $outStream.Dispose()
                }
            } finally {
                $inStream.Dispose()
            }
            return
        } finally {
            if ($response) {
                $response.Dispose()
            }
        }
    }

    throw "Exceeded maximum HTTPS redirects ($MaxRedirects) while downloading '$Uri'."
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

function Invoke-CosignVerificationIfAvailable {
    param(
        [Parameter(Mandatory = $true)][string]$BaseUrl,
        [Parameter(Mandatory = $true)][string]$TempDir,
        [Parameter(Mandatory = $true)][string]$ArchiveName,
        [Parameter(Mandatory = $true)][string]$RepoName,
        [Parameter(Mandatory = $true)][string]$ReleaseVersion
    )

    $cosignCmd = Get-Command cosign -ErrorAction SilentlyContinue
    if (-not $cosignCmd) {
        Write-Host "Note: cosign not found on PATH; skipping optional .sigstore.json bundle verification."
        return
    }

    $escapedRepo = [regex]::Escape($RepoName)
    $escapedVersion = [regex]::Escape($ReleaseVersion)
    $certIdentityRe = "^https://github\.com/$escapedRepo/\.github/workflows/release\.yml@refs/tags/$escapedVersion$"
    $oidcIssuer = "https://token.actions.githubusercontent.com"

    foreach ($artifact in @('SHA256SUMS', $ArchiveName)) {
        $bundleName = "$artifact.sigstore.json"
        $bundleUrl = "$BaseUrl/$bundleName"
        Assert-HttpsUrl -Url $bundleUrl
        $bundlePath = Join-Path $TempDir $bundleName
        $artifactPath = Join-Path $TempDir $artifact

        Invoke-HttpsDownload -Uri $bundleUrl -OutFile $bundlePath
        & $cosignCmd.Source verify-blob `
            --bundle $bundlePath `
            --certificate-identity-regexp $certIdentityRe `
            --certificate-oidc-issuer $oidcIssuer `
            $artifactPath | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "Cosign signature verification failed for '$artifact'."
        }
        Write-Host "Verified Cosign bundle for $artifact"
    }
}

Assert-WindowsX64
Assert-SafeRepo -Value $Repo

if (-not $ReleaseUrl) {
    $gh = Get-Command gh -CommandType Application -ErrorAction SilentlyContinue
    if (-not $gh) {
        throw "Install and authenticate GitHub CLI to access $Repo."
    }
    if (-not $Version) {
        $Version = & $gh.Source release view -R $Repo --json tagName --jq .tagName
        if ($LASTEXITCODE -ne 0 -or -not $Version) {
            throw "No accessible published release was found in $Repo."
        }
    }
} elseif (-not $Version) {
    throw 'Set -Version or GIFT_VERSION to the release tag when using GIFT_RELEASE_URL.'
}

if (-not $Version.StartsWith('v')) {
    $Version = "v$Version"
}
Assert-SafeVersion -Value $Version

$target = 'x86_64-pc-windows-msvc'
$archiveName = "gift-$Version-$target.zip"

if ($ReleaseUrl) {
    $baseUrl = $ReleaseUrl.TrimEnd('/')
    Assert-HttpsUrl -Url $baseUrl
    Enable-ModernTls
}

$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("gift-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tempDir | Out-Null

try {
    $sumsPath = Join-Path $tempDir 'SHA256SUMS'
    $archivePath = Join-Path $tempDir $archiveName
    $extractDir = Join-Path $tempDir 'extract'

    Write-Host "Installing giftc, gift-verifier, and gift-ops $Version ($target)..."
    if ($ReleaseUrl) {
        Invoke-HttpsDownload -Uri "$baseUrl/SHA256SUMS" -OutFile $sumsPath
        Invoke-HttpsDownload -Uri "$baseUrl/$archiveName" -OutFile $archivePath
    } else {
        & $gh.Source release download $Version -R $Repo -p SHA256SUMS -p $archiveName -D $tempDir
        if ($LASTEXITCODE -ne 0) {
            throw "Could not download $Version from $Repo."
        }
        foreach ($asset in @($sumsPath, $archivePath)) {
            & $gh.Source release verify-asset $Version $asset -R $Repo
            if ($LASTEXITCODE -ne 0) {
                throw "GitHub could not verify the immutable release asset '$asset'."
            }
        }
    }

    $expectedHash = Get-ExpectedSha256 -SumsPath $sumsPath -ArchiveName $archiveName
    $actualHash = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()

    if ($actualHash -ne $expectedHash) {
        throw "SHA-256 mismatch for '$archiveName': expected $expectedHash, got $actualHash."
    }
    Write-Host "Verified SHA-256 for $archiveName ($actualHash)"

    if ($ReleaseUrl) {
        Invoke-CosignVerificationIfAvailable -BaseUrl $baseUrl -TempDir $tempDir -ArchiveName $archiveName -RepoName $Repo -ReleaseVersion $Version
    }

    Expand-Archive -Path $archivePath -DestinationPath $extractDir -Force

    Assert-NotReparsePoint -Path $InstallDir
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

    foreach ($binName in @('giftc.exe', 'gift-verifier.exe', 'gift-ops.exe')) {
        $binarySource = Join-Path $extractDir $binName
        if (-not (Test-Path -LiteralPath $binarySource -PathType Leaf)) {
            throw "Archive '$archiveName' did not contain expected binary '$binName'."
        }
        Assert-NotReparsePoint -Path $binarySource

        $binaryDest = Join-Path $InstallDir $binName
        Assert-NotReparsePoint -Path $binaryDest
        Copy-Item -LiteralPath $binarySource -Destination $binaryDest -Force
        Write-Host "Installed $binName to $binaryDest"
    }

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $pathEntries = @()
    if ($userPath) {
        $pathEntries = $userPath -split ';' | Where-Object { $_ }
    }

    if ($pathEntries -contains $InstallDir) {
        Write-Host "User PATH already includes $InstallDir. Run 'giftc --version', 'gift-verifier --help', or 'gift-ops --help' to verify."
    } else {
        Write-Host ""
        Write-Host "Add $InstallDir to your PATH:"
        Write-Host "  `$env:Path = `"$InstallDir;`$env:Path`""
        Write-Host ""
        Write-Host "To persist for your user account, run:"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"$InstallDir;`" + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
        Write-Host "Then open a new terminal and run 'giftc --version', 'gift-verifier --help', or 'gift-ops --help'."
    }
} finally {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -Recurse -Force -LiteralPath $tempDir
    }
}
