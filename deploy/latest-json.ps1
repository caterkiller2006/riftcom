# Écrit latest.json à côté de l'installeur du client : version, adresse de téléchargement et signature.
# Utilisé par .github/workflows/release.yml, après « cargo tauri build --config src-tauri/tauri.release.conf.json ».
param(
  [Parameter(Mandatory)][string]$Tag,
  [Parameter(Mandatory)][string]$Repo,
  [string]$Dir = "$PSScriptRoot/../apps/desktop/src-tauri/target/release/bundle/nsis",
  [string]$Conf = "$PSScriptRoot/../apps/desktop/src-tauri/tauri.conf.json"
)
$ErrorActionPreference = 'Stop'
$version = (Get-Content $Conf -Raw | ConvertFrom-Json).version
if ($Tag -ne "v$version") { throw "Tag $Tag different de la version $version de tauri.conf.json." }
$sig = @(Get-ChildItem $Dir -Filter "*_${version}_x64-setup.exe.sig")
if ($sig.Count -ne 1) { throw "Une seule signature attendue pour la version $version, $($sig.Count) trouvee(s)." }
$name = $sig[0].BaseName # le nom de l'installeur, sans « .sig »
$json = [ordered]@{
  version   = $version
  notes     = "https://github.com/$Repo/releases/tag/$Tag"
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = @{ 'windows-x86_64' = [ordered]@{
    signature = [IO.File]::ReadAllText($sig[0].FullName).Trim()
    url       = "https://github.com/$Repo/releases/download/$Tag/$name"
  } }
} | ConvertTo-Json -Depth 4
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Dir) 'latest.json'), $json) # UTF-8 sans BOM
Write-Host "latest.json : $name"
