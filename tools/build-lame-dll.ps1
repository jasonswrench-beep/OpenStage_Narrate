# Builds libmp3lame.dll (LAME 3.100, LGPL-2.0) for decision D3: the encoder is loaded at run time, never linked into
# the program. The sources and flags are the ones the Phase 00 prototype's mp3lame-sys crate uses on Windows, plus the
# decoder (mpglib) so the DLL has LAME's standard exports (include/lame.def) and any libmp3lame build can replace it.
#
#   powershell -ExecutionPolicy Bypass -File tools\build-lame-dll.ps1 [-Source <lame-3.100 folder>] [-Out <folder>]
#
# The default source is the copy cargo already downloaded for the prototype (mp3lame-sys 0.1.11). The DLL goes to
# target\lame\ with LAME's licence and a note of how it was built; nothing here is committed (it is a build product).

param(
    [string]$Source = "",
    [string]$Out = ""
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Source) {
    $found = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src\*\mp3lame-sys-0.1.11\lame-3.100" -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $found) { throw "The LAME 3.100 source was not found. Build the prototype once (cargo build -p narrate-proto), or pass -Source." }
    $Source = $found.FullName
}
if (-not $Out) { $Out = Join-Path $root "target\lame" }
$obj = Join-Path $Out "obj"
New-Item -ItemType Directory -Force $obj | Out-Null
Copy-Item (Join-Path $Source "configMS.h") (Join-Path $obj "config.h") -Force

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio's C++ tools (x64) were not found." }
# The compiler's paths are set here rather than with vcvars64.bat, which fails when PATH is long.
$msvc = Get-ChildItem (Join-Path $vs "VC\Tools\MSVC") -Directory | Sort-Object { [version]$_.Name } | Select-Object -Last 1
$kits = "${env:ProgramFiles(x86)}\Windows Kits\10"
$sdk = Get-ChildItem (Join-Path $kits "Include") -Directory | Where-Object { Test-Path (Join-Path $_.FullName "ucrt") } | Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (-not $msvc -or -not $sdk) { throw "The MSVC tools or the Windows SDK were not found." }
$cl = Join-Path $msvc.FullName "bin\Hostx64\x64\cl.exe"
$env:INCLUDE = (@("$($msvc.FullName)\include") + ("ucrt", "um", "shared" | ForEach-Object { "$kits\Include\$($sdk.Name)\$_" })) -join ";"
$env:LIB = (@("$($msvc.FullName)\lib\x64") + ("ucrt", "um" | ForEach-Object { "$kits\Lib\$($sdk.Name)\$_\x64" })) -join ";"
$env:PATH = (Split-Path $cl) + ";" + $env:PATH

$files = @(
    "libmp3lame/bitstream.c", "libmp3lame/encoder.c", "libmp3lame/fft.c", "libmp3lame/gain_analysis.c",
    "libmp3lame/id3tag.c", "libmp3lame/lame.c", "libmp3lame/newmdct.c", "libmp3lame/presets.c",
    "libmp3lame/psymodel.c", "libmp3lame/quantize_pvt.c", "libmp3lame/vector/xmm_quantize_sub.c",
    "libmp3lame/quantize.c", "libmp3lame/reservoir.c", "libmp3lame/set_get.c", "libmp3lame/tables.c",
    "libmp3lame/takehiro.c", "libmp3lame/util.c", "libmp3lame/vbrquantize.c", "libmp3lame/VbrTag.c",
    "libmp3lame/version.c", "libmp3lame/mpglib_interface.c",
    "mpglib/common.c", "mpglib/dct64_i386.c", "mpglib/decode_i386.c", "mpglib/interface.c", "mpglib/layer1.c",
    "mpglib/layer2.c", "mpglib/layer3.c", "mpglib/tabinit.c"
) | ForEach-Object { '"' + $_.Replace('/', '\') + '"' }

$defines = "/DTAKEHIRO_IEEE754_HACK /DFLOAT8=float /DREAL_IS_FLOAT=1 /DBS_FORMAT=BINARY /DHAVE_CONFIG_H /DHAVE_MPGLIB"
# The sources and LAME's own headers are named relative to $Source, and cl runs from there: the compiler writes each
# file's name as given into the DLL (assert messages), and an absolute name would ship the builder's folders.
$includes = "/Iinclude /I`"$obj`" /Ilibmp3lame /Impglib"
$dll = Join-Path $Out "libmp3lame.dll"
$def = Join-Path $Source "include\lame.def"
# The arguments go in a response file: together they are longer than a command line may be.
$rsp = Join-Path $obj "cl.rsp"
"/nologo /O2 /MT /W0 /LD $defines $includes /Fo`"$obj\\`" $($files -join ' ') /Fe`"$dll`" /link /DEF:`"$def`"" | Set-Content $rsp -Encoding ascii
Push-Location $Source
try { & $cl "@$rsp" } finally { Pop-Location }
if ($LASTEXITCODE -ne 0) { throw "The build failed (exit $LASTEXITCODE)." }

Copy-Item (Join-Path $Source "COPYING") (Join-Path $Out "LAME-COPYING.txt") -Force
$hash = (Get-FileHash $dll -Algorithm SHA256).Hash.ToLower()
@"
libmp3lame.dll: LAME 3.100 (LGPL-2.0; LAME-COPYING.txt), built $(Get-Date -Format yyyy-MM-dd) by tools/build-lame-dll.ps1
from $Source with MSVC (/O2 /MT), encoder and decoder, exports from include/lame.def.
SHA-256 $hash
"@ | Set-Content (Join-Path $Out "BUILD.txt") -Encoding utf8
# Shipped beside the DLL (decision D3): where its source is and how to replace it.
@"
libmp3lame.dll is LAME 3.100, the MP3 encoder, under the GNU Library General Public License version 2
(LAME-COPYING.txt). It is a separate library that OpenStage Narrate loads when it makes MP3 files; it is not part of
the program, which is under the Apache License 2.0.

Source: LAME 3.100 as released by the LAME project, https://lame.sourceforge.io, unchanged. It was built with
tools/build-lame-dll.ps1 in OpenStage Narrate's source (MSVC, /O2 /MT, the encoder and decoder, the exports in
include/lame.def). The source it was built from is available on request with the copy of OpenStage Narrate it came
with.

You may replace this file with another build of libmp3lame 3.100 or later; OpenStage Narrate uses only LAME's
standard functions and checks every MP3 it makes.

SHA-256 of this build: $hash
"@ | Set-Content (Join-Path $Out "LAME-SOURCE.txt") -Encoding utf8
Remove-Item -Recurse -Force $obj
Write-Output "Built $dll ($((Get-Item $dll).Length) bytes, SHA-256 $hash)"
