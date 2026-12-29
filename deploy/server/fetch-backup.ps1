<#
.SYNOPSIS
    Copies the newest backup of the colleagues' server's index to this PC.

.DESCRIPTION
    The weekly copy off the machine (ADR 0033, section 8; docs/server.md). It asks the machine
    over SSH for the newest backups/index-<UTC instant>.sqlite3, copies it with scp unless it is
    already here, checks that it is an SQLite file, and keeps the newest -Keep copies. Each run
    adds a line to fetch-backup.log in the destination folder. It exits with 1 when the copy
    fails, so that Task Scheduler shows the failure.

    It needs the OpenSSH client of Windows (ssh and scp) and an SSH key the machine accepts.
    Schedule it with Task Scheduler as docs/server.md shows.

.EXAMPLE
    .\fetch-backup.ps1 -HostName ballaconme.192-0-2-1.sslip.io
#>
[CmdletBinding()]
param(
    # The machine's host name or address.
    [Parameter(Mandatory = $true)]
    [string] $HostName,
    # The user on the machine.
    [string] $User = 'ubuntu',
    # The private SSH key the machine accepts.
    [string] $IdentityFile = (Join-Path $HOME '.ssh\id_ed25519'),
    # The backup folder on the machine.
    [string] $RemoteFolder = '/opt/ballaconme/backups',
    # The folder on this PC.
    [string] $Destination = (Join-Path $HOME 'Documents\Ballaconme\server-backups'),
    # How many index copies to keep here.
    [ValidateRange(1, 1000)]
    [int] $Keep = 12
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$NamePattern = '^index-[0-9-]+T[0-9]{6}Z\.sqlite3$'
$SshOptions = @('-i', $IdentityFile, '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=20',
    '-o', 'StrictHostKeyChecking=accept-new')

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
$LogFile = Join-Path $Destination 'fetch-backup.log'

function Write-RunLog([string] $Message) {
    $line = '{0:yyyy-MM-dd HH:mm:ss} {1}' -f (Get-Date), $Message
    Add-Content -Path $LogFile -Value $line -Encoding utf8
    Write-Output $line
}

function Test-SqliteFile([string] $Path) {
    $header = [byte[]]::new(16)
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $read = $stream.Read($header, 0, 16)
    } finally {
        $stream.Dispose()
    }
    return $read -eq 16 -and [System.Text.Encoding]::ASCII.GetString($header, 0, 15) -eq 'SQLite format 3'
}

try {
    $listing = & ssh @SshOptions "$User@$HostName" "ls -1t $RemoteFolder/index-*.sqlite3 | head -n 1"
    if ($LASTEXITCODE -ne 0) {
        throw "ssh failed with exit code $LASTEXITCODE"
    }
    $remote = "$listing".Trim()
    $name = Split-Path -Leaf $remote
    if ($name -notmatch $NamePattern) {
        throw "no index backup found in $RemoteFolder (got '$remote')"
    }

    $target = Join-Path $Destination $name
    if (Test-Path -LiteralPath $target) {
        Write-RunLog "$name is already here"
    } else {
        $partial = "$target.partial"
        & scp @SshOptions -q "${User}@${HostName}:$RemoteFolder/$name" $partial
        if ($LASTEXITCODE -ne 0) {
            throw "scp failed with exit code $LASTEXITCODE"
        }
        if (-not (Test-SqliteFile $partial)) {
            Remove-Item -LiteralPath $partial -Force
            throw "$name is not an SQLite file"
        }
        Move-Item -LiteralPath $partial -Destination $target
        $size = (Get-Item -LiteralPath $target).Length
        Write-RunLog "copied $name ($size bytes)"
    }

    $copies = @(Get-ChildItem -LiteralPath $Destination -File |
        Where-Object { $_.Name -match $NamePattern } |
        Sort-Object Name -Descending)
    foreach ($old in ($copies | Select-Object -Skip $Keep)) {
        Remove-Item -LiteralPath $old.FullName -Force
        Write-RunLog "removed the old copy $($old.Name)"
    }
} catch {
    Write-RunLog "failed: $($_.Exception.Message)"
    exit 1
}
