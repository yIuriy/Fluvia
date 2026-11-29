# Roda o AppClima em modo desenvolvimento.
# Garante o cargo no PATH mesmo em terminais abertos antes da instalação do Rust.
$cargo = Join-Path $env:USERPROFILE ".cargo\bin"
if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path $cargo)) {
    $env:PATH = "$cargo;$env:PATH"
}
Set-Location $PSScriptRoot
npm run tauri dev
