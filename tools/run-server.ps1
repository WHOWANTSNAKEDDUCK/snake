$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path (Join-Path $PSScriptRoot '..'))
& cargo run --locked -p arena-server -- @args
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
