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

step "Script Docker : question au clavier quand Compose manque"
# Compose est déjà sur cette machine : de faux programmes font croire qu'il manque, puis qu'apt l'installe.
mkdir "$work/faux"
printf '#!/bin/bash\n[ "$1 $2" = "compose version" ] && [ ! -e %s/apt ] && exit 1\nexec %s "$@"\n' "$work" "$(command -v docker)" >"$work/faux/docker"
printf '#!/bin/bash\necho "$@" >>%s/apt\n' "$work" >"$work/faux/apt-get"
printf '#!/bin/bash\nexit 0\n' >"$work/faux/apt-cache"
chmod +x "$work/faux/"*
keys() { printf "$1" | sudo script -qec "env PATH='$work/faux:$PATH' bash $here/../docker/install-docker.sh list" /dev/null; }
keys 'n\n' || true
[ ! -e "$work/apt" ] || fail "Compose installé malgré le refus"
keys 'o\n' || true
grep -q '^install .*docker-compose' "$work/apt" || fail "réponse au clavier perdue"

step "Script Docker : installation"
# Un registre local tient lieu de ghcr.io : les mises à jour sont de vrais téléchargements.
registry=localhost:5000/riftcom-server:latest
docker run -d --name registre -p 5000:5000 registry:2 >/dev/null
for _ in $(seq 20); do curl -fs localhost:5000/v2/ >/dev/null && break; sleep 0.5; done
publish() { docker build -q -t "$registry" - >/dev/null && docker push -q "$registry"; } # publish < Dockerfile
image_of() { docker inspect -f '{{.Image}}' "$1"; }
echo "FROM $image" | publish
sudo env RIFTCOM_IMAGE="$registry" RIFTCOM_NAME=un RIFTCOM_PORT=9991 RIFTCOM_PASSWORD='mot de passe "#1" $x' bash "$here/../docker/install-docker.sh" | tee "$work/s1"
s1="$(print_of "$work/s1")"
is_admin 9991 'mot de passe "#1" $x' "$s1" ids1 "$(key_of "$work/s1")"
if docker inspect riftcom-un | grep -q '#1'; then fail "mot de passe visible dans le conteneur"; fi
[ "$(sudo stat -c '%a' /opt/riftcom/un)" = 700 ] || fail "droits du dossier"

step "Script Docker : reprise d'un conteneur lancé à la main"
docker run -d --name riftcom -p 9992:9987/udp -e RIFTCOM_PASSWORD='a$b "c"' "$image" >/dev/null
sleep 2
docker logs riftcom >"$work/s2" 2>&1
s2="$(print_of "$work/s2")"
is_admin 9992 'a$b "c"' "$s2" ids2 "$(key_of "$work/s2")"
adopt() { { sleep 10; printf "$1"; } | sudo script -qec "env RIFTCOM_IMAGE=$registry riftcom-docker adopt riftcom deux" /dev/null; }
adopt 'n\n' # tout ne marche pas : l'ancien revient
[ "$(docker inspect -f '{{.State.Running}}' riftcom)" = true ] && ! docker inspect riftcom-deux >/dev/null 2>&1 || fail "ancien conteneur non remis"
sleep 2
is_admin 9992 'a$b "c"' "$s2" ids2
adopt 'o\n' # tout marche : l'ancien disparaît, ses données restent
! docker inspect riftcom-ancien >/dev/null 2>&1 || fail "ancien conteneur encore là"
is_admin 9992 'a$b "c"' "$s2" ids2

step "Script Docker : mise à jour"
before="$(image_of riftcom-un)"
sudo riftcom-docker update | tee "$work/maj1"
grep -q "already up to date" "$work/maj1" || fail "mise à jour inutile"
printf 'FROM %s\nLABEL essai=2\n' "$image" | publish
sudo riftcom-docker update
good="$(image_of riftcom-un)"
[ "$good" != "$before" ] && [ "$(image_of riftcom-deux)" = "$good" ] || fail "ancienne image encore utilisée"
is_admin 9991 'mot de passe "#1" $x' "$s1" ids1
is_admin 9992 'a$b "c"' "$s2" ids2

step "Script Docker : version qui ne démarre pas"
printf 'FROM %s\nENTRYPOINT ["/absent"]\n' "$image" | publish
if sudo riftcom-docker update; then fail "version cassée acceptée"; fi
[ "$(image_of riftcom-un)" = "$good" ] && [ "$(image_of riftcom-deux)" = "$good" ] || fail "ancienne version non remise"
sudo riftcom-docker restart all # l'ancienne version doit resservir, pas celle qui est cassée
is_admin 9991 'mot de passe "#1" $x' "$s1" ids1
is_admin 9992 'a$b "c"' "$s2" ids2
printf 'FROM %s\nLABEL essai=2\n' "$image" | publish

step "Script Docker : réglages et retrait"
sudo env RIFTCOM_PASSWORD=nouveau riftcom-docker password un
sudo riftcom-docker port un 9993
is_admin 9993 nouveau "$s1" ids1
sudo riftcom-docker stop un
if "$ctl" 127.0.0.1:9993 --password nouveau --fingerprint "$s1" --identity "$work/ids1" whoami; then fail "serveur encore en marche"; fi
sudo riftcom-docker start all
is_admin 9993 nouveau "$s1" ids1
sudo riftcom-docker key un | grep -q RFC- || fail "clé de privilège"
sudo riftcom-docker uninstall
docker volume inspect riftcom-un >/dev/null || fail "les données ont été effacées"
[ ! -e /usr/local/sbin/riftcom-docker ] || fail "script encore là"
docker rm -f registre >/dev/null
step "Tout est bon"
