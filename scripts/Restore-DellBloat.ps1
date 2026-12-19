#Requires -RunAsAdministrator
# Undoes Trim-DellBloat.ps1 using the backup it made.
$ErrorActionPreference = 'Stop'
$backup = Join-Path $PSScriptRoot 'DellTrimBackup'

reg import "$backup\AgentRegistration.reg"
Write-Host 'Restored TechHub subagent registrations.'

$map = @{ Auto = 'Automatic'; Manual = 'Manual'; Disabled = 'Disabled' }
Import-Csv "$backup\services.csv" | ForEach-Object {
  Set-Service $_.Name -StartupType $map[$_.StartMode]
  if ($_.StartMode -eq 'Auto') { Start-Service $_.Name -ErrorAction SilentlyContinue }
  Write-Host "Restored service $($_.Name) -> $($_.StartMode)"
}

Restart-Service DellTechHub -Force
Write-Host 'Done. Everything is back to how Dell shipped it.'
