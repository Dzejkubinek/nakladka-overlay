# Builds the release exe and puts it in the project root as Nakladka.exe.
# Usage: .\build.ps1          (build only)
#        .\build.ps1 -Run     (build, restart the running copy)
param([switch]$Run)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# A running copy locks the exe, so stop it before replacing.
Get-Process Nakladka -ErrorAction SilentlyContinue | Stop-Process
Start-Sleep -Milliseconds 300
Copy-Item target\release\overlay.exe Nakladka.exe -Force
Write-Host ("Gotowe: {0}  ({1:N0} KB)" -f (Resolve-Path Nakladka.exe), ((Get-Item Nakladka.exe).Length / 1KB))

if ($Run) { Start-Process .\Nakladka.exe }
