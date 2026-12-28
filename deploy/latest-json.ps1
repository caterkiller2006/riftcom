# Écrit le fichier que l'application consulte pour se mettre à jour (version, adresse de téléchargement, signature), à côté
# de l'installeur : latest.json pour le client, latest-server.json pour l'application serveur (-App server-desktop).
# Utilisé par .github/workflows/release.yml, après « cargo tauri build --config src-tauri/tauri.release.conf.json ».
param(
  [Parameter(Mandatory)][string]$Tag,
  [Parameter(Mandatory)][string]$Repo,
  [ValidateSet('desktop', 'server-desktop')][string]$App = 'desktop',
  [string]$Dir = "$PSScriptRoot/../apps/$App/src-tauri/target/release/bundle/nsis",
  [string]$Conf = "$PSScriptRoot/../apps/$App/src-tauri/tauri.conf.json"
)
$ErrorActionPreference = 'Stop'
$version = (Get-Content $Conf -Raw | ConvertFrom-Json).version
if ($Tag -ne "v$version") { throw "Tag $Tag different de la version $version de tauri.conf.json." }
$sig = @(Get-ChildItem $Dir -Filter "*_${version}_x64-setup.exe.sig")
if ($sig.Count -ne 1) { throw "Une seule signature attendue pour la version $version, $($sig.Count) trouvee(s)." }
$name = $sig[0].BaseName.Replace(' ', '.') # le nom de l'installeur, sans « .sig » ; GitHub remplace les espaces par des points
$out = if ($App -eq 'desktop') { 'latest.json' } else { 'latest-server.json' }
$json = [ordered]@{
  version   = $version
  notes     = "https://github.com/$Repo/releases/tag/$Tag"
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = @{ 'windows-x86_64' = [ordered]@{
    signature = [IO.File]::ReadAllText($sig[0].FullName).Trim()
    url       = "https://github.com/$Repo/releases/download/$Tag/$name"
  } }
} | ConvertTo-Json -Depth 4
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Dir) $out), $json) # UTF-8 sans BOM
Write-Host "${out} : $name"
