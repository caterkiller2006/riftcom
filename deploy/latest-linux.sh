#!/usr/bin/env bash
# Ajoute l'AppImage et le .deb au fichier latest.json que le client consulte pour se mettre à jour (écrit par latest-json.ps1).
# Usage : latest-linux.sh <latest.json> <dossier bundle> <adresse où seront téléchargés les fichiers>
set -euo pipefail
json=$1 bundle=$2 url=$3
version=$(jq -er .version "$json")
for kind in appimage deb; do
  sigs=("$bundle/$kind"/*_"$version"_*.sig)
  [ "${#sigs[@]}" -eq 1 ] && [ -f "${sigs[0]}" ] || { echo "Une seule signature $kind attendue pour la version $version." >&2; exit 1; }
  name=$(basename "${sigs[0]}" .sig)
  [ -f "$bundle/$kind/$name" ] || { echo "$name absent." >&2; exit 1; }
  jq --arg p "linux-x86_64-$kind" --rawfile s "${sigs[0]}" --arg u "$url/$name" \
    '.platforms[$p] = {signature: ($s | rtrimstr("\n")), url: $u}' "$json" > "$json.tmp"
  mv "$json.tmp" "$json"
  echo "latest.json : $name"
done
