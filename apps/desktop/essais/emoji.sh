#!/usr/bin/env bash
# Avec la police d'emojis de Fedora installée (deploy/linux/emoji.sh ~/.fonts) : la page doit survivre avec les réglages de l'AppImage.
# À lancer depuis la racine du dépôt, dans une session graphique.
set -euo pipefail
fc-cache -f
before=$(/usr/bin/python3 apps/desktop/essais/emoji.py 2> /dev/null || true)
apps/desktop/src-tauri/target/release/bundle/appimage/*.AppImage > /dev/null 2>&1 &
sleep 12
conf="$HOME/.cache/riftcom/fonts/fonts.conf"
web=$(pgrep -f WebKitWebProcess | head -n 1)
tr '\0' '\n' < "/proc/$web/environ" | grep -qx "FONTCONFIG_FILE=$conf" || { echo "::error::L'AppImage n'utilise pas ses réglages de police."; exit 1; }
pkill -x riftcom-desktop || true
fonts=$(FONTCONFIG_FILE="$conf" fc-list -f '%{file}\n' ':color=true' | sort -u)
[ "$fonts" = "$HOME/.cache/riftcom/fonts/NotoColorEmoji.ttf" ] || { echo "::error::Polices en couleur visibles : $fonts"; exit 1; }
after=$(FONTCONFIG_FILE="$conf" /usr/bin/python3 apps/desktop/essais/emoji.py 2> /dev/null || true)
[ "$after" = OK ] && level=notice || level=error
echo "::$level::Emojis de Fedora : sans la correction, $before ; avec, $after."
[ "$after" = OK ]
