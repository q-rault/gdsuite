#!/bin/sh
set -eu

launcher=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
editor=$(dirname "$launcher")
app="$HOME/Applications/Ouvrir GDSuite Workbench.app"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bundle="$tmp/Ouvrir GDSuite Workbench.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$HOME/Applications"
cp "$editor/host/Workbench.icns" "$bundle/Contents/Resources/"
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>fr</string>
  <key>CFBundleExecutable</key><string>launch-workbench</string>
  <key>CFBundleIconFile</key><string>Workbench.icns</string>
  <key>CFBundleIdentifier</key><string>local.gdsuite-workbench.launcher</string>
  <key>CFBundleName</key><string>Ouvrir GDSuite Workbench</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>2</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
/usr/bin/plutil -insert WorkbenchOpenScript -string "$editor/open.sh" "$bundle/Contents/Info.plist"
/usr/bin/swiftc "$launcher/main.swift" -o "$bundle/Contents/MacOS/launch-workbench"
/usr/bin/codesign --force --sign - "$bundle"
if [ -e "$app" ]; then
  if [ "$(/usr/bin/plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" != local.gdsuite-workbench.launcher ]; then
    printf 'Une autre application occupe déjà %s.\n' "$app" >&2
    exit 1
  fi
  mv "$app" "$tmp/previous.app"
fi
if ! mv "$bundle" "$app"; then
  if [ -e "$tmp/previous.app" ]; then
    mv "$tmp/previous.app" "$app"
  fi
  exit 1
fi
printf '%s\n' "$app"
