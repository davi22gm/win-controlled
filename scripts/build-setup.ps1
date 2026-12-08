# Gera o instalador completo: compila o app em release e o embute no instalador.
# Saida: target\release\WinControlled-setup.exe
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

cargo build --release -p wc-app
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$env:WC_PAYLOAD = (Resolve-Path "target\release\WinControlled.exe").Path
cargo build --release -p wc-setup
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$setup = Get-Item "target\release\WinControlled-setup.exe"
"{0}  ({1:N1} MB)" -f $setup.FullName, ($setup.Length / 1MB)
