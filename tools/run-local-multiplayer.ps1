$ErrorActionPreference = 'Stop'
$projectRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $projectRoot
& cargo build -p arena-server -p rust-arena-client
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$serverPath = Join-Path $projectRoot 'target/debug/arena-server.exe'
$clientPath = Join-Path $projectRoot 'target/debug/rust-arena-client.exe'
$serverProcess = Start-Process -FilePath $serverPath -WorkingDirectory $projectRoot -WindowStyle Hidden -PassThru
try {
    Start-Sleep -Seconds 1
    if ($serverProcess.HasExited) { throw 'Сервер завершился до запуска клиентов.' }
    $firstClient = Start-Process -FilePath $clientPath -WorkingDirectory $projectRoot -WindowStyle Normal -PassThru
    $secondClient = Start-Process -FilePath $clientPath -WorkingDirectory $projectRoot -WindowStyle Normal -PassThru
    Write-Host 'Откройте вкладку «Арена» в обоих клиентах. Сервер: ws://127.0.0.1:3000/ws.'
    Wait-Process -Id $firstClient.Id, $secondClient.Id
} finally {
    if (-not $serverProcess.HasExited) { Stop-Process -Id $serverProcess.Id }
}
