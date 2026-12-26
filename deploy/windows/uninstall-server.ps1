#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Retire le démarrage automatique et la règle de pare-feu de Riftcom. Les données (clé, salons) sont gardées,
  sauf avec -RemoveData.
#>
param(
    [string]$InstallDir = "C:\Riftcom",
    [int]$Port = 9987,
    [switch]$RemoveData
)
$ErrorActionPreference = "Stop"
$taskName = "Riftcom Server"
if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
}
Get-Process -Name "riftcom-server" -ErrorAction SilentlyContinue | Stop-Process -Force
Get-NetFirewallRule -DisplayName "Riftcom UDP $Port" -ErrorAction SilentlyContinue | Remove-NetFirewallRule
Start-Sleep -Seconds 1
Remove-Item -Force (Join-Path $InstallDir "riftcom-server.exe"), (Join-Path $InstallDir "start-server.cmd") -ErrorAction SilentlyContinue
if ($RemoveData) {
    Remove-Item -Recurse -Force $InstallDir
    Write-Host "Riftcom et ses données ont été supprimés."
} else {
    Write-Host "Riftcom est désinstallé. Les données (clé d'identité, salons, journal) sont conservées dans $InstallDir\data."
}
