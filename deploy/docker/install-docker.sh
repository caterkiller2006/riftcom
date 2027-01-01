#!/usr/bin/env bash
# Installe et gère le serveur Riftcom avec Docker Compose.
# Une fois installé, ce script s'appelle « riftcom-docker ».
set -euo pipefail

SELF=/usr/local/sbin/riftcom-docker
ROOT=/opt/riftcom            # un dossier par serveur : compose.yaml, ses réglages et son mot de passe
IN_IMAGE=/riftcom-docker     # copie de ce script dans l'image : il se met à jour avec elle
ACCOUNT=10001                # compte du serveur dans le conteneur

# Réglages donnés pour une installation sans clavier. Retirés de l'environnement : Compose les préférerait à ceux de chaque serveur.
IMAGE="${RIFTCOM_IMAGE:-ghcr.io/caterkiller2006/riftcom-server:latest}"
NAME="${RIFTCOM_NAME:-}" PORT="${RIFTCOM_PORT:-}" PASSWORD="${RIFTCOM_PASSWORD:-}" OPEN="${RIFTCOM_NO_PASSWORD:-}" YES="${RIFTCOM_YES:-}"
unset RIFTCOM_IMAGE RIFTCOM_NAME RIFTCOM_PORT RIFTCOM_PASSWORD RIFTCOM_NO_PASSWORD COMPOSE_FILE COMPOSE_PROJECT_NAME COMPOSE_PROFILES

# t "français" "english"
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in fr*) FR=1 ;; *) FR=0 ;; esac
t() { if [ "$FR" = 1 ]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }
say() { printf '%s\n' "$(t "$1" "$2")"; }
die() { printf '%s\n' "$(t "$1" "$2")" >&2; exit 1; }

usage() {
  say "Serveur Riftcom avec Docker

  install-docker.sh                     installer, ou mettre à jour si c'est déjà fait
  riftcom-docker update                 mettre à jour tous les serveurs
  riftcom-docker list                   liste des serveurs
  riftcom-docker start   <nom>|all      démarrer
  riftcom-docker stop    <nom>|all      arrêter (il ne redémarrera pas avec la machine)
  riftcom-docker restart <nom>|all      redémarrer
  riftcom-docker log <nom>              suivre le journal
  riftcom-docker key <nom> [rôle]       créer une clé de privilège (rôle : admin par défaut)
  riftcom-docker password <nom>         changer le mot de passe
  riftcom-docker port <nom> <port>      changer le port UDP
  riftcom-docker add [nom]              ajouter un serveur
  riftcom-docker adopt <conteneur> [nom]  reprendre un serveur lancé à la main avec « docker run »
  riftcom-docker remove <nom>           retirer un serveur ; ses données sont gardées
  riftcom-docker uninstall              tout retirer sauf les données

Sans clavier : RIFTCOM_NAME, RIFTCOM_PORT, et RIFTCOM_PASSWORD ou RIFTCOM_NO_PASSWORD=1.
RIFTCOM_YES=1 : installer Docker Compose sans demander, s'il manque." \
"Riftcom server with Docker

  install-docker.sh                     install, or update if already installed
  riftcom-docker update                 update all the servers
  riftcom-docker list                   list the servers
  riftcom-docker start   <name>|all     start
  riftcom-docker stop    <name>|all     stop (it will not start again with the machine)
  riftcom-docker restart <name>|all     restart
  riftcom-docker log <name>             follow the log
  riftcom-docker key <name> [role]      create a privilege key (role: admin by default)
  riftcom-docker password <name>        change the password
  riftcom-docker port <name> <port>     change the UDP port
  riftcom-docker add [name]             add a server
  riftcom-docker adopt <container> [name]  take over a server started by hand with \"docker run\"
  riftcom-docker remove <name>          remove a server; its data is kept
  riftcom-docker uninstall              remove everything except the data

Without a keyboard: RIFTCOM_NAME, RIFTCOM_PORT, and RIFTCOM_PASSWORD or RIFTCOM_NO_PASSWORD=1.
RIFTCOM_YES=1: install Docker Compose without asking, if it is missing."
}

