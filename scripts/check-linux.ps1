# Lints and tests of the core, the CLI and msh-host on Linux, in a container (Docker Desktop
# must run). The desktop app is Windows only and is left out.
#   .\scripts\check-linux.ps1                      # everything
#   .\scripts\check-linux.ps1 -Package msh-export  # one crate
param([string]$Package = '')
# 'Continue', because PowerShell 5.1 otherwise treats stderr output of docker as an error.
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot

docker info --format '{{.ServerVersion}}' 2>$null | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Docker is not running (start Docker Desktop).' }

$what = if ($Package) { "-p $Package" } else { '--workspace --exclude msh-app' }
$steps = @(
    'rustup component add clippy 2>/dev/null',
    "cargo clippy --locked $what --all-targets -- -D warnings",
    "cargo test --locked $what --no-fail-fast"
) -join ' && '
# The repository is mounted read-only; build files and downloads stay in volumes of Docker.
# No debug information: the build files would need several times the space
docker run --rm -v "${root}:/src:ro" -v msh-linux-target:/target `
    -v msh-linux-cargo:/usr/local/cargo/registry -e CARGO_TARGET_DIR=/target -e CARGO_INCREMENTAL=0 `
    -e CARGO_PROFILE_DEV_DEBUG=0 -w /src `
    rust:1.99-bookworm sh -c $steps
if ($LASTEXITCODE -ne 0) { throw 'The checks on Linux failed.' }
Write-Host 'All checks on Linux passed.' -ForegroundColor Green
