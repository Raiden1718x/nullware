#Requires -RunAsAdministrator
# Turns off Alienware Command Center entirely (nullware replaces it).
# All AWCC agents are launched by the DellTechHub service, so disabling it stops them.
# Undo: .\Enable-AWCC.ps1
$ErrorActionPreference = 'Stop'
$backup = Join-Path $PSScriptRoot 'DellTrimBackup'
New-Item -ItemType Directory -Force $backup | Out-Null

$svc = Get-CimInstance Win32_Service -Filter "Name='DellTechHub'"
"DellTechHub,$($svc.StartMode)" | Set-Content "$backup\techhub.txt"
Write-Host "Saved DellTechHub start mode ($($svc.StartMode))"

Stop-Service DellTechHub -Force
Set-Service DellTechHub -StartupType Disabled
Write-Host 'Disabled service: DellTechHub'

$procs = 'AWCC', 'AWCC.UCSubAgent', 'AWCC.SCSubAgent', 'AWPerformance.UCSubAgent',
         'AWPerformance.SCSubAgent', 'OCControl.Service', 'AlienFXSubAgent', 'GameEyeApp', 'Dell.TechHub'
foreach ($p in $procs) {
  Get-Process $p -ErrorAction SilentlyContinue | ForEach-Object { Stop-Process -Id $_.Id -Force; Write-Host "Stopped $p" }
}
Write-Host "`nDone. nullware is now the only thing controlling G-mode / power modes."
