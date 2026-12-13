#!/usr/bin/env bash
# The steps of the GDSuite GitHub Action (action.yml, at the root of this
# repository): `gdsuite-action.sh <step>`. The action passes its inputs as
# INPUT_* variables. Runs on Linux, macOS (bash 3.2) and Windows (Git Bash).
set -euo pipefail

# The oldest Godot GDSuite supports.
MIN_GODOT_MAJOR=4
MIN_GODOT_MINOR=6

GDSUITE_REPO="${GDSUITE_REPO:-q-rault/gdsuite}"
GODOT_REPO="godotengine/godot-builds"

# Messages for the run's summary. Written to a file and printed on exit,
# since many come from a $(...) whose output is a value.
MESSAGES=$(mktemp)
trap 'status=$?; cat "$MESSAGES"; rm -f "$MESSAGES"; exit $status' EXIT

die() {
  echo "::error::$*" >> "$MESSAGES"
  exit 1
}

warn() {
  echo "::warning::$*" >> "$MESSAGES"
}

output() {
  echo "$1=$2" >> "${GITHUB_OUTPUT:-/dev/null}"
}

# Functions that can fail set a variable instead of printing a value: errexit
# is off in $(...) (bash 3.2 has no inherit_errexit).

# PROJECT: the folder the action runs gdsuite in.
find_project() {
  PROJECT="${INPUT_PROJECT:-.}"
  [ -d "$PROJECT" ] || die "The project folder '$PROJECT' does not exist. Set the action's 'project-root' input to the folder with project.godot."
}

# GODOT_PROJECT: the folder with project.godot, the project folder or
# `[project] root` of its gdsuite.toml.
find_godot_project() {
  local dir root
  find_project
  dir="$PROJECT"
  if [ ! -f "$dir/project.godot" ] && [ -f "$dir/gdsuite.toml" ]; then
    root=$(awk '
      /^[[:space:]]*\[/ { in_project = ($0 ~ /^[[:space:]]*\[project\][[:space:]]*$/) }
      in_project && /^[[:space:]]*root[[:space:]]*=/ {
        sub(/^[^=]*=[[:space:]]*"/, ""); sub(/".*$/, ""); print; exit
      }' "$dir/gdsuite.toml")
    [ -n "$root" ] && dir="$dir/$root"
  fi
  [ -f "$dir/project.godot" ] || die "No project.godot in '$dir'. Set the action's 'project-root' input to the folder with project.godot."
  GODOT_PROJECT="$dir"
}

# "4.6" from `config/features=PackedStringArray("4.6", "Forward Plus")`.
project_godot_minor() {
  sed -n 's/^config\/features=PackedStringArray(\(.*\))[[:space:]]*$/\1/p' "$1" \
    | tr ',' '\n' | tr -d ' "\r' | grep -E '^[0-9]+\.[0-9]+$' | head -n 1 || true
}

# GODOT_RELEASE: the newest stable patch of a Godot minor version, 4.6 ->
# 4.6.3-stable.
latest_godot_patch() {
  local minor="$1" tags patch
  if tags=$(git ls-remote --tags --refs "https://github.com/${GODOT_REPO}" "${minor}-stable" "${minor}.*-stable" 2>/dev/null); then
    patch=$(printf '%s\n' "$tags" | sed -n "s|.*refs/tags/${minor//./\\.}\\.\\([0-9][0-9]*\\)-stable\$|\\1|p" | sort -n | tail -n 1)
    if [ -n "$patch" ]; then
      GODOT_RELEASE="${minor}.${patch}-stable"
      return
    fi
    if printf '%s\n' "$tags" | grep -q "refs/tags/${minor}-stable\$"; then
      GODOT_RELEASE="${minor}-stable"
      return
    fi
    die "Godot ${minor} has no stable release yet. Give a prerelease in the 'godot-version' input, such as ${minor}-rc1."
  fi
  warn "Could not list the Godot releases; using ${minor}-stable."
  GODOT_RELEASE="${minor}-stable"
}

# GODOT_RELEASE: the Godot release to install, such as 4.6.3-stable.
resolve_godot() {
  local wanted="${INPUT_GODOT_VERSION:-}" source minor major rest
  wanted="${wanted#v}"
  if [ -n "$wanted" ]; then
    source="the 'godot-version' input"
  else
    local file
    find_godot_project
    file="$GODOT_PROJECT/project.godot"
    wanted=$(project_godot_minor "$file")
    [ -n "$wanted" ] || die "$file does not say which Godot it is for (no version in config/features). Set the action's 'godot-version' input, such as godot-version: '4.8'."
    source="$file"
  fi
  case "$wanted" in
    [0-9]*.[0-9]*) ;;
    *) die "'$wanted' from $source is not a Godot version, such as 4.8 or 4.7.2." ;;
  esac
  major="${wanted%%.*}"
  rest="${wanted#*.}"
  minor="${rest%%[!0-9]*}"
  if [ "$major" -lt "$MIN_GODOT_MAJOR" ] || { [ "$major" -eq "$MIN_GODOT_MAJOR" ] && [ "$minor" -lt "$MIN_GODOT_MINOR" ]; }; then
    die "GDSuite needs Godot ${MIN_GODOT_MAJOR}.${MIN_GODOT_MINOR} or newer, and $source asks for Godot ${wanted}."
  fi
  case "$wanted" in
    *-*) GODOT_RELEASE="$wanted" ;;                 # 4.8-rc1, 4.7.2-stable
    *.*.*) GODOT_RELEASE="${wanted}-stable" ;;      # 4.7.2
    *) latest_godot_patch "${major}.${minor}" ;;     # 4.8
  esac
}

