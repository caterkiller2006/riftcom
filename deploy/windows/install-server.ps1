#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Installe le serveur Riftcom sur Windows : dossier dédié, pare-feu, démarrage automatique et relance en cas de plantage.

.DESCRIPTION
  À lancer dans PowerShell « en tant qu'administrateur », depuis le dossier qui contient riftcom-server.exe.
  Peut être relancé sans risque pour mettre à jour l'exécutable (la clé d'identité et les salons sont conservés).

.EXAMPLE
  .\install-server.ps1
  .\install-server.ps1 -Password "MonMotDePasse2026" -Port 9987
#>
param(
    [string]$InstallDir = "C:\Riftcom",
    [int]$Port = 9987,
    [string]$Password = "",
    [string]$ExePath = ""
)
$ErrorActionPreference = "Stop"
$taskName = "Riftcom Server"

function New-RandomPassword {
    $bytes = New-Object byte[] 18
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    $rng.GetBytes($bytes)
    $rng.Dispose()
    return ([Convert]::ToBase64String($bytes) -replace '[+/=]', 'x')
}

# --- 1. Exécutable
if (-not $ExePath) {
    $candidates = @((Join-Path $PSScriptRoot "riftcom-server.exe"), (Join-Path (Get-Location) "riftcom-server.exe"))
    $ExePath = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $ExePath -or -not (Test-Path $ExePath)) {
    throw "riftcom-server.exe est introuvable. Place-le à côté de ce script, ou utilise -ExePath."
}

# --- 2. Mot de passe (fourni, ou généré)
$generated = $false
if (-not $Password) { $Password = New-RandomPassword; $generated = $true }
if ($Password -notmatch '^[A-Za-z0-9._-]{8,64}$') {
    throw "Le mot de passe doit faire 8 à 64 caractères : lettres, chiffres, point, tiret ou souligné."
}

# --- 3. Arrêt d'une installation précédente (mise à jour)
if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
}
Get-Process -Name "riftcom-server" -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1

# --- 3b. Ancienne installation « OpenVox » : arrêtée, retirée du démarrage et du pare-feu (ses données sont reprises plus bas, non supprimées)
$legacyTask = "OpenVox Server"
if (Get-ScheduledTask -TaskName $legacyTask -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $legacyTask -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $legacyTask -Confirm:$false
    Write-Host "Ancienne tâche « OpenVox Server » retirée."
}
Get-Process -Name "openvox-server" -ErrorAction SilentlyContinue | Stop-Process -Force
Get-NetFirewallRule -DisplayName "OpenVox UDP *" -ErrorAction SilentlyContinue | Remove-NetFirewallRule

# --- 4. Fichiers
$dataDir = Join-Path $InstallDir "data"
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
# Reprise des données d'OpenVox (copie sous les nouveaux noms ; jamais d'écrasement, l'ancien dossier reste en place)
$legacyData = "C:\OpenVox\data"
if ((Test-Path $legacyData) -and -not (Test-Path (Join-Path $dataDir "riftcom_server.key"))) {
    foreach ($f in @("server.key", "channels.json", "groups.json", "identities.json", "tokens.json")) {
        $old = Join-Path $legacyData ("openvox_" + $f)
        $new = Join-Path $dataDir ("riftcom_" + $f)
        if ((Test-Path $old) -and -not (Test-Path $new)) { Copy-Item $old $new }
    }
    Write-Host "Données d'OpenVox copiées depuis $legacyData (clé d'identité conservée : mêmes empreintes, mêmes rôles)."
}
$exe = Join-Path $InstallDir "riftcom-server.exe"
Copy-Item -Force $ExePath $exe
$log = Join-Path $dataDir "server.log"
$cmdFile = Join-Path $InstallDir "start-server.cmd"
$cmd = @"
@echo off
cd /d "$dataDir"
rem Journal : au-delà de 5 Mo, l'ancien est mis de côté (server.log.1) à chaque démarrage.
if exist "$log" for %%A in ("$log") do if %%~zA GTR 5242880 move /y "$log" "$log.1" >nul
set RIFTCOM_PASSWORD=$Password
"$exe" 0.0.0.0:$Port --key "$dataDir\riftcom_server.key" --channels "$dataDir\riftcom_channels.json" >> "$log" 2>&1
"@
Set-Content -Path $cmdFile -Value $cmd -Encoding ASCII

# Le dossier contient le mot de passe et la clé d'identité : réservé aux administrateurs et au système.
icacls $InstallDir /inheritance:r /grant:r "*S-1-5-32-544:(OI)(CI)F" "*S-1-5-18:(OI)(CI)F" | Out-Null

# --- 5. Pare-feu Windows : UDP entrant sur le port du serveur
$ruleName = "Riftcom UDP $Port"
Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName $ruleName -Direction Inbound -Protocol UDP -LocalPort $Port -Action Allow -Profile Any | Out-Null

# --- 6. Tâche planifiée : démarre avec Windows, relancée après un plantage
$action    = New-ScheduledTaskAction -Execute "cmd.exe" -Argument "/c `"$cmdFile`""
$trigger   = New-ScheduledTaskTrigger -AtStartup
$principal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
$settings  = New-ScheduledTaskSettingsSet -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) `
             -ExecutionTimeLimit ([TimeSpan]::Zero) -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $taskName

# --- 7. Résumé : on attend que le serveur écrive son empreinte
$fp = $null
for ($i = 0; $i -lt 20 -and -not $fp; $i++) {
    Start-Sleep -Milliseconds 500
    if (Test-Path $log) { $fp = Select-String -Path $log -Pattern "Empreinte du serveur" | Select-Object -Last 1 }
}
$tok = $null
if (Test-Path $log) { $tok = Select-String -Path $log -Pattern "RFC-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}" | Select-Object -First 1 }
Write-Host ""
Write-Host "Riftcom est installé dans $InstallDir et démarre avec Windows." -ForegroundColor Green
Write-Host "  Port UDP : $Port (règle de pare-feu Windows créée)"
if ($generated) { Write-Host "  Mot de passe généré : $Password" -ForegroundColor Yellow; Write-Host "  (note-le maintenant : il n'est plus affiché ensuite, mais reste lisible dans $cmdFile par les administrateurs)" }
else { Write-Host "  Mot de passe : celui que tu as fourni" }
if ($fp) { Write-Host "  $($fp.Line.Trim())" -ForegroundColor Cyan } else { Write-Host "  Empreinte : pas encore visible, regarde $log" }
if ($tok) {
    Write-Host ""
    Write-Host "  CLÉ DE PRIVILÈGE ADMINISTRATEUR (usage unique) : $($tok.Matches[0].Value)" -ForegroundColor Yellow
    Write-Host "  À saisir dans le champ « Clé de privilège » de l'application à ta première connexion."
    Write-Host "  (Elle reste lisible dans $log tant que le journal existe : supprime-le après usage.)"
} else {
    Write-Host "  Aucune nouvelle clé administrateur (un administrateur existe déjà). Pour en créer une : & `"$exe`" token admin"
}
Write-Host "  Journal : Get-Content `"$log`" -Tail 50 -Wait"
Write-Host "  Rappel : si ton hébergeur propose un pare-feu réseau (OVH, par exemple) et qu'il est activé pour ce serveur, il faut aussi y autoriser l'UDP $Port."
