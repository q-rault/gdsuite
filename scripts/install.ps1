# Installs the gdsuite program on Windows, from the latest GitHub release,
# checked against the SHA-256 the release lists. In PowerShell:
#
#   irm https://github.com/q-rault/gdsuite/releases/latest/download/install.ps1 | iex
#
# $env:GDSUITE_INSTALL_DIR: where to put it (default %LOCALAPPDATA%\gdsuite\bin),
# added to your user PATH.
# $env:GDSUITE_VERSION: stable (default), nightly, or an exact version.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = 'https://github.com/q-rault/gdsuite/releases'
$dir = if ($env:GDSUITE_INSTALL_DIR) { $env:GDSUITE_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'gdsuite\bin' }
$base = if ($env:GDSUITE_VERSION -eq "nightly") { "$repo/download/nightly" } elseif ($env:GDSUITE_VERSION -and $env:GDSUITE_VERSION -notin "stable", "latest") { "$repo/download/v$($env:GDSUITE_VERSION.TrimStart('v'))" } else { "$repo/latest/download" }
$target = 'x86_64-pc-windows-msvc'

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("gdsuite-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    # Served as a binary file: read from disk, not from .Content (bytes).
    $cfgPath = Join-Path $tmp 'download.cfg'
    Invoke-WebRequest -UseBasicParsing "$base/download.cfg" -OutFile $cfgPath
    $cfg = (Get-Content -Raw $cfgPath) -replace "`r", ''
    if ($env:GDSUITE_VERSION -eq "nightly") {
        $nightly = [regex]::Match($cfg, '(?m)^version="(\d+\.\d+\.\d+-nightly\.\d{8}\.\d+\.\d+)"$').Groups[1].Value
        if (-not $nightly) { throw "Invalid nightly manifest" }
        $base = "$repo/download/v$nightly"
    }
    # The [target] section's file= and sha256=.
    $section = [regex]::Match($cfg, '(?ms)^\[' + $target + '\][^\n]*\n(.*?)(?=^\[|\z)').Groups[1].Value
    $file = [regex]::Match($section, '(?m)^file="(.*)"').Groups[1].Value
    $want = [regex]::Match($section, '(?m)^sha256="(.*)"').Groups[1].Value
    if (-not $file -or -not $want) { throw "the release has no gdsuite for $target" }

    Write-Host "Downloading $file"
    $zip = Join-Path $tmp $file
    Invoke-WebRequest -UseBasicParsing "$base/$file" -OutFile $zip
    $got = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
    if ($got -ne $want) { throw "$file has SHA-256 $got, not ${want}: nothing installed" }
    Expand-Archive -Force $zip -DestinationPath $tmp

    New-Item -ItemType Directory -Force $dir | Out-Null
    Move-Item -Force (Join-Path $tmp 'gdsuite.exe') (Join-Path $dir 'gdsuite.exe')
    $version = & (Join-Path $dir 'gdsuite.exe') --version
    Write-Host "Installed $version in $dir"

    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not (($path -split ';') -contains $dir)) {
        [Environment]::SetEnvironmentVariable('Path', ($(if ($path) { "$path;" }) + $dir), 'User')
        Write-Host "Added $dir to your PATH: open a new terminal to use gdsuite."
    }
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
