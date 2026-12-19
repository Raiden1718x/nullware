#Requires -RunAsAdministrator
<#
  Trims Dell TechHub down to just the Alienware Command Center / G-mode pieces.

  KEEPS (TechHub subagents): AWCC.UCSubAgent, AWCC.SCSubAgent,
        AWPerformance SC/UC (G-mode, fans, OCControl), AlienFXSubAgent (lighting)
  KEEPS (services): DellTechHub (launcher), FusionService, Dell Command | Power Manager
  REMOVES (TechHub subagents): Analytics, Instrumentation, DataManager,
        Connected Service Delivery, MyDell UCA Manager, Dell Update, CoreServices.Client
  DISABLES (services): DellConnectedServiceDelivery, DellClientManagementService (Dell Update)

  Everything is backed up to .\DellTrimBackup first. Undo with Restore-DellBloat.ps1.
  Pass -RemoveLighting to also drop AlienFXSubAgent (RGB effects stop working).
#>
param([switch]$RemoveLighting)

$ErrorActionPreference = 'Stop'
$backup = Join-Path $PSScriptRoot 'DellTrimBackup'
New-Item -ItemType Directory -Force $backup | Out-Null

$regRoot = 'HKLM:\SOFTWARE\Dell\Dell TechHub\AgentRegistration'
$kill = @(
  'Dell.TechHub.Analytics.SubAgent.exe',
  'Dell.TechHub.Instrumentation.SubAgent.exe',
  'Dell.TechHub.DataManager.SubAgent.exe',
  'Dell.Connected.Service.Delivery.Subagent.exe',
  'Dell.UCA.Manager.exe',
  'Dell.Update.SubAgent.exe',
  'Dell.CoreServices.Client.exe'
)
if ($RemoveLighting) { $kill += 'AlienFXSubAgent.exe' }

# 1. Full backup of the registration list (one file, restores everything)
reg export 'HKLM\SOFTWARE\Dell\Dell TechHub\AgentRegistration' "$backup\AgentRegistration.reg" /y | Out-Null
Write-Host "Backed up TechHub registrations -> $backup\AgentRegistration.reg"

# 2. Remove the unwanted subagent registrations
Get-ChildItem $regRoot | ForEach-Object {
  $exe = (Get-ItemProperty $_.PSPath -Name ExecutablePath -ErrorAction SilentlyContinue).ExecutablePath
  if ($exe -and ($kill -contains (Split-Path $exe -Leaf))) {
    Write-Host "Removing subagent: $(Split-Path $exe -Leaf)"
    Remove-Item $_.PSPath -Recurse -Force
  }
}

# 3. Disable the standalone Dell services we don't need (record original start modes)
$svcs = 'DellConnectedServiceDelivery', 'DellClientManagementService'
$state = foreach ($s in $svcs) {
  $svc = Get-CimInstance Win32_Service -Filter "Name='$s'" -ErrorAction SilentlyContinue
  if ($svc) {
    [pscustomobject]@{ Name = $s; StartMode = $svc.StartMode }
    Stop-Service $s -Force -ErrorAction SilentlyContinue
    Set-Service $s -StartupType Disabled
    Write-Host "Disabled service: $s (was $($svc.StartMode))"
  }
}
$state | Export-Csv "$backup\services.csv" -NoTypeInformation

# 4. Restart TechHub so it only launches what's left, and kill any leftovers
Stop-Service DellTechHub -Force
foreach ($k in $kill) { Get-Process ($k -replace '\.exe$','') -ErrorAction SilentlyContinue | Stop-Process -Force }
Get-Process 'Dell.TechHub.Instrumentation.UserProcess' -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Service DellTechHub
Write-Host "`nDone. Open AWCC and check G-mode / fans / power modes work. Undo: .\Restore-DellBloat.ps1"
