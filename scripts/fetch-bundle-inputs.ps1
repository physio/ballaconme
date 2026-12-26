<#
.SYNOPSIS
    Downloads and verifies the third-party files the Windows installer ships.

.DESCRIPTION
    Reads packaging/bundle-inputs.json, downloads every pinned file into a download cache,
    checks its size and SHA-256 checksum, and lays the files out in the folder the Tauri bundle
    takes its resources from (apps/desktop/src-tauri/bundled by default), as they will be
    installed:

        DirectML.dll                      next to the app's executable (ONNX Runtime needs it)
        tools/                            yt-dlp, ffmpeg, ffprobe and the ffmpeg libraries
        models/<name>/end2end.onnx        the pose models
        licenses/                         the licence texts of the third-party files
        THIRD_PARTY_NOTICES.txt           what is shipped, under which licence, where its source is
        LICENSE.txt                       the app's own licence

    A file whose checksum differs stops the script: nothing unverified is ever shipped. The
    output folder is recreated on every run; the download cache is kept, so a second run works
    offline. Nothing here is committed: the output folder and the cache are ignored by git.

.PARAMETER Destination
    The folder to lay the files out in.

.PARAMETER DownloadCache
    The folder that keeps the verified downloads between runs.

.PARAMETER Sources
    When given, also downloads the source archives of the shipped GPL and LGPL programs
    (yt-dlp, ffmpeg and the ffmpeg build scripts) into this folder, to publish next to the
    installer.

.EXAMPLE
    pwsh scripts/fetch-bundle-inputs.ps1
#>
[CmdletBinding()]
param(
    [string]$Destination = (Join-Path $PSScriptRoot '..\apps\desktop\src-tauri\bundled'),
    [string]$DownloadCache = (Join-Path $PSScriptRoot '..\target\bundle-downloads'),
    [string]$Sources = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
# The progress bar makes Invoke-WebRequest many times slower in Windows PowerShell.
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression.FileSystem

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$inputs = Get-Content -Raw -Path (Join-Path $root 'packaging\bundle-inputs.json') | ConvertFrom-Json

function Get-Sha256([string]$Path) {
    (Get-FileHash -Algorithm SHA256 -Path $Path).Hash.ToLowerInvariant()
}

# Returns the path of the verified download of $Url in the cache, downloading it first when
# it is missing. $Size is checked when it is not 0.
function Get-Verified([string]$Url, [string]$Sha256, [long]$Size = 0) {
    $name = '{0}-{1}' -f $Sha256.Substring(0, 12), ([Uri]$Url).Segments[-1]
    $file = Join-Path $DownloadCache $name
    if ((Test-Path -LiteralPath $file) -and (Get-Sha256 $file) -eq $Sha256) {
        Write-Host "cached      $Url"
        return $file
    }
    New-Item -ItemType Directory -Force -Path $DownloadCache | Out-Null
    $partial = "$file.part"
    Write-Host "downloading $Url"
    Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $partial
    $actualSize = (Get-Item -LiteralPath $partial).Length
    $actual = Get-Sha256 $partial
    if (($Size -ne 0 -and $actualSize -ne $Size) -or $actual -ne $Sha256) {
        Remove-Item -LiteralPath $partial -Force
        throw "Checksum mismatch for ${Url}: expected $Sha256 ($Size bytes), got $actual ($actualSize bytes)"
    }
    Move-Item -LiteralPath $partial -Destination $file -Force
    return $file
}

# Copies the zip entry named $Entry (a path inside the archive) to $Target.
function Copy-ZipEntry([string]$Archive, [string]$Entry, [string]$Target) {
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        $found = $zip.Entries | Where-Object { $_.FullName -eq $Entry } | Select-Object -First 1
        if ($null -eq $found) { throw "$Archive holds no $Entry" }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Target) | Out-Null
        [IO.Compression.ZipFileExtensions]::ExtractToFile($found, $Target, $true)
    }
    finally {
        $zip.Dispose()
    }
}

# The full names of the zip entries matching $Pattern (a regular expression).
function Find-ZipEntries([string]$Archive, [string]$Pattern) {
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        @($zip.Entries | Where-Object { $_.FullName -match $Pattern } | ForEach-Object { $_.FullName })
    }
    finally {
        $zip.Dispose()
    }
}

if (Test-Path -LiteralPath $Destination) {
    Remove-Item -LiteralPath $Destination -Recurse -Force
}
$tools = Join-Path $Destination 'tools'
$models = Join-Path $Destination 'models'
$licenses = Join-Path $Destination 'licenses'
New-Item -ItemType Directory -Force -Path $tools, $models, $licenses | Out-Null

