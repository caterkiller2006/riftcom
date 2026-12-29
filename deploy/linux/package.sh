#!/usr/bin/env bash
# Construit l'image Docker, puis l'archive native à partir du même programme.
# Usage : deploy/linux/package.sh <image> <dossier de sortie>
set -euo pipefail
image="$1" out="$2"
cd "$(dirname "$0")/../.."
docker build -t "$image" .
mkdir -p "$out/files"
box="$(docker create "$image")"
docker cp "$box:/usr/local/bin/riftcom-server" "$out/files/riftcom-server"
docker rm "$box" >/dev/null
cp deploy/linux/install.sh LICENSE "$out/files/"
chmod 0755 "$out/files/riftcom-server" "$out/files/install.sh"
tar -czf "$out/riftcom-server-linux-$(uname -m).tar.gz" --owner=0 --group=0 -C "$out/files" riftcom-server install.sh LICENSE
ls -l "$out"