# GDSUITE_VERSION: the newest stable gdsuite release, found without the API
# (no rate limit, no token).
latest_gdsuite() {
  local url
  url=$(curl -fsSLo /dev/null -w '%{url_effective}' "https://github.com/${GDSUITE_REPO}/releases/latest") \
    || die "Could not find the latest GDSuite release."
  url="${url##*/tag/v}"
  case "$url" in
    [0-9]*) GDSUITE_VERSION="$url" ;;
    *) die "Could not find the latest GDSuite release." ;;
  esac
}

# GDSUITE_VERSION: the gdsuite version to install, the input, else the
# version of the project's addon (the team's version, as in the editor), else
# the latest.
resolve_gdsuite() {
  local wanted="${INPUT_VERSION:-}" cfg
  wanted="${wanted#v}"
  if [ "$wanted" = nightly ]; then
    cfg=$(mktemp)
    curl -fsSL --retry 3 -o "$cfg" "https://github.com/${GDSUITE_REPO}/releases/download/nightly/download.cfg" \
      || die "Could not read the nightly channel."
    GDSUITE_VERSION=$(ini_value "$cfg" release version)
    rm -f "$cfg"
    [[ "$GDSUITE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+-nightly\.[0-9]{8}\.[0-9]+\.[0-9]+$ ]] || die "Invalid nightly version."
    return
  fi
  if [ -n "$wanted" ] && [ "$wanted" != latest ] && [ "$wanted" != stable ]; then
    GDSUITE_VERSION="$wanted"
    return
  fi
  if [ -z "$wanted" ]; then
    find_godot_project
    cfg="$GODOT_PROJECT/addons/gdsuite/plugin.cfg"
    if [ -f "$cfg" ]; then
      wanted=$(sed -n 's/^version="\(.*\)"[[:space:]]*$/\1/p' "$cfg" | tr -d '\r' | head -n 1)
      if [ -n "$wanted" ]; then
        echo "GDSuite ${wanted}, the version of the project's addon (addons/gdsuite/plugin.cfg)"
        GDSUITE_VERSION="$wanted"
        return
      fi
    fi
  fi
  latest_gdsuite
}

step_resolve() {
  if [ "${INPUT_GODOT_VERSION:-}" = none ]; then
    GODOT_RELEASE=""
  else
    resolve_godot
  fi
  resolve_gdsuite
  echo "Godot ${GODOT_RELEASE:-none}, GDSuite ${GDSUITE_VERSION}"
  output godot-version "$GODOT_RELEASE"
  output gdsuite-version "$GDSUITE_VERSION"
  [ -z "$GODOT_RELEASE" ] || output godot-dir "${RUNNER_TEMP:-/tmp}/gdsuite-action/godot-${GODOT_RELEASE}"
}

# A path as Windows programs and the runner want it, on Windows.
native_path() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -w "$1"
  else
    printf '%s\n' "$1"
  fi
}

# Extracts a zip archive into DIR, every file or only MEMBER: with unzip, or
# PowerShell's Expand-Archive where there is no unzip (Windows runners).
unzip_to() {
  local archive="$1" dir="$2" member="${3:-}"
  mkdir -p "$dir"
  if command -v unzip >/dev/null 2>&1; then
    unzip -qo "$archive" ${member:+"$member"} -d "$dir"
  elif command -v powershell >/dev/null 2>&1; then
    local unpacked="$dir/.unzip"
    rm -rf "$unpacked"
    powershell -NoProfile -NonInteractive -Command \
      "Expand-Archive -Force -LiteralPath '$(native_path "$archive")' -DestinationPath '$(native_path "$unpacked")'" \
      || die "Could not extract $archive."
    if [ -n "$member" ]; then
      mv -f "$unpacked/$member" "$dir/"
    else
      cp -R "$unpacked/." "$dir/"
    fi
    rm -rf "$unpacked"
  else
    die "Neither unzip nor PowerShell is installed: one is needed to extract $archive."
  fi
}


platform() {
  printf '%s:%s\n' "${RUNNER_OS:-$(uname -s)}" "${RUNNER_ARCH:-$(uname -m)}"
}

# Godot 4.8 has no universal macOS build: one per architecture. `version` is a
# release name, such as 4.7.2-stable or 4.8-stable.
macos_zip() {
  local number="${1%%-*}" major minor
  major="${number%%.*}"
  minor="$(printf '%s' "$number" | cut -d. -f2)"
  if [ "$major" -gt 4 ] || [ "$minor" -ge 8 ]; then
    case "$(platform)" in
      *:ARM64 | *:arm64 | *:aarch64) echo "macos.arm64.zip" ;;
      *) echo "macos.x86_64.zip" ;;
    esac
  else
    echo "macos.universal.zip"
  fi
}

