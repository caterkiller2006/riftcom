#!/usr/bin/env bash
# Fabrique l'application Android, sous Windows (Git Bash) ou Linux.
#   construire.sh          version d'essai, installable à côté de la vraie
#   construire.sh release  vraie version ; signée si RIFTCOM_KEYSTORE et RIFTCOM_KEYSTORE_PASSWORD sont fournis
# Prérequis : JDK 21, Gradle, Rust avec la cible aarch64-linux-android, et le SDK Android (ANDROID_HOME) avec le NDK ci-dessous.
set -euo pipefail
cd "$(dirname "$0")/../.."
TYPE="${1:-debug}"
NDK=28.2.13676358
if [ -f /c/android-outils/env.sh ]; then
  source /c/android-outils/env.sh
  PATH="$PATH:/c/android-outils/gradle/bin"
fi
case "$(uname -s)" in
  Linux) HOTE=linux-x86_64; FIN= ;;
  *) HOTE=windows-x86_64; FIN=.cmd ;;
esac
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_HOME/ndk/$NDK/toolchains/llvm/prebuilt/$HOTE/bin/aarch64-linux-android26-clang$FIN"
cargo build --locked -p riftcom-mobile --release --target aarch64-linux-android
mkdir -p apps/android/app/src/main/jniLibs/arm64-v8a
cp target/aarch64-linux-android/release/libriftcom_mobile.so apps/android/app/src/main/jniLibs/arm64-v8a/
# Traductions et cadrage communs avec l'application PC : une seule source, copiés ici à chaque construction.
UI=apps/android/app/src/main/assets/ui
cp apps/desktop/ui/i18n.js apps/desktop/ui/crop.js "$UI/"
for l in en es it de; do cp "apps/desktop/ui/lang/$l.js" "$UI/pc-$l.js"; done
cd apps/android
gradle --console=plain -q --parallel ":app:lint${TYPE^}" ":app:assemble${TYPE^}"
ls -la app/build/outputs/apk/"$TYPE"/*.apk
