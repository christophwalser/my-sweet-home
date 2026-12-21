# Builds the server and installs it in its container, through the key made for this
# (deploy\server\SETUP.md). The container checks the package and takes a version back that does
# not run; open homes keep their unsaved changes.
#   .\scripts\deploy-server.ps1                               # address and key: local.json
#   .\scripts\deploy-server.ps1 -Target 192.0.2.10 -Key C:\keys\msh-deploy
#   .\scripts\deploy-server.ps1 -NoBuild                      # the package built last
# deploy\server\local.json (ignored by git): { "target": "192.0.2.10", "key": "C:\\keys\\msh-deploy" }
param([string]$Target = '', [string]$Key = '', [switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$settings = Join-Path $root 'deploy\server\local.json'
if (Test-Path $settings) {
    $local = Get-Content $settings -Raw | ConvertFrom-Json
    if (-not $Target) { $Target = $local.target }
    if (-not $Key) { $Key = $local.key }
}
if (-not $Target -or -not $Key) { throw 'Give -Target and -Key, or write them to deploy\server\local.json.' }
if (-not (Test-Path $Key)) { throw "There is no key $Key." }

if (-not $NoBuild) { & (Join-Path $PSScriptRoot 'build-server.ps1') | Out-Host }
$package = Join-Path $root 'target-linux\msh-server.tar.gz'
if (-not (Test-Path $package)) { throw 'There is no package; run without -NoBuild.' }

# Start-Process hands the file over as it is; a pipeline of PowerShell would change its bytes
# The container is remembered beside the key, not among the hosts of the user
$hosts = ("$Key.known_hosts" -replace '\\', '/')
$options = @('-T', '-i', "`"$Key`"", '-o', 'IdentitiesOnly=yes', '-o', 'BatchMode=yes',
    '-o', "`"UserKnownHostsFile=\`"$hosts\`"`"",
    '-o', 'StrictHostKeyChecking=accept-new', '-o', 'ConnectTimeout=10', "msh-deploy@$Target")
$ssh = Start-Process ssh -ArgumentList $options -RedirectStandardInput $package -NoNewWindow -Wait -PassThru
if ($ssh.ExitCode -ne 0) { throw 'The update failed; the message above says which version runs.' }
