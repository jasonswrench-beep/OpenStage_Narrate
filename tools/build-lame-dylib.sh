#!/bin/bash
# Builds libmp3lame.dylib (LAME 3.100, LGPL-2.0) for macOS, the counterpart of tools/build-lame-dll.ps1 (decision D3):
# the encoder is loaded at run time, never linked into the program. One library for Apple silicon (arm64), the only
# kind of Mac the suite builds for, with the encoder and the decoder (mpglib), from LAME's own configure, unchanged
# but for one line where the source has it: the release's include/libmp3lame.sym names lame_init_old, which 3.100 does
# not export, and Apple's linker refuses an export list that names a missing symbol (the line Homebrew takes out;
# mp3lame-sys's copy is already without it).
#
#   tools/build-lame-dylib.sh [--source <lame-3.100 folder>] [--out <folder>]
#
# The default source is the copy cargo already downloaded for the prototype (mp3lame-sys 0.1.11). It is copied before
# building; nothing is built in cargo's folder. The library goes to target/lame/ with LAME's licence and a note of how
# it was built; nothing here is committed (it is a build product). Run on a Mac with Xcode's command-line tools.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
source_dir=""
out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --source) source_dir="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
[ "$(uname -s)" = "Darwin" ] || { echo "This builds the macOS library; on Windows use tools/build-lame-dll.ps1." >&2; exit 1; }
if [ -z "$source_dir" ]; then
  source_dir="$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/mp3lame-sys-0.1.11/lame-3.100 2>/dev/null | head -1 || true)"
  [ -n "$source_dir" ] || { echo "The LAME 3.100 source was not found. Build the prototype once (cargo build -p narrate-prototype), or pass --source." >&2; exit 1; }
fi
[ -n "$out" ] || out="$root/target/lame"
mkdir -p "$out"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
if grep -qx 'lame_init_old' "$source_dir/include/libmp3lame.sym"; then
  sym_note="unchanged except that the export list include/libmp3lame.sym does not name lame_init_old, a function 3.100 does not export"
else
  sym_note="unchanged"
fi

# The oldest macOS the program supports (tauri.macos.conf.json, minimumSystemVersion).
export MACOSX_DEPLOYMENT_TARGET=11.0

build_arch() { # $1: clang's arch name, $2: configure's host
  local arch="$1" host="$2" dir="$work/$1"
  cp -R "$source_dir" "$dir"
  chmod -R u+w "$dir"
  sed -i '' '/^lame_init_old$/d' "$dir/include/libmp3lame.sym"
  (
    cd "$dir"
    # Not --enable-nasm: the assembly is x86 only, and the C build is the one the Windows DLL uses too.
    CC="clang -arch $arch" ./configure --host="$host" --disable-dependency-tracking --disable-static --enable-shared \
      --disable-frontend --disable-gtktest --enable-decoder --disable-rpath >"$work/configure-$arch.log" 2>&1 \
      || { cat "$work/configure-$arch.log" >&2; exit 1; }
    make -j"$(sysctl -n hw.ncpu)" >"$work/make-$arch.log" 2>&1 || { tail -50 "$work/make-$arch.log" >&2; exit 1; }
  )
  cp "$dir/libmp3lame/.libs/libmp3lame.0.dylib" "$work/libmp3lame-$arch.dylib"
}

build_arch arm64 aarch64-apple-darwin

dylib="$out/libmp3lame.dylib"
cp "$work/libmp3lame-arm64.dylib" "$dylib"
[ "$(lipo -archs "$dylib")" = "arm64" ] || { echo "Not an arm64 library: $(lipo -archs "$dylib")" >&2; exit 1; }
# Its own name, not the install path configure gave it: the program opens it by its full path.
install_name_tool -id "@rpath/libmp3lame.dylib" "$dylib"
# Every function the engine looks up (core/src/encode.rs) must be exported.
for arch in arm64; do
  for f in lame_init lame_encode_buffer_ieee_float lame_encode_flush lame_get_lametag_frame lame_close get_lame_version hip_decode_init; do
    nm -arch "$arch" -gU "$dylib" | grep -q " _$f\$" || { echo "$f is not exported ($arch)" >&2; exit 1; }
  done
done

cp "$source_dir/COPYING" "$out/LAME-COPYING.txt"
hash="$(shasum -a 256 "$dylib" | cut -d' ' -f1)"
cat >"$out/BUILD.txt" <<EOF
libmp3lame.dylib: LAME 3.100 (LGPL-2.0; LAME-COPYING.txt), built $(date +%Y-%m-%d) by tools/build-lame-dylib.sh
from $source_dir with LAME's configure and $(clang --version | head -1), encoder and decoder, arm64 (Apple silicon),
macOS $MACOSX_DEPLOYMENT_TARGET or later; LAME's source $sym_note.
SHA-256 $hash
EOF
# Shipped with the library (decision D3): where its source is and how it was built.
cat >"$out/LAME-SOURCE.txt" <<EOF
libmp3lame.dylib is LAME 3.100, the MP3 encoder, under the GNU Library General Public License version 2
(LAME-COPYING.txt). It is a separate library that OpenStage Narrate loads when it makes MP3 files; it is not part of
the program, which is under the Apache License 2.0.

Source: LAME 3.100 as released by the LAME project, https://lame.sourceforge.io, $sym_note. It was built with
tools/build-lame-dylib.sh in OpenStage Narrate's source (LAME's configure with clang, the encoder and decoder, for
Apple silicon). The source it was built from is available on request with the copy of OpenStage Narrate it
came with.

SHA-256 of this build: $hash
EOF
echo "Built $dylib ($(stat -f %z "$dylib") bytes, SHA-256 $hash)"
