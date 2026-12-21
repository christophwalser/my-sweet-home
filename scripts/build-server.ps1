# Builds the server for the browser version for Linux, in a container (Docker Desktop must run).
#   .\scripts\build-server.ps1
# Results in target-linux\:
#   msh-server.tar.gz  the program and its page, for updates (scripts\deploy-server.ps1)
#   msh-setup.tar.gz   the same with the files of the first installation (deploy\server\SETUP.md)
# 'Continue', because PowerShell 5.1 otherwise treats stderr output of docker as an error.
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root 'target-linux'
New-Item -ItemType Directory -Force $out | Out-Null

docker info --format '{{.ServerVersion}}' 2>$null | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Docker is not running (start Docker Desktop).' }

Push-Location (Join-Path $root 'app')
try {
    pnpm exec tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw 'The user interface has type errors.' }
    pnpm exec vite build --outDir ../target-linux/web --emptyOutDir
    if ($LASTEXITCODE -ne 0) { throw 'Building the user interface failed.' }
} finally {
    Pop-Location
}

$steps = @(
    'set -e'
    'cargo build --profile server --locked -p msh-server'
    'pack="tar --owner=0 --group=0 --sort=name"'
    'mkdir -p /p/msh-setup'
    'cp /target/server/msh-server /p/ && cp -r /out/web /p/web'
    '$pack -C /p -czf /p/msh-setup/msh-server.tar.gz msh-server web'
    'cd /src/deploy/server && cp setup.sh msh-install msh-server.service SETUP.md nginx.conf /p/msh-setup/'
    'cp /p/msh-setup/msh-server.tar.gz /out/'
    '$pack -C /p -czf /out/msh-setup.tar.gz msh-setup'
) -join "`n"
# The repository is mounted read-only; build files and downloads stay in volumes of Docker
docker run --rm -v "${root}:/src:ro" -v "${out}:/out" -v msh-linux-target:/target `
    -v msh-linux-cargo:/usr/local/cargo/registry -e CARGO_TARGET_DIR=/target -w /src `
    rust:1.99-bookworm sh -c ($steps -replace '"', '\"')
if ($LASTEXITCODE -ne 0) { throw 'Building the server failed.' }
Get-ChildItem $out -Filter 'msh-*.tar.gz' | Select-Object Name, Length, LastWriteTime