step_install_godot() {
  local version="$INPUT_GODOT_RELEASE" dir="$INPUT_GODOT_DIR" zip exe
  case "$(platform)" in
    Linux:X64 | Linux:x86_64) zip="linux.x86_64.zip" exe="Godot_v${version}_linux.x86_64" ;;
    Linux:ARM64 | Linux:aarch64) zip="linux.arm64.zip" exe="Godot_v${version}_linux.arm64" ;;
    Windows:*) zip="win64.exe.zip" exe="Godot_v${version}_win64_console.exe" ;;
    macOS:* | Darwin:*) zip="$(macos_zip "$version")" exe="Godot.app/Contents/MacOS/Godot" ;;
    *) die "No Godot build for $(platform)." ;;
  esac
  zip="Godot_v${version}_${zip}"
  exe="$dir/$exe"
  if [ ! -f "$exe" ]; then
    echo "Downloading Godot ${version}"
    mkdir -p "$dir"
    curl -fsSL --retry 3 -o "$dir/godot.zip" \
      "https://github.com/${GODOT_REPO}/releases/download/${version}/${zip}" \
      || die "Could not download Godot ${version} (${zip}). Check the 'godot-version' input, or project.godot."
    unzip_to "$dir/godot.zip" "$dir"
    rm "$dir/godot.zip"
  fi
  chmod +x "$exe" 2>/dev/null || true
  exe=$(native_path "$exe")
  echo "GODOT_EXE=$exe" >> "$GITHUB_ENV"
  output godot-exe "$exe"
}