# yt-dlp: the official Windows executable, its licence and the licences of what it bundles.
$ytDlp = $inputs.ytDlp
Copy-Item -LiteralPath (Get-Verified $ytDlp.url $ytDlp.sha256 $ytDlp.size) -Destination (Join-Path $tools 'yt-dlp.exe')
Copy-Item -LiteralPath (Get-Verified $ytDlp.license.url $ytDlp.license.sha256) -Destination (Join-Path $licenses 'yt-dlp-LICENSE.txt')
Copy-Item -LiteralPath (Get-Verified $ytDlp.thirdPartyLicenses.url $ytDlp.thirdPartyLicenses.sha256) -Destination (Join-Path $licenses 'yt-dlp-THIRD_PARTY_LICENSES.txt')

# ffmpeg: the LGPL shared build. ffmpeg.exe, ffprobe.exe and their libraries, not ffplay.
$ffmpeg = $inputs.ffmpeg
$ffmpegZip = Get-Verified $ffmpeg.url $ffmpeg.sha256 $ffmpeg.size
$bin = "$($ffmpeg.folder)/bin/"
foreach ($entry in @(Find-ZipEntries $ffmpegZip ('^' + [Regex]::Escape($bin) + '(ffmpeg\.exe|ffprobe\.exe|[^/]+\.dll)$'))) {
    Copy-ZipEntry $ffmpegZip $entry (Join-Path $tools ($entry.Substring($bin.Length)))
}
foreach ($required in 'ffmpeg.exe', 'ffprobe.exe') {
    if (-not (Test-Path -LiteralPath (Join-Path $tools $required))) { throw "the ffmpeg archive holds no $required" }
}
Copy-ZipEntry $ffmpegZip "$($ffmpeg.folder)/LICENSE.txt" (Join-Path $licenses 'ffmpeg-LICENSE.txt')

# DirectML: ONNX Runtime's prebuilt library imports it. The copy next to the app's executable
# must be the one ONNX Runtime was built against.
$directMl = $inputs.directMl
$package = Get-Verified $directMl.url $directMl.sha256 $directMl.size
$dll = Join-Path $Destination 'DirectML.dll'
Copy-ZipEntry $package $directMl.dll $dll
if ((Get-Sha256 $dll) -ne $directMl.dllSha256) { throw "DirectML.dll in the package is not the pinned one" }
Copy-ZipEntry $package 'LICENSE.txt' (Join-Path $licenses 'DirectML-LICENSE.txt')
Copy-ZipEntry $package 'ThirdPartyNotices.txt' (Join-Path $licenses 'DirectML-ThirdPartyNotices.txt')

# The pose models: the model file of each verified archive, of the expected size.
foreach ($model in $inputs.models) {
    $archive = Get-Verified $model.url $model.sha256 $model.archiveSize
    $entries = @(Find-ZipEntries $archive '(^|/)end2end\.onnx$')
    if ($entries.Count -ne 1) { throw "$($model.url) holds $($entries.Count) end2end.onnx files" }
    $target = Join-Path $models (Join-Path $model.name 'end2end.onnx')
    Copy-ZipEntry $archive $entries[0] $target
    if ((Get-Item -LiteralPath $target).Length -ne $model.modelSize) { throw "$($model.name): end2end.onnx is not $($model.modelSize) bytes" }
}
Copy-Item -LiteralPath (Get-Verified $inputs.modelLicense.url $inputs.modelLicense.sha256) -Destination (Join-Path $licenses 'MMPose-LICENSE.txt')

# The notices and the app's own licence.
Copy-Item -LiteralPath (Join-Path $root 'packaging\THIRD_PARTY_NOTICES.txt') -Destination $Destination
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $Destination 'LICENSE.txt')

if ($Sources -ne '') {
    New-Item -ItemType Directory -Force -Path $Sources | Out-Null
    Copy-Item -LiteralPath (Get-Verified $ytDlp.source.url $ytDlp.source.sha256) -Destination (Join-Path $Sources "yt-dlp-$($ytDlp.version)-source.tar.gz")
    # GitHub generates these archives: they have no published checksum to verify.
    Invoke-WebRequest -UseBasicParsing -Uri $ffmpeg.source.url -OutFile (Join-Path $Sources "ffmpeg-$($ffmpeg.version)-source.tar.gz")
    Invoke-WebRequest -UseBasicParsing -Uri $ffmpeg.buildScripts.url -OutFile (Join-Path $Sources "ffmpeg-build-scripts-$($ffmpeg.build).tar.gz")
}

$size = (Get-ChildItem -LiteralPath $Destination -Recurse -File | Measure-Object -Sum Length).Sum
Write-Host ('bundle inputs ready in {0}: {1:N1} MB' -f (Resolve-Path $Destination), ($size / 1MB))
