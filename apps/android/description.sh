#!/usr/bin/env bash
# Décrit une version pour les téléphones (latest-android.json) : description.sh 0.1.0 riftcom-android.apk
set -euo pipefail
IFS=. read -r a b c <<< "$1"
printf '{"version":"%s","code":%d,"sha256":"%s"}\n' "$1" "$((a * 10000 + b * 100 + c))" "$(sha256sum "$2" | cut -d' ' -f1)"