# From standard input: on Windows, sha256sum puts a backslash before the
# hash of a path with backslashes.
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum < "$1" | cut -d ' ' -f 1
  else
    shasum -a 256 < "$1" | cut -d ' ' -f 1
  fi
}

# The value of `key` in the `[section]` of an ini file.
ini_value() {
  awk -v section="[$2]" -v key="$3" '
    /^\[/ { in_section = ($0 == section) }
    in_section && index($0, key "=") == 1 {
      value = substr($0, length(key) + 2); gsub(/"/, "", value); print value; exit
    }' "$1" | tr -d '\r'
}

step_install_gdsuite() {
  local version="$INPUT_GDSUITE_VERSION" target base dir archive file expected actual
  case "$(platform)" in
    Linux:X64 | Linux:x86_64) target=x86_64-unknown-linux-musl ;;
    Linux:ARM64 | Linux:aarch64) target=aarch64-unknown-linux-musl ;;
    # Windows on ARM runs the x64 build.
    Windows:X64 | Windows:ARM64) target=x86_64-pc-windows-msvc ;;
    macOS:ARM64 | Darwin:arm64) target=aarch64-apple-darwin ;;
    macOS:X64 | Darwin:x86_64) target=x86_64-apple-darwin ;;
    *) die "No GDSuite build for $(platform)." ;;
  esac
  base="https://github.com/${GDSUITE_REPO}/releases/download/v${version}"
  dir="${RUNNER_TEMP:-/tmp}/gdsuite-action/gdsuite-${version}"
  mkdir -p "$dir/bin"
  case "$target" in
    *windows*) file="gdsuite-v${version}-${target}.zip" ;;
    *) file="gdsuite-v${version}-${target}.tar.gz" ;;
  esac
  expected=""
  # download.cfg (GDSuite 0.9 and newer) holds each archive's SHA-256.
  if curl -fsSL --retry 3 -o "$dir/download.cfg" "$base/download.cfg" 2>/dev/null; then
    if ! grep -q "^\[${target}\]" "$dir/download.cfg"; then
      die "GDSuite ${version} has no build for ${target}. Use a newer version, or another runner."
    fi
    file=$(ini_value "$dir/download.cfg" "$target" file)
    expected=$(ini_value "$dir/download.cfg" "$target" sha256)
  fi
  if [[ "$version" == *-nightly.* && -z "$expected" ]]; then
    die "Missing checksum for nightly $version."
  fi
  archive="$dir/$file"
  echo "Downloading GDSuite ${version} (${file})"
  curl -fsSL --retry 3 -o "$archive" "$base/$file" \
    || die "Could not download GDSuite ${version} for ${target}. Is v${version} a release of ${GDSUITE_REPO}?"
  if [ -n "$expected" ]; then
    actual=$(sha256_of "$archive")
    [ "$actual" = "$expected" ] || die "The GDSuite archive's SHA-256 is ${actual}, not ${expected} as the release says."
  fi
  case "$file" in
    *.zip) unzip_to "$archive" "$dir/bin" gdsuite.exe ;;
    *) tar -xzf "$archive" -C "$dir/bin" gdsuite ;;
  esac
  rm "$archive"
  native_path "$dir/bin" >> "$GITHUB_PATH"
  "$dir/bin/gdsuite" --version
}

# Tools built from another source (`[tools] <tool>_source`) need setup.
step_setup() {
  local dir
  find_project
  dir="$PROJECT"
  if [ -f "$dir/gdsuite.toml" ] && grep -Eq '^[[:space:]]*[a-z]+_source[[:space:]]*=' "$dir/gdsuite.toml"; then
    (cd "$dir" && gdsuite setup --output plain)
  fi
}

