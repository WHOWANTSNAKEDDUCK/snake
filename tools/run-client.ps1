$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path (Join-Path $PSScriptRoot '..'))
& cargo run -p rust-arena-client -- @args
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
