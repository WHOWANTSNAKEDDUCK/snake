@echo off
setlocal
cd /d "%~dp0"
set "ARENA_BIND=127.0.0.1:3000"
if /i "%~1"=="--lan" set "ARENA_BIND=0.0.0.0:3000"
if /i "%~2"=="--lan" set "ARENA_BIND=0.0.0.0:3000"
set "ARENA_SETUP=0"
if /i "%~1"=="--setup" set "ARENA_SETUP=1"
if /i "%~2"=="--setup" set "ARENA_SETUP=1"

where cargo >nul 2>nul || (echo Rust and Cargo are required. & exit /b 1)
where node >nul 2>nul || (echo Node.js is required. & exit /b 1)
where npm.cmd >nul 2>nul || (echo npm is required. & exit /b 1)
where powershell.exe >nul 2>nul || (echo Windows PowerShell is required. & exit /b 1)

call npm.cmd ci --prefix web || exit /b 1
call npm.cmd run build --prefix web || exit /b 1
rem Общий путь к базе сервера с сохранением прежней локальной базы.
if not defined ARENA_DB if not exist ".arena-data\arena.sqlite3" if exist ".arena-dataarena.sqlite3" set "ARENA_DB=.arena-dataarena.sqlite3"
if not defined ARENA_DB set "ARENA_DB=.arena-data\arena.sqlite3"
echo.
echo Open http://127.0.0.1:3000
if "%ARENA_BIND%"=="0.0.0.0:3000" if not defined ARENA_PUBLIC_URL echo LAN: http://TEACHER-IPv4:3000  ^(see ipconfig^)
echo Press Ctrl+C to stop the server.
powershell.exe -NoProfile -Command "$ErrorActionPreference='Stop'; if (($env:ARENA_SETUP -eq '1' -or -not (Test-Path -LiteralPath $env:ARENA_DB)) -and -not $env:ARENA_ADMIN_PASSWORD) { $s=Read-Host 'Admin password (at least 12 characters)' -AsSecureString; $env:ARENA_ADMIN_PASSWORD=[pscredential]::new('administrator',$s).GetNetworkCredential().Password }; try { & cargo run --release --locked -p arena-server -- --bind $env:ARENA_BIND; exit $LASTEXITCODE } finally { Remove-Item Env:ARENA_ADMIN_PASSWORD -ErrorAction SilentlyContinue }"
exit /b %errorlevel%
