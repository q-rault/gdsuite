#!/bin/sh
# Installs the gdsuite program on macOS or Linux, from the latest GitHub
# release, checked against the SHA-256 the release lists:
#
#   curl -fsSL https://github.com/q-rault/gdsuite/releases/latest/download/install.sh | sh
#
# GDSUITE_INSTALL_DIR: where to put it (default ~/.local/bin).
# GDSUITE_VERSION: stable (default), nightly, or an exact version.
set -eu

repo="https://github.com/q-rault/gdsuite/releases"
dir="${GDSUITE_INSTALL_DIR:-$HOME/.local/bin}"
case "${GDSUITE_VERSION:-stable}" in
  stable|latest) base="$repo/latest/download" ;;
  nightly) base="$repo/download/nightly" ;;
  *) base="$repo/download/v${GDSUITE_VERSION#v}" ;;
esac

fail() {
  echo "gdsuite install: $*" >&2
  exit 1
}

case "$(uname -s)" in
  Darwin) os=apple-darwin ;;
  Linux) os=unknown-linux-musl ;;
  *) fail "no gdsuite for $(uname -s): on Windows, use install.ps1" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) fail "no gdsuite for $(uname -m)" ;;
esac
# An Intel shell under Rosetta still runs on Apple Silicon.
if [ "$os" = apple-darwin ] && [ "$arch" = x86_64 ] &&
  [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then
  arch=aarch64
fi
target="$arch-$os"

if command -v curl >/dev/null 2>&1; then
  fetch() { curl -fsSL --retry 3 -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
  fetch() { wget -q -O "$2" "$1"; }
else
  fail "needs curl or wget"
fi
if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d ' ' -f 1; }
elif command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
else
  fail "needs sha256sum or shasum"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fetch "$base/download.cfg" "$tmp/download.cfg" || fail "can't read $base/download.cfg"
if [ "${GDSUITE_VERSION:-}" = nightly ]; then
  version=$(sed -n 's/^version="\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*-nightly\.[0-9]\{8\}\.[0-9][0-9]*\.[0-9][0-9]*\)"$/\1/p' "$tmp/download.cfg")
  [ -n "$version" ] || fail "invalid nightly manifest"
  base="$repo/download/v$version"
fi
# The [target] section's file= and sha256=.
value() {
  sed -n "/^\[$target\]/,/^\[/s/^$1=\"\(.*\)\"/\1/p" "$tmp/download.cfg"
}
file=$(value file)
want=$(value sha256)
[ -n "$file" ] && [ -n "$want" ] || fail "the release has no gdsuite for $target"

echo "Downloading $file"
fetch "$base/$file" "$tmp/$file" || fail "can't download $base/$file"
got=$(sha256 "$tmp/$file")
[ "$got" = "$want" ] || fail "$file has SHA-256 $got, not $want: nothing installed"
tar xzf "$tmp/$file" -C "$tmp" gdsuite

mkdir -p "$dir"
mv "$tmp/gdsuite" "$dir/gdsuite"
chmod +x "$dir/gdsuite"
echo "Installed $("$dir/gdsuite" --version) in $dir"
case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    echo
    echo "$dir is not on your PATH. Add this line to your shell's startup file"
    echo "(~/.zshrc, ~/.bashrc), then open a new terminal:"
    echo
    echo "  export PATH=\"$dir:\$PATH\""
    ;;
esac
