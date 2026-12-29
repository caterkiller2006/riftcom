#!/usr/bin/env bash
# Installe et gère le serveur Riftcom sous Linux (systemd).
# Une fois installé, ce script s'appelle « riftcom-admin ».
set -euo pipefail

REPO="caterkiller2006/riftcom"
BIN=/usr/local/bin/riftcom-server
SELF=/usr/local/sbin/riftcom-admin
UNIT=/etc/systemd/system/riftcom-server@.service
CONF=/etc/riftcom
DATA=/var/lib/riftcom
ACCOUNT=riftcom
HERE="$(cd "$(dirname "$0")" && pwd)"

# t "français" "english"
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in fr*) FR=1 ;; *) FR=0 ;; esac
t() { if [ "$FR" = 1 ]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }
say() { printf '%s\n' "$(t "$1" "$2")"; }
die() { printf '%s\n' "$(t "$1" "$2")" >&2; exit 1; }

usage() {
  say "Serveur Riftcom pour Linux

  install.sh                          installer, ou mettre à jour si c'est déjà fait
  install.sh --file archive.tar.gz    pareil, avec une archive déjà téléchargée
  riftcom-admin update                mettre à jour et redémarrer les serveurs
  riftcom-admin add [nom]             ajouter un serveur (son port, son mot de passe, ses données)
  riftcom-admin list                  liste des serveurs
  riftcom-admin key <nom> [rôle]      créer une clé de privilège (rôle : admin par défaut)
  riftcom-admin log <nom>             suivre le journal
  riftcom-admin remove <nom>          retirer un serveur ; ses données sont gardées
  riftcom-admin uninstall             tout retirer sauf les données

Sans clavier : RIFTCOM_NAME, RIFTCOM_PORT, et RIFTCOM_PASSWORD ou RIFTCOM_NO_PASSWORD=1." \
"Riftcom server for Linux

  install.sh                          install, or update if already installed
  install.sh --file archive.tar.gz    same, with an archive already downloaded
  riftcom-admin update                update and restart the servers
  riftcom-admin add [name]            add a server (its own port, password and data)
  riftcom-admin list                  list the servers
  riftcom-admin key <name> [role]     create a privilege key (role: admin by default)
  riftcom-admin log <name>            follow the log
  riftcom-admin remove <name>         remove a server; its data is kept
  riftcom-admin uninstall             remove everything except the data

Without a keyboard: RIFTCOM_NAME, RIFTCOM_PORT, and RIFTCOM_PASSWORD or RIFTCOM_NO_PASSWORD=1."
}

need_root() { [ "$(id -u)" = 0 ] || die "Lance cette commande avec sudo." "Run this command with sudo."; }
need_tools() {
  local c
  for c in "$@"; do command -v "$c" >/dev/null || die "Il manque la commande « $c »." "The \"$c\" command is missing."; done
  [ -d /run/systemd/system ] || die "Ce script a besoin de systemd. Sinon, utilise la version Docker." "This script needs systemd. Otherwise, use the Docker version."
}

# ask <variable> <question fr> <question en> [secret]
ask() {
  local answer=""
  # Le clavier est lu directement : le script peut lui-même arriver par un tube.
  { : </dev/tty; } 2>/dev/null || die "Aucun clavier : donne RIFTCOM_NAME, RIFTCOM_PORT et RIFTCOM_PASSWORD." "No keyboard: set RIFTCOM_NAME, RIFTCOM_PORT and RIFTCOM_PASSWORD."
  printf '%s ' "$(t "$2" "$3")" >/dev/tty
  if [ "${4:-}" = secret ]; then IFS= read -rs answer </dev/tty; echo >/dev/tty; else IFS= read -r answer </dev/tty; fi
  printf -v "$1" '%s' "$answer"
}