# ask <variable> <question fr> <question en> [secret]
ask() {
  local typed="" # pas le nom d'une variable de l'appelant : elle recevrait la réponse à sa place
  { : </dev/tty; } 2>/dev/null || die "Aucun clavier : donne les réglages par variables (voir : riftcom-docker help)." "No keyboard: give the settings as variables (see: riftcom-docker help)."
  printf '%s ' "$(t "$2" "$3")" >/dev/tty
  if [ "${4:-}" = secret ]; then IFS= read -rs typed </dev/tty; echo >/dev/tty; else IFS= read -r typed </dev/tty; fi
  printf -v "$1" '%s' "$typed"
}

# ---- prérequis

need_root() { [ "$(id -u)" = 0 ] || die "Lance cette commande avec sudo." "Run this command with sudo."; }
has_compose() { docker compose version >/dev/null 2>&1; }

need_docker() {
  local packages="" missing p answer=""
  if ! command -v docker >/dev/null; then missing="Docker"; elif ! has_compose; then missing="Docker Compose"; else
    docker info >/dev/null 2>&1 || die "Docker est installé mais ne répond pas. Démarre-le : systemctl start docker" "Docker is installed but does not answer. Start it: systemctl start docker"
    return 0
  fi
  if command -v apt-get >/dev/null; then
    if [ "$missing" = Docker ]; then packages="docker.io"; fi
    # Le nom du paquet dépend de l'origine de Docker : dépôt de Docker d'abord, puis Ubuntu, Mint et Debian récents.
    for p in docker-compose-plugin docker-compose-v2; do
      if apt-cache show "$p" >/dev/null 2>&1; then packages="${packages:+$packages }$p"; break; fi
      [ "$p" = docker-compose-v2 ] && packages=""
    done
  fi
  say "Il manque $missing, dont Riftcom a besoin." "$missing is missing, and Riftcom needs it."
  if [ -n "$packages" ]; then
    if [ "$YES" != 1 ]; then ask answer "Installer maintenant ($packages) ? [o/N]" "Install it now ($packages)? [y/N]"; fi
    if [ "$YES" = 1 ] || [[ "$answer" =~ ^[oOyY] ]]; then
      # --no-remove : jamais au prix d'un autre paquet déjà installé.
      # shellcheck disable=SC2086
      apt-get install -y --no-remove $packages || die "L'installation a échoué (raison ci-dessus). Essaie « apt-get update », puis recommence." "The installation failed (reason above). Try \"apt-get update\", then start again."
      has_compose && return 0
    fi
  fi
  die "Installe Docker et son module Compose, puis recommence : https://docs.docker.com/compose/install/linux/" "Install Docker and its Compose plugin, then start again: https://docs.docker.com/compose/install/linux/"
}

# ---- serveurs connus

