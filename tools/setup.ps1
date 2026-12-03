$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path (Join-Path $PSScriptRoot '..'))
foreach ($program in @('git', 'rustc', 'cargo', 'rustup')) {
    if (-not (Get-Command $program -ErrorAction SilentlyContinue)) {
        throw "Не найден $program. Установите Rust stable/MSVC и Git согласно README."
    }
}
$targets = @(rustup target list --installed)
if ($targets -notcontains 'wasm32-unknown-unknown') {
    throw 'Не установлена цель wasm32-unknown-unknown. Выполните rustup target add wasm32-unknown-unknown.'
}
rustc --version
cargo --version
Write-Host 'Окружение готово. Зависимости будут получены Cargo при сборке.'
