$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path (Join-Path $PSScriptRoot '..'))
& cargo build --workspace --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host 'Release-сборка создана в target/release. Для компиляции алгоритмов пользователю нужны Cargo, rustc и wasm32-unknown-unknown.'
