$ErrorActionPreference = 'Stop'
Get-Command cargo, node, npm.cmd | Out-Null
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$backend = $null

Push-Location $root
try {
    & npm.cmd ci --prefix web
    if ($LASTEXITCODE -ne 0) { throw 'Не удалось установить зависимости веб-клиента.' }

    $build = & cargo build --locked -p arena-server --message-format=json
    if ($LASTEXITCODE -ne 0) { throw 'Не удалось собрать сервер.' }
    $artifacts = $build | ConvertFrom-Json | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'arena-server' -and $_.executable
    }
    $executable = ($artifacts | Select-Object -Last 1).executable
    if (-not $executable) { throw 'Cargo не вернул путь к исполняемому файлу.' }

    $backend = Start-Process -FilePath $executable -WindowStyle Hidden -PassThru
    $deadline = (Get-Date).AddSeconds(8)
    do {
        if ($backend.HasExited) { throw 'Сервер завершился при запуске. Проверь порт 3000.' }
        try {
            $health = Invoke-WebRequest 'http://127.0.0.1:3000/health' -UseBasicParsing -TimeoutSec 1
            if ($health.StatusCode -eq 200) { break }
        } catch {
            Start-Sleep -Milliseconds 150
        }
    } while ((Get-Date) -lt $deadline)
    if (-not $health -or $backend.HasExited) { throw 'Сервер не ответил на /health.' }

    Write-Host 'Открой http://127.0.0.1:5173 в браузере.'
    & npm.cmd run dev --prefix web
    if ($LASTEXITCODE -ne 0) { throw 'Веб-клиент завершился с ошибкой.' }
} finally {
    if ($backend -and -not $backend.HasExited) { Stop-Process -Id $backend.Id }
    Pop-Location
}
