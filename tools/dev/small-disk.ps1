# Makes a small virtual disk for the full-disk test (checklist 8.03), waits while the test runs, and removes it again.
#
# Needs administrator rights (diskpart attaches the disk). Start it from an ordinary PowerShell; it asks once:
#
#   Start-Process powershell -Verb RunAs -ArgumentList '-ExecutionPolicy Bypass -File "C:\Dev\OpenStage Narrate\tools\dev\small-disk.ps1" -User "COMPUTER\name"'
#
# What it does, and nothing else:
#   1. Makes target\small-disk\small.vhdx (an expandable virtual disk of -SizeMB), attaches it, makes one NTFS volume
#      on it, and gives it the drive letter -Letter (which must be free).
#   2. Makes the folder <Letter>:\Narrate and lets -User write in it (the test runs as that user, not as administrator).
#   3. Writes target\small-disk\ready.txt with the folder's path, then waits until target\small-disk\remove exists (the
#      test's runner makes it when it has finished), or four hours.
#   4. Detaches the disk and deletes small.vhdx and the signal files.
#
# Closing the window early leaves the disk attached until the computer restarts; then delete target\small-disk.

param(
    [string]$Letter = "R",
    [int]$SizeMB = 1536,
    [Parameter(Mandatory = $true)][string]$User
)

$ErrorActionPreference = "Stop"
$folder = Join-Path $PSScriptRoot "..\..\target\small-disk"
New-Item -ItemType Directory -Force $folder | Out-Null
$folder = (Resolve-Path $folder).Path
$vhd = Join-Path $folder "small.vhdx"
$ready = Join-Path $folder "ready.txt"
$remove = Join-Path $folder "remove"
$log = Join-Path $folder "small-disk.log"

function Write-Log($text) {
    $line = "$(Get-Date -Format s)  $text"
    Write-Host $line
    Add-Content -Path $log -Value $line -Encoding utf8
}

function Invoke-Diskpart($lines) {
    $script = Join-Path $folder "diskpart.txt"
    Set-Content -Path $script -Value $lines -Encoding ascii
    $out = & diskpart.exe /s $script
    Remove-Item $script
    $out | ForEach-Object { Add-Content -Path $log -Value "    $_" -Encoding utf8 }
    if ($LASTEXITCODE -ne 0) { throw "diskpart failed ($LASTEXITCODE): $($out -join ' ')" }
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { Write-Host "This needs administrator rights: start it with Start-Process -Verb RunAs."; exit 1 }
if (Test-Path "${Letter}:\") { Write-Host "The drive letter $Letter is already in use: choose another with -Letter."; exit 1 }
if (Test-Path $vhd) { Write-Host "$vhd is already there (a run that did not finish?): delete it first."; exit 1 }
Remove-Item -Force -ErrorAction SilentlyContinue $ready, $remove

try {
    Write-Log "Making $vhd ($SizeMB MB) as ${Letter}:"
    Invoke-Diskpart @(
        "create vdisk file=`"$vhd`" maximum=$SizeMB type=expandable",
        "select vdisk file=`"$vhd`"",
        "attach vdisk",
        "create partition primary",
        "format fs=ntfs quick label=NarrateTest",
        "assign letter=$Letter"
    )
    $t0 = Get-Date
    while (-not (Test-Path "${Letter}:\")) {
        if (((Get-Date) - $t0).TotalSeconds -gt 60) { throw "${Letter}: never appeared" }
        Start-Sleep -Milliseconds 500
    }
    $work = "${Letter}:\Narrate"
    New-Item -ItemType Directory -Force $work | Out-Null
    & icacls.exe $work /grant "${User}:(OI)(CI)F" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "icacls could not let $User write in $work" }
    Set-Content -Path $ready -Value $work -Encoding ascii
    Write-Log "Ready: $work. Waiting for the test to finish (leave this window open)."

    $t0 = Get-Date
    while (-not (Test-Path $remove)) {
        if (((Get-Date) - $t0).TotalHours -gt 4) { Write-Log "Four hours passed: removing the disk."; break }
        Start-Sleep -Seconds 2
    }
}
catch {
    Write-Log "Failed: $_"
}
finally {
    if (Test-Path $vhd) {
        Write-Log "Detaching and deleting the disk."
        try {
            Invoke-Diskpart @("select vdisk file=`"$vhd`"", "detach vdisk")
            Remove-Item -Force $vhd
        }
        catch { Write-Log "Could not remove it: $_" }
    }
    Remove-Item -Force -ErrorAction SilentlyContinue $ready, $remove
    Write-Log "Done."
    Start-Sleep -Seconds 5
}
