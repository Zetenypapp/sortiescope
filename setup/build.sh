#!/bin/bash
# Makes target/setup/Sortiescope_<version>_setup.exe: the app, the NSIS installer, the window around it.
set -e
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
grep -q "^version = \"$V\"" setup/Cargo.toml || { echo "setup/Cargo.toml has another version than $V"; exit 1; }
# RUSTFLAGS replaces .cargo/config.toml, so its line comes again. Without the remap the exe holds the name of whoever built it.
export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$(cygpath -w "$HOME")=~"
cargo build --release --target-dir target/dx
mkdir -p target/setup
ROOT=$(pwd -W 2>/dev/null || pwd)
NSIS="${MAKENSIS:-$LOCALAPPDATA/tauri/NSIS/makensis.exe}"; [ -f "$NSIS" ] || NSIS="/c/Program Files (x86)/NSIS/makensis.exe"
W=$(cygpath -w "$ROOT") # NSIS wants backslashes
MSYS2_ARG_CONV_EXCL='*' "$NSIS" /V2 "/DVERSION=$V" "/DEXE=$W\\target\\dx\\release\\sortiescope.exe" "/DOUT=$W\\target\\setup\\inner.exe" "$W\\setup\\installer.nsi"
SORTIESCOPE_NSIS="$ROOT/target/setup/inner.exe" cargo build --release --manifest-path setup/Cargo.toml --target-dir target/setup/build
cp target/setup/build/release/sortiescope-setup.exe "target/setup/Sortiescope_${V}_setup.exe"
ls -la "target/setup/Sortiescope_${V}_setup.exe"
