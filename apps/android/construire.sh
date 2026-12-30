#!/usr/bin/env bash
# Fabrique l'APK d'essai. Prérequis : les outils Android dans C:\android-outils (voir env.sh dans ce dossier).
set -euo pipefail
cd "$(dirname "$0")/../.."
source /c/android-outils/env.sh
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_HOME"'\ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64\bin\aarch64-linux-android26-clang.cmd'
cargo build -p riftcom-mobile --release --target aarch64-linux-android
mkdir -p apps/android/app/src/main/jniLibs/arm64-v8a
cp target/aarch64-linux-android/release/libriftcom_mobile.so apps/android/app/src/main/jniLibs/arm64-v8a/
# Traductions communes avec l'application PC : une seule source, copiée ici à chaque construction.
UI=apps/android/app/src/main/assets/ui
cp apps/desktop/ui/i18n.js "$UI/"
for l in en es it de; do cp "apps/desktop/ui/lang/$l.js" "$UI/pc-$l.js"; done
cd apps/android
/c/android-outils/gradle/bin/gradle --console=plain -q --parallel :app:lintDebug :app:assembleDebug
ls -la app/build/outputs/apk/debug/app-debug.apk
