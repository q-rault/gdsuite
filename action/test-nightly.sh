#!/usr/bin/env bash
# Resolve the rolling channel once and use a fixed tag for the archive.
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export GITHUB_OUTPUT="$tmp/output" INPUT_GODOT_VERSION=none
export BUILD=0.19.1-nightly.20261213.9.1
export PATH="$tmp:$PATH"
cat > "$tmp/curl" <<'STUB'
#!/usr/bin/env bash
set -eu
while [[ "$1" != -o ]]; do shift; done
case "$3" in
  */download/nightly/download.cfg) printf '[release]\nversion="%s"\n' "$BUILD" > "$2" ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$tmp/curl"
INPUT_VERSION=nightly bash action/gdsuite-action.sh resolve
grep -Fx "gdsuite-version=$BUILD" "$GITHUB_OUTPUT"
INPUT_VERSION="$BUILD" bash action/gdsuite-action.sh resolve
if BUILD=0.19.0 INPUT_VERSION=nightly bash action/gdsuite-action.sh resolve > "$tmp/invalid"; then
  echo 'A stable version was accepted as a nightly' >&2
  exit 1
fi
