#Requires -RunAsAdministrator
# Undoes Disable-AWCC.ps1: re-enables DellTechHub, which relaunches the AWCC agents.
$ErrorActionPreference = 'Stop'
$f = Join-Path $PSScriptRoot 'DellTrimBackup\techhub.txt'
$mode = if (Test-Path $f) { (Get-Content $f).Split(',')[1] } else { 'Auto' }
$map = @{ Auto = 'Automatic'; Manual = 'Manual'; Disabled = 'Disabled' }
Set-Service DellTechHub -StartupType $map[$mode]
Start-Service DellTechHub
Write-Host "DellTechHub restored ($mode) and started. AWCC agents come back within ~30s; open AWCC from the Start menu."
