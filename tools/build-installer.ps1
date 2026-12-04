# Builds the Windows installer (NSIS, per user) under the release rules: everything committed, the commit tagged,
# and the build made from that tagged commit. Refuses otherwise. Prints the installer's path, size and SHA-256.
# It does not sign: signing is a separate step, only for a release tag (see docs/phase-08-evidence.md).
#
#   powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$dirty = git status --porcelain
if ($dirty) {
    Write-Host "Not built: there are uncommitted changes. Commit everything first (git status --porcelain must print nothing)."
    exit 1
}
$tag = git describe --exact-match --tags HEAD 2>$null
if (-not $tag) {
    Write-Host "Not built: this commit has no tag. Tag it first, then build from it."
    exit 1
}

# The machine's PATH can be too long for the tools to read (docs/handoff.md); a short one is used for this build only.
$env:PATH = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" + [Environment]::GetEnvironmentVariable("PATH", "Machine")

if (-not (Test-Path "target\lame\libmp3lame.dll")) {
    & powershell -ExecutionPolicy Bypass -File "tools\build-lame-dll.ps1"
    if ($LASTEXITCODE -ne 0) { Write-Host "Not built: the MP3 encoder could not be built."; exit 1 }
}

Push-Location app
cmd /c "npx tauri build"
$code = $LASTEXITCODE
Pop-Location
if ($code -ne 0) { Write-Host "The build failed."; exit $code }

$version = (Get-Content "app\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version
$setup = Get-Item "app\src-tauri\target\release\bundle\nsis\OpenStage Narrate_${version}_x64-setup.exe"
$hash = (Get-FileHash $setup.FullName -Algorithm SHA256).Hash
Write-Host ""
Write-Host "Installer: $($setup.FullName)"
Write-Host "Size:      $([math]::Round($setup.Length / 1MB, 2)) MiB"
Write-Host "SHA-256:   $hash"
Write-Host "Commit:    $(git rev-parse --short HEAD)  Tag: $tag"
Write-Host "Not signed."
