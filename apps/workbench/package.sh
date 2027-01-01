#!/bin/sh
# Usage: package.sh FOLDER
# Makes an app for macOS that opens Workbench without Rust or this repository, and its
# archive: FOLDER/GDSuite Workbench.app and FOLDER/gdsuite-workbench-macos-ARCH.zip.
#
# The app is the launcher, with open.sh and the compiled editor in its resources. It
# still needs Godot 4.8. WORKBENCH_VERSION gives its version, by default
# the one of host/Cargo.toml.in.
set -eu
editor=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
test "$#" -eq 1 || { sed -n '2,4s/^# //p' "$0" >&2; exit 2; }
test "$(uname -s)" = Darwin || { printf 'package.sh makes an app for macOS, on macOS.\n' >&2; exit 2; }
mkdir -p "$1"
out=$(CDPATH= cd -- "$1" && pwd -P)
version=${WORKBENCH_VERSION:-$(sed -n 's/^version = "\(.*\)"$/\1/p' "$editor/host/Cargo.toml.in" | head -n 1)}
arch=$(uname -m)
# The oldest macOS the app runs on, not the one that compiles it.
export MACOSX_DEPLOYMENT_TARGET=13.0

WORKBENCH_STEP=build "$editor/open.sh" --start
cache=${WORKBENCH_CACHE:-"$editor/.build"}
target=${CARGO_TARGET_DIR:-"$cache/target"}

app="$out/GDSuite Workbench.app"
archive="$out/gdsuite-workbench-macos-$arch.zip"
rm -rf "$app" "$archive"
inside="$app/Contents/Resources/workbench"
mkdir -p "$app/Contents/MacOS" "$inside/prebuilt" "$inside/tools"
cp "$editor/host/Workbench.icns" "$app/Contents/Resources/"
cp "$editor/../../LICENSE"* "$app/Contents/Resources/"
cp "$editor/open.sh" "$inside/"
cp -R "$editor/preview" "$inside/"
cp "$editor/tools/system.sh" "$inside/tools/"
cp "$target/release/libengine.dylib" "$inside/prebuilt/"
ditto "$cache/GDSuite Workbench.app" "$inside/prebuilt/GDSuite Workbench.app"

plist="$app/Contents/Info.plist"
cat > "$plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>fr</string>
  <key>CFBundleExecutable</key><string>launch-workbench</string>
  <key>CFBundleIconFile</key><string>Workbench.icns</string>
  <key>CFBundleIdentifier</key><string>io.github.q-rault.gdsuite-workbench.app</string>
  <key>CFBundleName</key><string>GDSuite Workbench</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "${version%%-*}" "$plist"
plutil -insert LSMinimumSystemVersion -string "$MACOSX_DEPLOYMENT_TARGET" "$plist"
swiftc -O -target "$arch-apple-macos$MACOSX_DEPLOYMENT_TARGET" "$editor/launcher/main.swift" -o "$app/Contents/MacOS/launch-workbench"

# Signed without an account, from the inside out. Apple Silicon asks for at least that.
codesign --force --sign - "$inside/prebuilt/libengine.dylib"
codesign --force --sign - "$inside/prebuilt/GDSuite Workbench.app/Contents/MacOS/kept-import"
codesign --force --sign - "$inside/prebuilt/GDSuite Workbench.app"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$archive"
printf '%s\n' "$archive"