valid_name() { [[ "$1" =~ ^[a-z0-9][a-z0-9-]{0,30}$ ]]; }
valid_port() { [[ "$1" =~ ^[1-9][0-9]{3,4}$ ]] && [ "$1" -ge 1024 ] && [ "$1" -le 65535 ]; }
names() { local f; for f in "$ROOT"/*/compose.yaml; do [ -e "$f" ] && basename "$(dirname "$f")"; done; return 0; }
setting() { sed -n "s/^$2=//p" "$ROOT/$1/.env"; }
known() { valid_name "${1:-}" && [ -f "$ROOT/$1/compose.yaml" ] || die "Serveur inconnu. Voir : riftcom-docker list" "Unknown server. See: riftcom-docker list"; }
box() { echo "riftcom-$1"; }
is_running() { [ "$(docker inspect -f '{{.State.Running}}' "$(box "$1")" 2>/dev/null)" = true ]; }
port_taken() {
  local n
  for n in $(names); do [ "$(setting "$n" RIFTCOM_PORT)" = "$1" ] && return 0; done
  command -v ss >/dev/null && [ -n "$(ss -Hlun "sport = :$1" 2>/dev/null)" ]
}
free_port() {
  valid_port "$1" || die "Port refusé : un nombre de 1024 à 65535." "Port refused: a number from 1024 to 65535."
  ! port_taken "$1" || die "Le port $1 est déjà utilisé sur cette machine." "Port $1 is already in use on this machine."
}

# compose <nom> <arguments…> : discret, sauf en cas d'échec
compose() {
  local dir="$ROOT/$1" out
  shift
  out="$(cd "$dir" && docker compose "$@" 2>&1)" || { printf '%s\n' "$out" >&2; return 1; }
}

# save <nom> <port> <données> <mot de passe, vide : ouvert> [autres réglages] : écrit le dossier d'un serveur
save() {
  local dir="$ROOT/$1" kind=volume mount=""
  case "$3" in /*) kind=bind ;; esac
  install -d -m 0755 "$ROOT"
  install -d -m 0700 "$dir"
  if [ -n "$4" ]; then
    # Dans un fichier à part : tous les caractères sont permis, et « docker inspect » ne le montre pas.
    install -m 0640 -o root -g "$ACCOUNT" /dev/null "$dir/password"
    printf '%s\n' "$4" >"$dir/password"
    printf 'RIFTCOM_PASSWORD_FILE=/run/riftcom-password\n' >"$dir/server.env"
    mount="
      - ./password:/run/riftcom-password:ro,z"
  else
    rm -f "$dir/password"
    printf 'RIFTCOM_NO_PASSWORD=1\n' >"$dir/server.env"
  fi
  [ -z "${5:-}" ] || printf '%s\n' "$5" >>"$dir/server.env"
  printf 'RIFTCOM_IMAGE=%s\nRIFTCOM_PORT=%s\nRIFTCOM_STORE=%s\n' "$IMAGE" "$2" "$3" >"$dir/.env"
  cat >"$dir/compose.yaml" <<COMPOSE
# Écrit par riftcom-docker : utilise ses commandes plutôt que de modifier ce fichier.
# Written by riftcom-docker: use its commands rather than editing this file.
name: riftcom-$1
services:
  server:
    image: \${RIFTCOM_IMAGE}
    container_name: riftcom-$1
    restart: unless-stopped
    read_only: true
    cap_drop: [ALL]
    security_opt: ["no-new-privileges:true"]
    ports: ["\${RIFTCOM_PORT}:9987/udp"]
    env_file: server.env
    volumes:
      - type: $kind
        source: $([ "$kind" = volume ] && echo data || echo "\${RIFTCOM_STORE}")
        target: /data$mount
COMPOSE
  # « external » : même « docker compose down -v » n'efface pas les données.
  [ "$kind" = bind ] || printf 'volumes:\n  data:\n    name: ${RIFTCOM_STORE}\n    external: true\n' >>"$dir/compose.yaml"
}
forget() { rm -rf "${ROOT:?}/${1:?}"; } # les réglages seulement, jamais les données

wait_ready() { # le serveur tourne-t-il vraiment, sans redémarrer en boucle ?
  local i first="" now
  for i in 1 2 3 4 5 6; do
    sleep 0.5
    now="$(docker inspect -f '{{.State.Running}} {{.State.Restarting}} {{.State.StartedAt}}' "$(box "$1")" 2>/dev/null)" || return 1
    case "$now" in "true false "*) ;; *) return 1 ;; esac
    [ "${first:=$now}" = "$now" ] || return 1
  done
}
up() { compose "$1" up -d --no-build && wait_ready "$1"; }
why() { docker logs --tail 20 "$(box "$1")" >&2 2>&1 || true; }

ask_password() { # remplit PASSWORD et OPEN s'ils ne sont pas déjà donnés
  local word=""
  if [ -z "$PASSWORD" ] && [ "$OPEN" != 1 ]; then
    ask PASSWORD "Mot de passe du serveur (4 caractères au moins ; vide : serveur ouvert à tous) :" "Server password (at least 4 characters; empty: open to everyone):" secret
    if [ -z "$PASSWORD" ]; then
      ask word "Serveur sans mot de passe : n'importe qui pourra entrer. Tape OUVERT pour confirmer :" "Server without a password: anyone can enter. Type OPEN to confirm:"
      case "$word" in OUVERT|OPEN) OPEN=1 ;; *) die "Annulé." "Cancelled." ;; esac
    fi
  fi
  if [ "$OPEN" = 1 ]; then PASSWORD=""; elif [ "${#PASSWORD}" -lt 4 ]; then die "Mot de passe trop court." "Password too short."; fi
}

pull() { docker pull -q "$1" >/dev/null || die "Téléchargement impossible : rien n'a été changé." "Download failed: nothing was changed."; }

# ---- commandes

add() {
  local name="${1:-$NAME}" port="$PORT" log key
  [ -n "$name" ] || ask name "Nom du serveur, pour toi (minuscules, chiffres, tirets), par exemple « principal » :" "Server name, for you (lowercase, digits, hyphens), for example \"main\":"
  valid_name "$name" && [ "$name" != all ] || die "Nom refusé : minuscules, chiffres et tirets seulement." "Name refused: lowercase letters, digits and hyphens only."
  [ ! -e "$ROOT/$name" ] || die "Le serveur « $name » existe déjà." "The server \"$name\" already exists."
  ! docker inspect "$(box "$name")" >/dev/null 2>&1 || die "Un conteneur « $(box "$name") » existe déjà. Pour le reprendre : riftcom-docker adopt $(box "$name")" "A container \"$(box "$name")\" already exists. To take it over: riftcom-docker adopt $(box "$name")"
  if [ -z "$port" ]; then ask port "Port UDP [9987] :" "UDP port [9987]:"; port="${port:-9987}"; fi
  free_port "$port"
  ask_password
  say "Téléchargement du serveur…" "Downloading the server…"
  pull "$IMAGE"
  docker volume create "$(box "$name")" >/dev/null # déjà là si ce serveur a été retiré : il retrouve ses données
  save "$name" "$port" "$(box "$name")" "$PASSWORD"
  if ! up "$name"; then
    why "$name"
    compose "$name" down || true
    forget "$name"
    die "Le serveur n'a pas démarré (raison ci-dessus). Rien n'est gardé, sauf ses données." "The server did not start (reason above). Nothing is kept except its data."
  fi
  log="$(docker logs "$(box "$name")" 2>&1 || true)"
  key="$(printf '%s\n' "$log" | grep -oE 'RFC-[A-Z0-9-]+' | head -n 1 || true)"
  echo
  say "Le serveur « $name » tourne sur le port UDP $port, et redémarrera avec la machine." "The server \"$name\" is running on UDP port $port, and will restart with the machine."
  say "Empreinte, à donner à tes utilisateurs :" "Fingerprint, to give to your users:"
  printf '    %s\n' "$(printf '%s\n' "$log" | sed -n 's/^Empreinte du serveur : //p' | tail -n 1)"
  if [ -n "$key" ]; then
    say "Clé administrateur, utilisable une seule fois dans l'application :" "Administrator key, usable only once in the application:"
    printf '    %s\n' "$key"
  fi
  say "Docker ouvre lui-même ce port sur la machine. Sur un VPS, ouvre aussi le port UDP $port chez l'hébergeur ; chez toi, redirige-le dans ta box." "Docker opens this port on the machine itself. On a VPS, also open UDP port $port at the hosting provider; at home, forward it in your router."
}

put_back() { # put_back <nom> <conteneur gardé> <son ancien nom> <son redémarrage> : retire le nouveau, relance l'ancien
  compose "$1" down || true
  forget "$1"
  docker rename "$2" "$3"
  docker update --restart="${4:-no}" "$3" >/dev/null
  docker start "$3" >/dev/null
}

# Reprend un conteneur lancé à la main : mêmes données, même port, même mot de passe.
adopt() {
  local old="${1:-}" name="${2:-}" env port ip store extra kept answer="" i=1
  [ -n "$old" ] && docker inspect "$old" >/dev/null 2>&1 || die "Donne le nom du conteneur à reprendre. Voir : docker ps -a" "Give the name of the container to take over. See: docker ps -a"
  old="$(docker inspect -f '{{.Name}}' "$old")"; old="${old#/}"
  case "$(docker inspect -f '{{.Config.Image}} {{json .Config.Entrypoint}}' "$old")" in *riftcom-server*) ;; *) die "« $old » n'est pas un serveur Riftcom." "\"$old\" is not a Riftcom server." ;; esac
  [ -z "$(docker inspect -f '{{index .Config.Labels "com.docker.compose.project"}}' "$old")" ] || die "« $old » est déjà géré par Docker Compose." "\"$old\" is already managed by Docker Compose."
  if [ -z "$name" ]; then name="${old#riftcom}"; name="${name#-}"; name="${name:-principal}"; fi
  valid_name "$name" && [ "$name" != all ] || die "Donne un nom : riftcom-docker adopt $old <nom> (minuscules, chiffres et tirets)." "Give a name: riftcom-docker adopt $old <name> (lowercase letters, digits and hyphens)."
  [ ! -e "$ROOT/$name" ] || die "Le serveur « $name » existe déjà." "The server \"$name\" already exists."
  kept="$old-ancien"
  while docker inspect "$kept" >/dev/null 2>&1; do i=$((i + 1)); kept="$old-ancien$i"; done

  env="$(docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' "$old")"
  store="$(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/data"}}{{if eq .Type "volume"}}{{.Name}}{{else}}{{.Source}}{{end}}{{end}}{{end}}' "$old")"
  port="$(docker inspect -f '{{range $p, $b := .HostConfig.PortBindings}}{{if eq $p "9987/udp"}}{{(index $b 0).HostPort}}{{end}}{{end}}' "$old")"
  # Limité exprès à une adresse de la machine : le reprendre l'ouvrirait à tout le monde.
  ip="$(docker inspect -f '{{range $p, $b := .HostConfig.PortBindings}}{{if eq $p "9987/udp"}}{{(index $b 0).HostIp}}{{end}}{{end}}' "$old")"
  case "$ip" in ""|0.0.0.0|::) ;; *) die "« $old » n'écoute que sur $ip, ce que ce script ne sait pas garder : rien n'a été changé." "\"$old\" only listens on $ip, which this script cannot keep: nothing was changed." ;; esac
  [[ "$store" =~ ^[A-Za-z0-9/._-]+$ ]] && valid_port "$port" || die "Données ou port introuvables pour « $old » : rien n'a été changé." "Data or port not found for \"$old\": nothing was changed."
  PASSWORD="$(printf '%s\n' "$env" | sed -n 's/^RIFTCOM_PASSWORD=//p')"
  OPEN="$(printf '%s\n' "$env" | sed -n 's/^RIFTCOM_NO_PASSWORD=//p')"
  extra="$(printf '%s\n' "$env" | grep '^RIFTCOM_LOG_CHAT=' || true)"
  ask_password # seulement si l'ancien le lisait dans un fichier
  say "Téléchargement du serveur…" "Downloading the server…"
  pull "$IMAGE"
  save "$name" "$port" "$store" "$PASSWORD" "$extra"
  # L'ancien reste, arrêté, tant que le nouveau n'a pas fait ses preuves : jamais deux serveurs sur les mêmes données.
  local restart; restart="$(docker inspect -f '{{.HostConfig.RestartPolicy.Name}}' "$old")"
  docker stop "$old" >/dev/null
  docker update --restart=no "$old" >/dev/null
  docker rename "$old" "$kept"
  if ! up "$name"; then
    why "$name"
    put_back "$name" "$kept" "$old" "$restart"
    die "Le nouveau conteneur n'a pas démarré (raison ci-dessus). L'ancien a été remis en marche." "The new container did not start (reason above). The old one was started again."
  fi
  say "Repris sous le nom « $name », port UDP $port, avec ses salons, ses rôles et son empreinte." "Taken over as \"$name\", UDP port $port, with its channels, roles and fingerprint."
  # Sans clavier, on ne supprime rien : seule une personne peut dire que tout marche.
  if [ "$YES" != 1 ] && { : </dev/tty; } 2>/dev/null; then
    echo
    say "Connecte-toi maintenant avec l'application pour vérifier. L'ancien conteneur est arrêté, mais gardé." "Connect now with the application to check. The old container is stopped, but kept."
    while true; do
      ask answer "Tout marche ? o : supprimer l'ancien conteneur (les données restent) ; n : remettre l'ancien ; Entrée : décider plus tard" "Does everything work? y: delete the old container (the data stays); n: put the old one back; Enter: decide later"
      case "$answer" in
        [oOyY]*) docker rm "$kept" >/dev/null; say "Ancien conteneur supprimé." "Old container deleted."; return ;;
        [nN]*) put_back "$name" "$kept" "$old" "$restart"; say "L'ancien conteneur « $old » a été remis en marche." "The old container \"$old\" was started again."; return ;;
        "") break ;;
      esac
    done
  fi
  say "Quand tu auras vérifié, retire l'ancien conteneur (les données restent) : docker rm $kept" "Once you have checked, remove the old container (the data stays): docker rm $kept"
}

# L'image contient la version de ce script qui va avec elle.
update_self() { # update_self <image>
  local tmp made
  tmp="$(mktemp)"
  made="$(docker create "$1")"
  if docker cp "$made:$IN_IMAGE" "$tmp" >/dev/null 2>&1 && [ -s "$tmp" ] && bash -n "$tmp" && ! cmp -s "$tmp" "$SELF"; then
    install -m 0755 "$tmp" "$SELF.new" && mv -f "$SELF.new" "$SELF"
  fi
  docker rm "$made" >/dev/null
  rm -f "$tmp"
}

update() {
  local n m image old new olds="" same=1
  [ -n "$(names)" ] || die "Aucun serveur. Pour en créer un : riftcom-docker add" "No server. To create one: riftcom-docker add"
  say "Téléchargement de la dernière version…" "Downloading the latest version…"
  for image in $(for n in $(names); do setting "$n" RIFTCOM_IMAGE; done | sort -u); do pull "$image"; done
  for n in $(names); do
    is_running "$n" || continue # arrêté exprès : il prendra la nouvelle version à son prochain démarrage
    image="$(setting "$n" RIFTCOM_IMAGE)"
    old="$(docker inspect -f '{{.Image}}' "$(box "$n")")"
    new="$(docker image inspect -f '{{.Id}}' "$image")"
    [ "$old" != "$new" ] || continue
    same=0
    if up "$n"; then olds="$olds $old"; continue; fi
    why "$n"
    # Le nom de l'image désigne de nouveau l'ancienne version : elle servira aussi aux prochains démarrages.
    docker tag "$old" "$image"
    for m in $(names); do
      if [ "$m" = "$n" ] || is_running "$m"; then up "$m" || true; fi
    done
    die "Le serveur « $n » n'a pas démarré avec la nouvelle version (raison ci-dessus). L'ancienne a été remise." "The server \"$n\" did not start with the new version (reason above). The previous one was put back."
  done
  for old in $(printf '%s\n' $olds | sort -u); do docker image rm "$old" >/dev/null 2>&1 || true; done # refusé par Docker si elle sert encore
  update_self "$image"
  if [ "$same" = 1 ]; then say "Tout est déjà à jour." "Everything is already up to date."; else say "Mise à jour terminée." "Update complete."; fi
  docker run --rm "$image" --version
}

list() {
  local n state
  [ -n "$(names)" ] || { say "Aucun serveur." "No server."; return; }
  for n in $(names); do
    if is_running "$n"; then state="$(t "en marche" "running")"; else state="$(t "arrêté" "stopped")"; fi
    printf '%-20s UDP %-6s %s\n' "$n" "$(setting "$n" RIFTCOM_PORT)" "$state"
  done
}

each() { # each <action> <nom>|all
  local n which="${2:-}"
  if [ "$which" = all ]; then which="$(names)"; else known "$which"; fi
  for n in $which; do
    case "$1" in
      stop) compose "$n" stop ;;
      start|restart)
        if [ "$1" = restart ]; then compose "$n" stop; fi
        up "$n" || { why "$n"; die "Le serveur « $n » n'a pas démarré (raison ci-dessus)." "The server \"$n\" did not start (reason above)."; } ;;
    esac
  done
  list
}

change() { # change <nom> <port> <mot de passe> : garde le reste, et revient en arrière en cas d'échec
  local dir="$ROOT/$1" keep="$ROOT/.$1" extra was=0
  IMAGE="$(setting "$1" RIFTCOM_IMAGE)"
  extra="$(grep '^RIFTCOM_LOG_CHAT=' "$dir/server.env" || true)"
  if is_running "$1"; then was=1; fi
  rm -rf "$keep"; cp -a "$dir" "$keep"
  save "$1" "$2" "$(setting "$1" RIFTCOM_STORE)" "$3" "$extra"
  # --force-recreate : Compose ne voit pas un changement dans le fichier du mot de passe.
  if [ "$was" = 1 ] && ! { compose "$1" up -d --force-recreate && wait_ready "$1"; }; then
    why "$1"
    rm -rf "$dir"; mv "$keep" "$dir"
    compose "$1" up -d --force-recreate || true
    die "Le changement n'a pas marché (raison ci-dessus). L'ancien réglage a été remis." "The change did not work (reason above). The previous setting was put back."
  fi
  rm -rf "$keep"
}

remove() {
  local store
  known "${1:-}"
  store="$(setting "$1" RIFTCOM_STORE)"
  compose "$1" down
  forget "$1"
  say "Serveur « $1 » retiré. Ses données restent dans : $store" "Server \"$1\" removed. Its data stays in: $store"
}

install_self() {
  grep -q '^SELF=/usr/local/sbin/riftcom-docker' "$0" 2>/dev/null || return 0 # lancé par un tube : rien à copier
  [ "$(realpath "$0")" = "$SELF" ] || { install -m 0755 "$0" "$SELF.new" && mv -f "$SELF.new" "$SELF"; }
}

main() {
  local cmd="${1:-}" n
  case "$cmd" in
    help|-h|--help) usage; return ;;
    "") if [ "$(basename "$0")" = riftcom-docker ]; then usage; return; fi ;;
    update|list|start|stop|restart|log|key|password|port|add|adopt|remove|uninstall) ;;
    *) say "Commande inconnue : $cmd" "Unknown command: $cmd" >&2; echo; usage; exit 2 ;;
  esac
  need_root
  need_docker
  case "$cmd" in
    "")
      install_self
      if [ -n "$(names)" ]; then update; else add; fi
      echo
      say "Pour la suite : sudo riftcom-docker help" "From now on: sudo riftcom-docker help" ;;
    update) update ;;
    list) list ;;
    start|stop|restart) each "$cmd" "${2:-}" ;;
    log) known "${2:-}"; exec docker logs -n 100 -f "$(box "$2")" ;;
    key) known "${2:-}"; docker exec "$(box "$2")" riftcom-server token "${3:-admin}" ;;
    password)
      known "${2:-}"; ask_password
      change "$2" "$(setting "$2" RIFTCOM_PORT)" "$PASSWORD"
      say "Mot de passe changé." "Password changed." ;;
    port)
      known "${2:-}"; free_port "${3:-}"
      change "$2" "$3" "$(cat "$ROOT/$2/password" 2>/dev/null || true)"
      say "Le serveur « $2 » utilise maintenant le port UDP $3." "The server \"$2\" now uses UDP port $3." ;;
    add) install_self; add "${2:-}" ;;
    adopt) install_self; adopt "${2:-}" "${3:-}" ;;
    remove) remove "${2:-}" ;;
    uninstall)
      for n in $(names); do remove "$n"; done
      rmdir "$ROOT" 2>/dev/null || true
      rm -f "$SELF"
      say "Riftcom est retiré. Docker, l'image et les données restent." "Riftcom is removed. Docker, the image and the data stay." ;;
  esac
}

# Tout le script est lu avant de commencer : une mise à jour peut le remplacer pendant qu'il tourne.
main "$@"; exit
