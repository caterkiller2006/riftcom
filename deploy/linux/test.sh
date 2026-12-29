#!/usr/bin/env bash
# Essai complet, pour GitHub Actions : installe vraiment le serveur (systemd puis Docker) et s'y connecte.
# À ne lancer que sur une machine jetable : il installe et désinstalle Riftcom.
# Usage : deploy/linux/test.sh <archive.tar.gz> <image> <riftcom-ctl>
set -euo pipefail
[ "${CI:-}" = true ] || { echo "Réservé à une machine d'essai (CI=true)." >&2; exit 1; }
archive="$(realpath "$1")" image="$2" ctl="$(realpath "$3")"
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
export LC_ALL=C.UTF-8
step() { echo; echo "=== $*"; }
fail() { echo "ÉCHEC : $*" >&2; exit 1; }
print_of() { grep -oE '([0-9A-F]{4}-){7}[0-9A-F]{4}' "$1" | head -n 1; }
key_of() { grep -oE 'RFC-[A-Z0-9-]+' "$1" | head -n 1; }
is_admin() { # is_admin <port> <mot de passe> <empreinte> <identité> [clé]
  "$ctl" "127.0.0.1:$1" --password "$2" --fingerprint "$3" --identity "$work/$4" ${5:+--token "$5"} whoami | tee "$work/who"
  grep -q '^rôles : .*admin' "$work/who" || fail "pas administrateur sur le port $1"
}

step "Installation native"
sudo env RIFTCOM_NAME=un RIFTCOM_PORT=9987 RIFTCOM_PASSWORD='mot de passe "#1" $x' bash "$here/install.sh" --file "$archive" | tee "$work/un"
p1="$(print_of "$work/un")"
is_admin 9987 'mot de passe "#1" $x' "$p1" id1 "$(key_of "$work/un")"
if "$ctl" 127.0.0.1:9987 --password faux --fingerprint "$p1" --identity "$work/id1" whoami; then fail "mauvais mot de passe accepté"; fi
[ "$(sudo stat -c '%a %U' /var/lib/riftcom/un)" = "700 riftcom" ] || fail "droits du dossier des données"
[ "$(sudo stat -c '%a %U:%G' /etc/riftcom/un.password)" = "640 root:riftcom" ] || fail "droits du mot de passe"

step "Deuxième serveur"
if sudo env RIFTCOM_PORT=9987 RIFTCOM_PASSWORD=secret riftcom-admin add deux; then fail "port déjà pris accepté"; fi
sudo env RIFTCOM_PORT=9988 RIFTCOM_PASSWORD=secret riftcom-admin add deux | tee "$work/deux"
p2="$(print_of "$work/deux")"
[ "$p1" != "$p2" ] || fail "les deux serveurs ont la même identité"
sudo riftcom-admin key deux | tee "$work/cle"
is_admin 9988 secret "$p2" id2 "$(key_of "$work/cle")"
sudo riftcom-admin list

step "Mise à jour : identité et rôles gardés"
mkdir "$work/extrait" && tar -xzf "$archive" -C "$work/extrait"
(cd "$work/extrait" && sudo ./install.sh) | tee "$work/maj" # depuis l'archive extraite, sans téléchargement
grep -q "from this folder" "$work/maj" || fail "le programme du dossier n'a pas servi"
is_admin 9987 'mot de passe "#1" $x' "$p1" id1
is_admin 9988 secret "$p2" id2

step "Retrait"
sudo riftcom-admin remove deux
sudo test -f /var/lib/riftcom/deux/riftcom_server.key || fail "les données ont été effacées"
sudo riftcom-admin uninstall
[ ! -e /usr/local/bin/riftcom-server ] || fail "programme encore là"

step "Docker"
docker run -d --name essai --read-only --cap-drop ALL --security-opt no-new-privileges -p 9990:9987/udp -e RIFTCOM_PASSWORD=secret -v essai:/data "$image"
sleep 2
docker logs essai >"$work/d1" 2>&1; cat "$work/d1"
p3="$(print_of "$work/d1")"
is_admin 9990 secret "$p3" id3 "$(key_of "$work/d1")"
docker exec essai riftcom-server token admin | grep -q RFC- || fail "clé de privilège"
SECONDS=0
docker stop essai >/dev/null
[ "$SECONDS" -lt 5 ] || fail "arrêt trop lent"
[ "$(docker inspect -f '{{.State.ExitCode}}' essai)" = 0 ] || fail "arrêt en erreur"
docker rm essai >/dev/null
docker run -d --name essai -p 9990:9987/udp -e RIFTCOM_PASSWORD=secret -v essai:/data "$image" >/dev/null
sleep 2
is_admin 9990 secret "$p3" id3
docker rm -f essai >/dev/null
docker compose --env-file "$here/../docker/.env.example" -f "$here/../docker/compose.yaml" config -q
step "Tout est bon"
