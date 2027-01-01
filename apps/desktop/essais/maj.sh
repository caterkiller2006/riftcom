#!/usr/bin/env bash
# Vraie mise à jour sous Linux, sans rien publier : une « ancienne version » 0.0.1 se remplace par celle qui vient d'être fabriquée.
# À lancer depuis la racine du dépôt, dans une session graphique, après « cargo tauri build » signé avec une clé d'essai.
# Usage : maj.sh <clé publique d'essai>
set -euo pipefail
pub=$(cat "$1")
bundle=apps/desktop/src-tauri/target/release/bundle
version=$(jq -r .version apps/desktop/src-tauri/tauri.conf.json)
t=$(mktemp -d)
mkdir "$t/web" "$t/bin"
fail() { echo "::error::$1"; cat "$t"/*.txt; exit 1; }

# La nouvelle version, servie en local avec le même fichier que celui d'une vraie publication.
cp "$bundle"/appimage/*_"$version"_*.AppImage "$bundle"/deb/*_"$version"_*.deb "$t/web/"
jq -n --arg v "$version" '{version: $v, platforms: {}}' > "$t/web/latest.json"
bash deploy/latest-linux.sh "$t/web/latest.json" "$bundle" http://127.0.0.1:8899
python3 -m http.server 8899 --bind 127.0.0.1 --directory "$t/web" > "$t/serveur.txt" 2>&1 &
trap 'kill %1 2> /dev/null || true; pkill -x riftcom-desktop || true' EXIT

# Fabriquer l'ancienne efface l'AppImage de la nouvelle : on met le dossier à l'abri, et on le remet ensuite.
cp -a "$bundle" "$t/bundle"
# L'ancienne : même programme, mais version, clé, adresse et page d'essai.
jq -n --arg k "$pub" '{version: "0.0.1", build: {frontendDist: "../essais/maj"},
  plugins: {updater: {pubkey: $k, endpoints: ["http://127.0.0.1:8899/latest.json"], dangerousInsecureTransportProtocol: true}}}' > "$t/ancienne.json"
(cd apps/desktop && cargo tauri build --config "$t/ancienne.json" -- --locked)
mv "$bundle"/appimage/*_0.0.1_*.AppImage "$t/Riftcom.AppImage"
mv "$bundle"/deb/*_0.0.1_*.deb "$t/ancienne.deb"
rm -rf "${bundle:?}"
mv "$t/bundle" "$bundle"

# Attend que l'application se soit relancée sous un autre numéro de processus, et qu'elle tienne.
relaunched() {
  for _ in $(seq 60); do
    sleep 1
    pid=$(pgrep -x riftcom-desktop | head -n 1 || true)
    if [ -n "$pid" ] && [ "$pid" != "$1" ]; then sleep 8; kill -0 "$pid" && return 0; fi
  done
  return 1
}
first_pid() { for _ in $(seq 100); do pgrep -x riftcom-desktop | head -n 1 | grep . && return; sleep 0.1; done; }

echo "== AppImage"
"$t/Riftcom.AppImage" > "$t/appimage.txt" 2>&1 &
relaunched "$(first_pid)" || fail "AppImage : pas de relance après la mise à jour."
cmp "$t/Riftcom.AppImage" "$t"/web/*.AppImage || fail "AppImage : le fichier n'a pas été remplacé."
[ -x "$t/Riftcom.AppImage" ] || fail "AppImage : plus exécutable."
pkill -x riftcom-desktop; sleep 2

echo "== .deb"
# Pas de fenêtre de mot de passe ici : un faux pkexec refuse une fois, puis accepte.
cat > "$t/bin/pkexec" <<FIN
#!/bin/sh
[ -e "$t/refus" ] || { touch "$t/refus"; exit 126; }
exec sudo "\$@"
FIN
chmod +x "$t/bin/pkexec"
sudo dpkg -i "$t/ancienne.deb"
PATH="$t/bin:$PATH" riftcom-desktop > "$t/deb.txt" 2>&1 &
relaunched "$(first_pid)" || fail ".deb : pas de relance après la mise à jour."
[ -e "$t/refus" ] || fail ".deb : pkexec n'a pas été appelé."
[ "$(dpkg-query -W -f '${Version}' riftcom)" = "$version" ] || fail ".deb : version inchangée."
echo "::notice::Mise à jour en un clic : AppImage et .deb remplacés et relancés."
