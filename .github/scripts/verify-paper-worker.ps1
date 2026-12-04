param(
    [Parameter(Mandatory)][string]$CliPath,
    [Parameter(Mandatory)][string]$StandalonePath
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Join-Path $env:RUNNER_TEMP ('hydra-worker-smoke-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$env:LOCALAPPDATA = $root
$env:APPDATA = $root
$db = Join-Path $root 'paper.db'
$seed = & $CliPath --no-banner paper-service create --kind offline_demo --db $db
if ($LASTEXITCODE -ne 0) { throw 'Could not create isolated demo session' }
$before = $seed | ConvertFrom-Json
& $StandalonePath --paper-service-worker --session $before.session_id --db $db --root $root --max-ticks 1 --ws-url ws://127.0.0.1:1 --info-url http://127.0.0.1:1/info | Out-Null
if ($LASTEXITCODE -ne 1) { throw "Unexpected paper worker exit code $LASTEXITCODE" }
$log = Join-Path $root 'Hydra/logs/cockpit-startup.log'
if (!(Select-String -LiteralPath $log -SimpleMatch 'the public-feed worker requires a public_paper session')) {
  throw 'Standalone worker did not record a session-kind refusal'
}
$list = & $CliPath --no-banner paper-service list --db $db
if ($LASTEXITCODE -ne 0) { throw 'Could not read isolated demo session' }
$after = ($list | ConvertFrom-Json) | Where-Object session_id -eq $before.session_id
if (($after | ConvertTo-Json -Depth 20 -Compress) -ne ($before | ConvertTo-Json -Depth 20 -Compress)) {
  throw 'The refused worker modified the isolated demo session'
}
