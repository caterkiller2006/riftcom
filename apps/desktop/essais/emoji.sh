#!/usr/bin/env bash
# Avec la police d'emojis de Fedora installée (deploy/linux/emoji.sh ~/.fonts) : la page doit survivre avec les réglages de l'AppImage.
# À lancer depuis la racine du dépôt, dans une session graphique.
set -euo pipefail
fc-cache -f
# L'AppImage prend la bibliothèque FreeType du système : celle de Fedora est plus récente que celle d'Ubuntu 22.04, avec laquelle
# le moteur d'affichage est compilé. Les deux essais se font donc avec une version récente.
t=$(mktemp -d)
curl -fsSL --retry 3 https://github.com/freetype/freetype/archive/refs/tags/VER-2-13-3.tar.gz | tar xz -C "$t"
cmake -S "$t"/freetype-* -B "$t/b" -DBUILD_SHARED_LIBS=ON -DCMAKE_BUILD_TYPE=Release -DFT_REQUIRE_PNG=ON -DFT_DISABLE_HARFBUZZ=ON -DFT_DISABLE_BROTLI=ON > /dev/null
cmake --build "$t/b" -j 4 > /dev/null
ls "$t/b"/libfreetype.so.6
# Seule police en couleur : celle de Fedora, pour être sûr que c'est elle qui est dessinée.
cat > "$HOME/fedora.conf" <<FIN
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include>/etc/fonts/fonts.conf</include><dir>$HOME/.fonts</dir><selectfont>
<rejectfont><pattern><patelt name="color"><bool>true</bool></patelt></pattern></rejectfont>
<acceptfont><pattern><patelt name="file"><string>$HOME/.fonts/Noto-COLRv1.ttf</string></patelt></pattern></acceptfont>
</selectfont></fontconfig>
FIN
FONTCONFIG_FILE="$HOME/fedora.conf" fc-list ':color=true' | grep COLRv1
before=$(LD_LIBRARY_PATH="$t/b" FONTCONFIG_FILE="$HOME/fedora.conf" /usr/bin/python3 apps/desktop/essais/emoji.py 2> /dev/null || true)
apps/desktop/src-tauri/target/release/bundle/appimage/*.AppImage > /dev/null 2>&1 &
sleep 12
conf="$HOME/.cache/riftcom/fonts/fonts.conf"
web=$(pgrep -f WebKitWebProcess | head -n 1)
tr '\0' '\n' < "/proc/$web/environ" | grep -qx "FONTCONFIG_FILE=$conf" || { echo "::error::L'AppImage n'utilise pas ses réglages de police."; exit 1; }
pkill -x riftcom-desktop || true
fonts=$(FONTCONFIG_FILE="$conf" fc-list -f '%{file}\n' ':color=true' | sort -u)
[ "$fonts" = "$HOME/.cache/riftcom/fonts/NotoColorEmoji.ttf" ] || { echo "::error::Polices en couleur visibles : $fonts"; exit 1; }
after=$(LD_LIBRARY_PATH="$t/b" FONTCONFIG_FILE="$conf" /usr/bin/python3 apps/desktop/essais/emoji.py 2> /dev/null || true)
# Emoji récent : en couleur, et non avec la police en noir et blanc (ce qui arrive sans la règle « charset » de linux.rs).
grep -v 0x1FA77 "$conf" > "$HOME/sans-regle.conf"
heart() { LD_LIBRARY_PATH="$t/b" FONTCONFIG_FILE="$1" /usr/bin/python3 apps/desktop/essais/emoji.py 🩷 2> /dev/null || true; }
mono=$(heart "$HOME/sans-regle.conf") colour=$(heart "$conf")
[ "$colour" = OK ] && level=notice || level=error
echo "::$level::Cœur rose : sans la règle, $mono ; avec, $colour."
[ "$colour" = OK ]
[ "$after" = OK ] && level=notice || level=error
echo "::$level::Emojis de Fedora : sans la correction, $before ; avec, $after."
[ "$after" = OK ]
