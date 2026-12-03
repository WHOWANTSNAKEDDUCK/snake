$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path (Join-Path $PSScriptRoot '..'))
$checks = @(
    @('fmt', '--all', '--', '--check'),
    @('check', '--workspace', '--all-targets'),
    @('build', '--workspace'),
    @('test', '--workspace'),
    @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings'),
    @('check', '-p', 'snake-sdk', '--target', 'wasm32-unknown-unknown')
)
foreach ($check in $checks) {
    Write-Host "cargo $($check -join ' ')"
    & cargo @check
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