valid_name() { [[ "$1" =~ ^[a-z0-9][a-z0-9-]{0,30}$ ]]; }
valid_port() { [[ "$1" =~ ^[1-9][0-9]{3,4}$ ]] && [ "$1" -ge 1024 ] && [ "$1" -le 65535 ]; }
names() { local f; for f in "$CONF"/*.env; do [ -e "$f" ] && basename "$f" .env; done; return 0; }
port_of() { sed -n 's/^RIFTCOM_PORT=//p' "$CONF/$1.env"; }
known() { valid_name "${1:-}" && [ -f "$CONF/$1.env" ] || die "Serveur inconnu. Voir : riftcom-admin list" "Unknown server. See: riftcom-admin list"; }
forget() { rm -f "${CONF:?}/${1:?}.env" "${CONF:?}/${1:?}.password"; } # les réglages seulement, jamais les données
port_taken() {
  local n
  for n in $(names); do [ "$(port_of "$n")" = "$1" ] && return 0; done
  command -v ss >/dev/null && [ -n "$(ss -Hlun "sport = :$1" 2>/dev/null)" ]
}

fetch() { # fetch <dossier> : télécharge l'archive de cette machine et vérifie son empreinte
  local arch base file
  case "$(uname -m)" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) die "Processeur non pris en charge : $(uname -m)" "Unsupported processor: $(uname -m)" ;;
  esac
  need_tools curl sha256sum
  file="riftcom-server-linux-$arch.tar.gz"
  base="https://github.com/$REPO/releases/latest/download"
  say "Téléchargement de $file…" "Downloading $file…"
  curl -fsSL --proto '=https' "$base/$file" -o "$1/$file" && curl -fsSL --proto '=https' "$base/SHA256SUMS" -o "$1/SHA256SUMS" ||
    die "Téléchargement impossible. Une version vient peut-être de sortir : réessaie dans quelques minutes." "Download failed. A version may have just been released: try again in a few minutes."
  (cd "$1" && grep " $file\$" SHA256SUMS | sha256sum -c --quiet -) ||
    die "Le fichier téléchargé est abîmé : rien n'a été installé." "The downloaded file is damaged: nothing was installed."
  ARCHIVE="$1/$file"
}

write_unit() {
  cat >"$UNIT" <<UNITFILE
# Écrit par riftcom-admin. Un service par serveur : riftcom-server@<nom>
[Unit]
Description=Riftcom server (%i)
Documentation=https://github.com/$REPO
Wants=network-online.target
After=network-online.target

[Service]
User=$ACCOUNT
Group=$ACCOUNT
EnvironmentFile=$CONF/%i.env
Environment=RIFTCOM_DATA=$DATA/%i
ExecStart=$BIN
Restart=on-failure
RestartSec=2
StateDirectory=riftcom/%i
StateDirectoryMode=0700
UMask=0077
NoNewPrivileges=yes
CapabilityBoundingSet=
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
RestrictNamespaces=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes

[Install]
WantedBy=multi-user.target
UNITFILE
  systemctl daemon-reload
}

wait_ready() { # wait_ready <nom> : le serveur tourne-t-il vraiment, une fois lancé ?
  local i
  for i in 1 2 3 4 5 6; do
    sleep 0.5
    systemctl is-active --quiet "riftcom-server@$1" || return 1
  done
}

add() {
  local name="${1:-${RIFTCOM_NAME:-}}" port="${RIFTCOM_PORT:-}" password="${RIFTCOM_PASSWORD:-}" open="${RIFTCOM_NO_PASSWORD:-}" since log key
  [ -x "$BIN" ] || die "Riftcom n'est pas encore installé." "Riftcom is not installed yet."
  [ -n "$name" ] || ask name "Nom du serveur, pour toi (minuscules, chiffres, tirets), par exemple « principal » :" "Server name, for you (lowercase, digits, hyphens), for example \"main\":"
  valid_name "$name" || die "Nom refusé : minuscules, chiffres et tirets seulement." "Name refused: lowercase letters, digits and hyphens only."
  [ ! -e "$CONF/$name.env" ] || die "Le serveur « $name » existe déjà." "The server \"$name\" already exists."
  if [ -z "$port" ]; then ask port "Port UDP [9987] :" "UDP port [9987]:"; port="${port:-9987}"; fi
  valid_port "$port" || die "Port refusé : un nombre de 1024 à 65535." "Port refused: a number from 1024 to 65535."
  ! port_taken "$port" || die "Le port $port est déjà utilisé sur cette machine." "Port $port is already in use on this machine."
  if [ -z "$password" ] && [ "$open" != 1 ]; then
    ask password "Mot de passe du serveur (4 caractères au moins ; vide : serveur ouvert à tous) :" "Server password (at least 4 characters; empty: open to everyone):" secret
    if [ -z "$password" ]; then
      ask open "Serveur sans mot de passe : n'importe qui pourra entrer. Tape OUVERT pour confirmer :" "Server without a password: anyone can enter. Type OPEN to confirm:"
      case "$open" in OUVERT|OPEN) open=1 ;; *) die "Annulé." "Cancelled." ;; esac
    fi
  fi
  [ "$open" = 1 ] || [ "${#password}" -ge 4 ] || die "Mot de passe trop court." "Password too short."

  install -d -m 0750 -o root -g "$ACCOUNT" "$CONF"
  if [ "$open" = 1 ]; then
    printf 'RIFTCOM_PORT=%s\nRIFTCOM_NO_PASSWORD=1\n' "$port" >"$CONF/$name.env"
  else
    # Le mot de passe est dans un fichier à part, lisible seulement par root et par le compte du serveur.
    install -m 0640 -o root -g "$ACCOUNT" /dev/null "$CONF/$name.password"
    printf '%s\n' "$password" >"$CONF/$name.password"
    printf 'RIFTCOM_PORT=%s\nRIFTCOM_PASSWORD_FILE=%s\n' "$port" "$CONF/$name.password" >"$CONF/$name.env"
  fi
  since="$(date '+%Y-%m-%d %H:%M:%S')"
  systemctl enable --quiet --now "riftcom-server@$name" || true
  if ! wait_ready "$name"; then
    journalctl -u "riftcom-server@$name" --since "$since" -n 20 --no-pager -o cat >&2 || true
    systemctl disable --quiet --now "riftcom-server@$name" || true
    forget "$name"
    die "Le serveur n'a pas démarré (raison ci-dessus). Rien n'est gardé, sauf ses données." "The server did not start (reason above). Nothing is kept except its data."
  fi
  log="$(journalctl -u "riftcom-server@$name" --since "$since" --no-pager -o cat || true)"
  key="$(printf '%s\n' "$log" | grep -oE 'RFC-[A-Z0-9-]+' | head -n 1 || true)"
  echo
  say "Le serveur « $name » tourne sur le port UDP $port, et redémarrera avec la machine." "The server \"$name\" is running on UDP port $port, and will restart with the machine."
  say "Empreinte, à donner à tes utilisateurs :" "Fingerprint, to give to your users:"
  printf '    %s\n' "$(printf '%s\n' "$log" | sed -n 's/^Empreinte du serveur : //p' | tail -n 1)"
  if [ -n "$key" ]; then
    say "Clé administrateur, utilisable une seule fois dans l'application :" "Administrator key, usable only once in the application:"
    printf '    %s\n' "$key"
  fi
  firewall_hint "$port"
}

firewall_hint() {
  if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q '^Status: active'; then
    say "Pare-feu ufw actif. Ouvre le port avec : sudo ufw allow $1/udp" "The ufw firewall is active. Open the port with: sudo ufw allow $1/udp"
  elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
    say "Pare-feu firewalld actif. Ouvre le port avec : sudo firewall-cmd --permanent --add-port=$1/udp && sudo firewall-cmd --reload" "The firewalld firewall is active. Open the port with: sudo firewall-cmd --permanent --add-port=$1/udp && sudo firewall-cmd --reload"
  fi
  say "Sur un VPS, ouvre aussi le port UDP $1 dans le pare-feu de l'hébergeur s'il en a un." "On a VPS, also open UDP port $1 in the hosting provider's firewall if it has one."
}

install_or_update() {
  local n old="" bad=""
  need_tools tar useradd journalctl
  ARCHIVE="${1:-}"
  TMP="$(mktemp -d)"
  trap 'rm -rf "${TMP:?}"' EXIT
  mkdir "$TMP/new"
  if [ -z "$ARCHIVE" ] && [ -f "$HERE/riftcom-server" ] && [ -f "$HERE/install.sh" ]; then
    # Lancé depuis l'archive déjà extraite : le programme est juste à côté, rien à télécharger.
    say "Installation du programme de ce dossier : $HERE" "Installing the program from this folder: $HERE"
    cp "$HERE/riftcom-server" "$HERE/install.sh" "$TMP/new/"
  else
    [ -n "$ARCHIVE" ] || fetch "$TMP"
    tar -xzf "$ARCHIVE" -C "$TMP/new" --no-same-owner riftcom-server install.sh LICENSE
  fi
  chmod 0755 "$TMP/new/riftcom-server"
  "$TMP/new/riftcom-server" --version || die "Ce programme ne marche pas sur cette machine : rien n'a été changé." "This program does not work on this machine: nothing was changed."

  getent passwd "$ACCOUNT" >/dev/null || useradd --system --user-group --no-create-home --home-dir "$DATA" --shell /usr/sbin/nologin "$ACCOUNT"
  install -d -m 0755 "$DATA"
  if [ -x "$BIN" ]; then old="$TMP/old"; cp "$BIN" "$old"; fi
  # Copie puis renommage : le programme en marche n'est jamais écrasé à moitié.
  install -m 0755 "$TMP/new/riftcom-server" "$BIN.new" && mv -f "$BIN.new" "$BIN"
  install -m 0755 "$TMP/new/install.sh" "$SELF.new" && mv -f "$SELF.new" "$SELF"
  write_unit

  if [ -z "$(names)" ]; then
    add
    echo
    say "Pour la suite : sudo riftcom-admin help" "From now on: sudo riftcom-admin help"
    return
  fi
  for n in $(names); do
    systemctl is-active --quiet "riftcom-server@$n" || continue # arrêté exprès : on n'y touche pas
    systemctl restart "riftcom-server@$n" && wait_ready "$n" || bad="$bad $n"
  done
  if [ -n "$bad" ] && [ -n "$old" ]; then
    install -m 0755 "$old" "$BIN.new" && mv -f "$BIN.new" "$BIN"
    for n in $(names); do systemctl is-enabled --quiet "riftcom-server@$n" && systemctl restart "riftcom-server@$n" || true; done
    die "Ces serveurs n'ont pas redémarré :$bad. L'ancienne version a été remise." "These servers did not restart:$bad. The previous version was put back."
  fi
  say "Mise à jour terminée." "Update complete."
}

list() {
  local n
  [ -n "$(names)" ] || { say "Aucun serveur." "No server."; return; }
  for n in $(names); do printf '%-20s UDP %-6s %s\n' "$n" "$(port_of "$n")" "$(systemctl is-active "riftcom-server@$n" || true)"; done
}

remove() {
  known "${1:-}"
  systemctl disable --quiet --now "riftcom-server@$1"
  forget "$1"
  say "Serveur « $1 » retiré. Ses données restent dans $DATA/$1" "Server \"$1\" removed. Its data stays in $DATA/$1"
}

main() {
  local cmd="${1:-}" n
  case "$cmd" in
    help|-h|--help) usage ;;
    "") if [ "$(basename "$0")" = riftcom-admin ]; then usage; else need_root; install_or_update; fi ;;
    update) need_root; install_or_update ;;
    --file) need_root; [ -f "${2:-}" ] || die "Archive introuvable." "Archive not found."; install_or_update "$(realpath "$2")" ;;
    add) need_root; add "${2:-}" ;;
    list) need_root; list ;;
    key) need_root; known "${2:-}"; runuser -u "$ACCOUNT" -- env -i RIFTCOM_DATA="$DATA/$2" "$BIN" token "${3:-admin}" ;;
    log) need_root; known "${2:-}"; exec journalctl -u "riftcom-server@$2" -n 100 -f -o cat ;;
    remove) need_root; remove "${2:-}" ;;
    uninstall)
      need_root
      for n in $(names); do remove "$n"; done
      rm -f /usr/local/bin/riftcom-server /usr/local/sbin/riftcom-admin /etc/systemd/system/riftcom-server@.service
      systemctl daemon-reload
      say "Riftcom est retiré. Les données restent dans $DATA" "Riftcom is removed. The data stays in $DATA" ;;
    *) say "Commande inconnue : $cmd" "Unknown command: $cmd" >&2; echo; usage; exit 2 ;;
  esac
}

main "$@"; exit