# The project's path from the repository's root, as code scanning wants it.
sarif_prefix() {
  local dir="$1" workspace
  workspace="${GITHUB_WORKSPACE:-$PWD}"
  dir=$(cd "$dir" && pwd -P)
  workspace=$(cd "$workspace" && pwd -P)
  case "$dir" in
    "$workspace") echo "" ;;
    "$workspace"/*) echo "${dir#"$workspace"/}/" ;;
    *) echo "" ;;
  esac
}

# Problems, as SARIF, with paths from the repository's root.
step_sarif() {
  local dir out prefix tool
  find_project
  dir="$PROJECT"
  out="${RUNNER_TEMP:-/tmp}/gdsuite-action/sarif"
  mkdir -p "$out"
  prefix=$(sarif_prefix "$dir")
  for tool in lint compile; do
    # Problems make these exit with an error: the check step reports them.
    if [ "$tool" = compile ] && [ -z "${GODOT_EXE:-}" ]; then
      # Without Godot: the checks gdcompile makes on its own.
      (cd "$dir" && gdsuite compile --fast --format sarif) > "$out/$tool.raw.sarif" || true
    else
      (cd "$dir" && gdsuite "$tool" --format sarif) > "$out/$tool.raw.sarif" || true
    fi
    if [ ! -s "$out/$tool.raw.sarif" ]; then
      warn "gdsuite $tool wrote no SARIF: its problems will not show on the pull request"
      rm -f "$out/$tool.raw.sarif"
      continue
    fi
    if command -v jq >/dev/null 2>&1; then
      jq --arg prefix "$prefix" '
        (.. | objects | select(has("artifactLocation")) | .artifactLocation) |=
          (if (.uri // "" | test("^[a-zA-Z][a-zA-Z0-9+.-]*:|^/")) then . else (.uri = $prefix + .uri | del(.uriBaseId)) end)
      ' "$out/$tool.raw.sarif" > "$out/$tool.sarif"
      rm "$out/$tool.raw.sarif"
    else
      [ -z "$prefix" ] || warn "jq is missing: problems in ${prefix} may not show on the right files."
      mv "$out/$tool.raw.sarif" "$out/$tool.sarif"
    fi
    output "$tool" true
  done
  output dir "$out"
  # One category per tool and project, so that two projects do not replace
  # each other's results.
  output category-suffix "$(printf '%s' "${prefix%/}" | tr -c 'A-Za-z0-9._-' '-' | sed 's/^\(.\)/-\1/')"
}

# Runs test, then check, and fails when either fails. Tests first: the
# first `gdsuite test` installs the gdtest addon (addons/gdtest) when the
# project has not committed it, and the check's compile step needs it to
# compile the tests.
step_run() {
  local status=0 step_status run_test="${INPUT_TEST:-auto}"
  find_project
  cd "$PROJECT"
  if [ "$run_test" = auto ]; then
    if [ -d test ] || { [ -f gdsuite.toml ] && grep -q '^[[:space:]]*default_test_target' gdsuite.toml; }; then
      run_test=true
    else
      echo "No test/ folder: not running tests (set 'test: true' to run them anyway)."
      run_test=false
    fi
  fi
  if [ "$run_test" = true ]; then
    step_status=0
    echo "::group::gdsuite test"
    gdsuite test || step_status=$?
    echo "::endgroup::"
    if [ "$step_status" -ne 0 ]; then
      echo "::error::gdsuite test failed (exit code ${step_status})"
      status=$step_status
    fi
  fi
  if [ "${INPUT_CHECK:-true}" = true ]; then
    step_status=0
    echo "::group::gdsuite check"
    gdsuite check || step_status=$?
    echo "::endgroup::"
    if [ "$step_status" -ne 0 ]; then
      echo "::error::gdsuite check failed (exit code ${step_status})"
      status=$step_status
    fi
  fi
  return "$status"
}

case "${1:-}" in
  resolve) step_resolve ;;
  install-godot) step_install_godot ;;
  install-gdsuite) step_install_gdsuite ;;
  setup) step_setup ;;
  sarif) step_sarif ;;
  run) step_run ;;
  *) die "usage: $0 resolve|install-godot|install-gdsuite|setup|sarif|run" ;;
esac
