#!/usr/bin/env bash
# Police d'emojis embarquée dans l'AppImage du client (voir own_emoji_font dans apps/desktop/src-tauri/src/linux.rs). Trop lourde pour le dépôt :
# téléchargée avant « cargo tauri build », et vérifiée. Licence : SIL Open Font License, copiée avec elle.
# Usage : emoji.sh [dossier pour les polices de Fedora, en couleur et en noir et blanc, qui servent à l'essai]
set -euo pipefail
from=https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts
get() { curl -fsSL --retry 3 "$from/$1" -o "$2/$1"; echo "$3  $2/$1" | sha256sum -c -; }
to="$(dirname "$0")/../../apps/desktop/src-tauri/target/fonts"
mkdir -p "$to"
get NotoColorEmoji.ttf "$to" 72a635cb3d2f3524c51620cdde406b217204e8a6a06c6a096ff8ed4b5fd6e27b
get LICENSE "$to" 6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2
if [ -n "${1:-}" ]; then
  mkdir -p "$1"
  from=https://raw.githubusercontent.com/google/fonts/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji
  curl -fsSL --retry 3 "$from/NotoEmoji%5Bwght%5D.ttf" -o "$1/NotoEmoji.ttf"
  echo "de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551  $1/NotoEmoji.ttf" | sha256sum -c -
  from=https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts
  get Noto-COLRv1.ttf "$1" 0ae57fe58645638523ba35f388d93739d292539a9acb84df5700c81b1e1a28d2
fi
