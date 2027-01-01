<!-- gh:start -->
<p align="center"><img src="docs/images/logo.png" width="112" alt="Logo Riftcom"></p>
<h1 align="center">Riftcom</h1>
<p align="center"><strong>Le vocal libre, léger et auto-hébergé.</strong><br>Une alternative à TeamSpeak 3, écrite en Rust.</p>
<p align="center">
  <a href="https://github.com/caterkiller2006/riftcom/releases/latest"><img src="https://img.shields.io/github/v/release/caterkiller2006/riftcom?label=version&color=2f7fd6" alt="Dernière version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MPL--2.0-2f7fd6" alt="Licence MPL-2.0"></a>
  <a href="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml"><img src="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml/badge.svg" alt="Tests"></a>
  <img src="https://img.shields.io/badge/Windows-client%20%2B%20serveur-2f7fd6" alt="Windows">
  <img src="https://img.shields.io/badge/Linux-serveur-2f7fd6" alt="Linux">
  <img src="https://img.shields.io/badge/Android-client-2f7fd6" alt="Android">
</p>
<p align="center"><a href="README.md">Français</a> · <a href="README.en.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.it.md">Italiano</a> · <a href="README.de.md">Deutsch</a> · <a href="CHANGELOG.md">Journal des changements</a></p>

<p align="center"><img src="docs/images/client.png" alt="Le client vocal : salons, utilisateurs triés par rôle, inspecteur" width="880"></p>

**Pourquoi Riftcom ?** Un serveur à toi, sans abonnement ni compte tiers, qui tient dans un seul exécutable.

- 🔒 **Communications chiffrées** entre chaque client et le serveur (ChaCha20-Poly1305), identité du serveur vérifiée par empreinte.
- 🎙️ **Voix Opus** avec détection de voix ou push-to-talk, réduction de bruit, anti-écho, gain du micro.
- 🗣️ **Chuchotements** par touche (vers des personnes, des salons ou des rôles) et **annonces forcées**.
- 🛡️ **Rôles et permissions** modifiables à chaud, administration depuis le client (*Admin Node*), bannissements, salons protégés.
- 🗂️ **Plusieurs serveurs en même temps**, chacun dans son onglet, et le micro qui suit l'onglet affiché.
- 🎵 **Soundboard** : tes sons au clic ou au clavier, vers ton salon ou un profil de chuchotement.
- 🖼️ **Serveur personnalisable** : nom, icône, bannière et message d'arrivée.
- 🐧 **Serveur Windows ou Linux**, avec un script d'installation ou Docker (PC et ARM 64 bits).
- 📱 **Application Android** : voix écran éteint, chat, messages privés, soundboard et bouton *Maintenir* sur l'écran verrouillé.
- 🔌 **API REST** (HTTPS) et ligne de commande pour automatiser.
- 🎨 **Thèmes** (sombre, Cendre, Indigo, Clair…), interface en **français, anglais, espagnol, italien et allemand**.

| | |
|---|---|
| <img src="docs/images/whisper.png" alt="Profils de chuchotement"><br><sub>Chuchotements par touche</sub> | <img src="docs/images/hub.png" alt="Server Hub"><br><sub>Server Hub : tes serveurs, en un clic</sub> |
| <img src="docs/images/soundboard.png" alt="Soundboard"><br><sub>Soundboard : tes sons, au clic ou au clavier</sub> | <img src="docs/images/server.png" alt="Admin Node"><br><sub>Ton serveur, à ton image : nom, icône, bannière</sub> |
| <img src="docs/images/admin.png" alt="Admin Node"><br><sub>Admin Node : rôles et permissions</sub> | <img src="docs/images/theme-clair.png" alt="Thème clair"><br><sub>Thèmes : ici « Clair »</sub> |

**Télécharger** : les installeurs Windows (client et application serveur) sont sur la page [Releases](https://github.com/caterkiller2006/riftcom/releases/latest).
Windows affichera un avertissement SmartScreen (les installeurs ne sont pas encore signés) : « Informations complémentaires », puis « Exécuter quand même ».

Le serveur Linux s'installe avec un script ou Docker : voir [Installer un serveur sous Linux](#installer-un-serveur-sous-linux).

**Android** : [télécharge l'application](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) (Android 8 ou plus récent), puis suis [ces étapes](#installer-le-client-sur-android).
<!-- gh:end -->

# Riftcom

Riftcom est une alternative **libre, légère et auto-hébergeable** à TeamSpeak 3 : salons vocaux, chat, messages privés, chuchotements, annonces,
rôles et permissions, le tout chiffré. Il est écrit en Rust et distribué sous licence MPL-2.0.

Ce document s'adresse à ceux qui **utilisent** Riftcom et à ceux qui **l'administrent**. Les nouveautés de chaque version sont dans `CHANGELOG`.

*Remarque : l'application est disponible en français, anglais, espagnol, italien et allemand (les traductions espagnole, italienne et allemande sont automatiques : la relecture par des locuteurs natifs est la bienvenue). Les contenus des utilisateurs (pseudos, noms de salons et de rôles, messages) ne sont jamais traduits.*

## Sommaire

1. [Ce qui est fourni](#ce-qui-est-fourni)
2. [Démarrage rapide](#démarrage-rapide)
3. [Utiliser le client](#utiliser-le-client)
4. [Administrer un serveur](#administrer-un-serveur)
5. [Automatiser : `riftcom-ctl` et API REST](#automatiser--riftcom-ctl-et-api-rest)
6. [Personnaliser : thèmes et disposition](#personnaliser--thèmes-et-disposition)
7. [Fichiers à sauvegarder](#fichiers-à-sauvegarder)
8. [Sécurité](#sécurité)
9. [Versions et mises à jour](#versions-et-mises-à-jour)
10. [En cas de problème](#en-cas-de-problème)
11. [Compiler depuis les sources](#compiler-depuis-les-sources)

## Ce qui est fourni

| Programme | Rôle |
|---|---|
| **Riftcom** (client) | L'application de bureau : se connecter, parler, écrire, administrer. |
| **Riftcom pour Android** | Le client sur téléphone : salons, voix, chat et messages privés, même écran éteint. |
| **Riftcom Server** | Le serveur sous Windows, dans une application : icône dans la zone de notifications, assistant au premier lancement, tableau de bord, règle de pare-feu automatique, API REST intégrée. |
| **Serveur Linux** | Le même serveur pour un VPS, un Raspberry Pi ou un PC sous Linux : service systemd ou image Docker (x86_64 et ARM 64 bits). |
| `riftcom-server` | Le même serveur en ligne de commande (Windows, Linux), pour les scripts et les machines sans écran. |
| `riftcom-ctl` | Outil en ligne de commande pour automatiser un serveur (export et import des salons, clés de privilège). |
| `riftcom-api` | Service REST (HTTPS) autonome, pour un serveur sans l'application, ou sur une autre machine. |
| `riftcom-client` | Client en ligne de commande, sans audio avancé : utile pour tester. |

## Démarrage rapide

### Installer et lancer un serveur (Windows)

1. Installe **Riftcom Server** (aucun droit d'administrateur nécessaire) et lance-le.
2. L'**assistant** te demande un mot de passe (ou « serveur ouvert »), le port UDP (9987 par défaut) et si le serveur démarre avec Windows.
3. **Windows demande l'autorisation d'ouvrir le port dans le pare-feu : accepte.** Refusée ? Le serveur tourne, mais personne ne peut s'y connecter de l'extérieur :
   utilise le bouton « Réparer la règle de pare-feu » du tableau de bord.
4. Si le serveur est derrière une box, **redirige le port UDP choisi** vers l'ordinateur du serveur.
5. L'assistant affiche l'**empreinte** du serveur (à communiquer aux utilisateurs) et une **clé de privilège administrateur** à usage unique : note-la, tu la saisiras dans le client.

Au quotidien : icône près de l'horloge, clic gauche = fenêtre, clic droit = Ouvrir / Changer le port… / Quitter. La croix de la fenêtre **ne ferme pas** le serveur
(« Quitter » le fait : les utilisateurs sont alors déconnectés). Changer le port ou le mot de passe se fait dans le tableau de bord (Réglages, Appliquer) : le serveur
redémarre, les clients se reconnectent tout seuls, et si le nouveau port ne peut pas démarrer l'ancien réglage est conservé.

### Installer un serveur sous Linux

Tout se règle ensuite depuis le client (Admin Node), sauf le port et le mot de passe. L'API REST n'est pas encore fournie dans la version Linux.

**Avec systemd** (Debian, Ubuntu, Fedora…) :

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install.sh
    sudo bash install.sh

Le script demande un nom, un port et un mot de passe, puis affiche l'**empreinte** du serveur et la **clé administrateur** à usage unique. Le serveur tourne sous un compte à part, sans droits d'administrateur, et redémarre avec la machine. Ouvre le **port UDP** dans le pare-feu (et chez l'hébergeur s'il en a un).

    sudo riftcom-admin add            (un serveur de plus, avec son port et ses données)
    sudo riftcom-admin list
    sudo riftcom-admin key principal  (nouvelle clé administrateur pour le serveur « principal »)
    sudo riftcom-admin log principal
    sudo riftcom-admin update         (dernière version ; l'ancienne revient si un serveur ne redémarre pas)

Changer le port : `/etc/riftcom/<nom>.env` ; le mot de passe : `/etc/riftcom/<nom>.password` ; puis `sudo systemctl restart riftcom-server@<nom>`.

**Avec Docker** : il faut Docker **et son module Compose** (`docker compose version` doit répondre). S'il manque, le script propose de l'installer sur Debian, Ubuntu et Mint ; ailleurs, voir [la page de Docker](https://docs.docker.com/compose/install/linux/).

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install-docker.sh
    sudo bash install-docker.sh

Le script demande un nom, un port et un mot de passe, puis affiche l'**empreinte** et la **clé administrateur** à usage unique. Ensuite :

    sudo riftcom-docker update               (dernière version ; l'ancienne revient si un serveur ne démarre pas)
    sudo riftcom-docker list                 (liste des serveurs)
    sudo riftcom-docker stop principal       (arrêter)
    sudo riftcom-docker start principal      (démarrer)
    sudo riftcom-docker restart all          (redémarrer tous les serveurs)
    sudo riftcom-docker log principal        (suivre le journal)
    sudo riftcom-docker key principal        (nouvelle clé administrateur)
    sudo riftcom-docker password principal   (changer le mot de passe)
    sudo riftcom-docker port principal 9990  (changer le port UDP)
    sudo riftcom-docker add                  (un serveur de plus)

Les réglages sont dans `/opt/riftcom/<nom>`, et les données dans un volume Docker que ni une mise à jour ni un retrait n'effacent.

**Serveur déjà lancé à la main** avec `docker run` : `sudo riftcom-docker adopt <conteneur>` le reprend avec ses données, son port et son mot de passe. Vérifie ensuite depuis l'application : le script propose de supprimer l'ancien conteneur si tout marche, ou de le remettre.

**Sans le script** : pars de [`compose.yaml`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/compose.yaml) et de son [`.env.example`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/.env.example). La mise à jour se fait alors dans leur dossier :

    docker compose pull
    docker compose up -d

Attention : Docker ouvre lui-même ses ports, sans passer par les règles de `ufw`.

**Réglages** par variables : `RIFTCOM_PORT`, `RIFTCOM_PASSWORD` ou `RIFTCOM_PASSWORD_FILE` (fichier qui contient le mot de passe), `RIFTCOM_NO_PASSWORD=1` (serveur ouvert), `RIFTCOM_LOG_CHAT=1`, `RIFTCOM_DATA` (dossier des données).

**Venir de Windows** : installe le serveur Linux, arrête les deux, puis copie les fichiers `riftcom_*` du dossier de données de Windows dans celui de Linux, en remplaçant les siens. Le serveur garde son empreinte, ses salons, ses rôles et ses bannis. Avec systemd, rends ensuite les fichiers au compte du serveur : `sudo chown -R riftcom:riftcom /var/lib/riftcom/<nom>`. Ne laisse pas tourner les deux avec la même clé.

### Plusieurs serveurs sur le même ordinateur

Dans l'application serveur, *Nouveau serveur* en ajoute un, avec son nom et son port UDP. Chacun a son mot de passe, ses places, ses salons, ses rôles, ses bannis, son journal et sa clé de privilège : être administrateur ou banni sur l'un ne change rien sur l'autre. Tu peux partir des salons et des rôles d'un serveur existant ; les personnes et leurs rôles ne sont pas copiés.

Chaque serveur se règle, s'arrête et démarre séparément. Pense à rediriger **chaque port UDP** sur ta box. *Retirer ce serveur…* le fait disparaître de l'application, mais garde son dossier. La mise à jour concerne tous les serveurs à la fois.

### Se connecter avec le client

1. Installe **Riftcom**, lance-le, et autorise l'accès au micro si Windows le demande (Paramètres > Confidentialité > Microphone > « Autoriser les applications de bureau »).
2. Saisis l'**adresse** du serveur (`mon-serveur.fr` ou `192.168.1.42:9987`), ton **pseudo** et le **mot de passe** du serveur.
3. **Première connexion** : l'application affiche l'**empreinte** du serveur. **Compare-la avec celle que t'a donnée l'administrateur**, puis valide : elle est retenue.
   Si elle change plus tard, Riftcom te prévient et **ne l'accepte jamais automatiquement**.
4. Pour devenir administrateur (ou recevoir un rôle) : saisis la **clé de privilège** dans le champ prévu. Elle ne sert qu'une fois.

### Installer le client sur Android

Il faut Android 8 ou plus récent, avec un processeur 64 bits (presque tous les téléphones depuis 2017).

1. Sur le téléphone, télécharge [`riftcom-android.apk`](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk), puis ouvre le fichier.
2. Android demande d'**autoriser ton navigateur à installer des applications** : accepte, puis reviens en arrière. Play Protect peut aussi prévenir que l'application lui est inconnue : elle ne vient pas du Play Store.
3. Ajoute ton serveur avec son adresse, puis **compare l'empreinte** affichée avec celle que donne l'administrateur. Autorise le micro et les notifications.

La voix continue écran éteint. Avec *Maintenir pour parler*, la notification de Riftcom ouvre un grand bouton, même sur l'écran verrouillé. L'administration du serveur reste sur PC.

**Sons** : si ton rôle a la permission `soundboard`, l'onglet *Sons* lit les fichiers audio de ton téléphone. Touche une case pour l'envoyer, touche-la encore pour l'arrêter ; *Pour moi seul* ne l'envoie à personne. *Modifier* règle le nom, la couleur, le volume et qui l'entend : ton salon, ou un salon, un rôle ou une personne à qui le chuchoter. Ces sons sont indépendants de ceux du PC.

**Chuchoter** : touche une personne ou un salon, puis *Chuchoter*. Une barre violette apparaît au-dessus du micro : maintiens-la pour parler, le **+** ajoute des personnes, des salons ou des rôles. Quand on te chuchote, elle propose de répondre. Ton rôle doit avoir la permission `whisper`.

Le téléphone a sa propre identité : pour le serveur, c'est une personne de plus, à qui donner ses rôles.

Un raccourci du téléphone sur les **touches de volume** (lampe torche, appareil photo par double appui) peut ne pas répondre tant que Riftcom est connecté : Honor et Huawei, par exemple, réservent alors ces touches au réglage du son, comme pendant un appel ou de la musique. Il revient dès que tu quittes le serveur.

**Mises à jour** : l'application demande à GitHub, à l'ouverture et une fois par heure au plus, s'il existe une nouvelle version. Elle la signale dans *Mes serveurs* et *Réglages*, et n'installe rien sans ton accord. Sa numérotation est à part : voir son [journal des changements](https://github.com/caterkiller2006/riftcom/blob/main/apps/android/CHANGELOG.md).

### Serveur en ligne de commande

    set RIFTCOM_PASSWORD=monsecret            (PowerShell : $env:RIFTCOM_PASSWORD="monsecret")
    riftcom-server                            (ou --no-password pour un serveur ouvert ; --help pour tout voir)
    riftcom-server token commissaire          (crée une clé de privilège à usage unique pour le rôle « commissaire »)

Le journal montre arrivées, départs, changements de salon, muet/sourd, refus et blocages (heures en UTC). Le contenu du chat n'y figure que si tu lances le serveur
avec `--log-chat`, et jamais celui des messages privés.

## Utiliser le client

### Salons, chat et état

Clic sur un salon pour y entrer ; clic droit pour plus d'actions. Le chat est celui du salon où tu es. Les boutons du bas coupent ton micro et ton casque (le serveur
le voit : une icône s'affiche près de ton nom). Si un salon est protégé par un mot de passe, il est demandé à l'entrée (un cadenas le signale).
Le **volume de chaque personne** (0 à 200 %) se règle dans l'inspecteur, à droite, et reste retenu sur cet ordinateur. À 200 %, on l'entend environ deux fois plus fort.

**Sons d'événements** (Réglages → *Sons*) : arrivée dans un salon, arrivée ou départ de quelqu'un dans ton salon, déconnexion, et message privé (désactivé au départ). Quatre styles au choix, un volume à part, et ton propre fichier à la place de n'importe quel son (5 secondes au plus). Un groupe déplacé d'un coup ne donne qu'un seul son, et rien ne sonne casque coupé.
Si quelqu'un **coupe ton son de son côté**, tu en es averti (icône et message) ; seul toi le sais, le serveur ne retient rien.

**Soundboard** (menu *Soundboard*) : une grille de boutons, de 1 × 1 à 8 × 8. Chaque case a un nom, une couleur, un son (WAV, MP3… 30 secondes au plus, ou 5 minutes avec la permission `long_sounds`), un volume, une touche qui marche aussi en jeu, et sa **destination** : ton salon ou l'un de tes profils Whisper. Le micro est coupé pendant le son, sauf si tu décoches l'option sur la case. Un clic sur une case envoie le son ; la touche est facultative. *Écouter pour moi seul* ne l'envoie à personne ; *Stop* arrête tout. Un seul son à la fois. Avec *Modifier*, tu règles les cases et tu peux exporter ou importer la grille, sons compris mais **sans les touches**. Le menu n'apparaît que si ton rôle a la permission `soundboard`. Micro coupé ou réduit au silence, tu ne peux rien envoyer.

**Plusieurs connexions à la fois** : le bouton **+**, à côté du nom du serveur, ouvre un nouvel onglet, vers un autre serveur ou vers le même. Huit onglets au plus. Chaque onglet a son salon et son chat. **Ton micro ne parle que dans l'onglet actif** (celui qui porte le micro vert) ; tu continues d'entendre les autres, au volume que tu choisis en haut à droite. Les chuchotements et les annonces gardent leur volume normal. Glisse un onglet pour changer l'ordre. Pour changer d'onglet, clique dessus ou choisis une touche (Réglages → *Raccourcis clavier*), qui marche aussi en jeu. Chuchotements et soundboard partent de l'onglet actif ; couper le micro ou le casque ne concerne que lui. Dans les autres onglets, un haut-parleur signale que quelqu'un parle, un point bleu un nouveau message. Micro et casque se coupent onglet par onglet : l'icône barrée se voit sur chaque onglet concerné.

Pour te connecter **deux fois au même serveur**, ton rôle doit avoir la permission `double_connection`. Deux connexions au plus par serveur. Les autres te voient alors deux fois, avec un petit **2** sur la deuxième ligne ; tu ne t'entends pas toi-même. Chaque connexion occupe une place sur le serveur. Un bannissement ou une réduction au silence vaut pour les deux ; une exclusion ou un déplacement, seulement pour la ligne visée. Le serveur ne distingue pas un ordinateur de deux : avec cette permission, la même identité peut aussi servir sur deux ordinateurs.

### Mode d'émission, micro et raccourcis (Réglages)

- **Détection de voix** (seuil réglable, avec barre de niveau) ou **push-to-talk** : une touche, une combinaison de touches (jusqu'à 4) ou un bouton de souris (3 à 5).
  Il fonctionne même quand un jeu est au premier plan. Si le jeu est lancé « en tant qu'administrateur », lance Riftcom en administrateur aussi.
- **Niveau du micro** (0 à 300 %) et **réduction de bruit** (calculée sur ton ordinateur, désactivée par défaut) : essai en direct pendant le réglage, « Annuler » rétablit l'ancien état.
- **Anti-écho** (désactivé par défaut) : si tu écoutes sur haut-parleurs, il retire de ton micro les voix et les sons joués par Riftcom. Il n'agit pas sur le son des jeux ou d'autres logiciels ; avec un casque, laisse-le désactivé.
- **Raccourcis Couper le micro et Sourdine (casque)**, avec une touche ou une combinaison. Une même combinaison ne peut servir qu'à une action ; les noms de touches suivent ton clavier (AZERTY compris).
- **Reconnexion automatique** : si le serveur ne répond plus pendant 8 secondes, Riftcom réessaie seul (de plus en plus espacé), te remet dans ton salon avec ton état muet/sourd, et s'arrête si
  le mot de passe ou l'identité du serveur a changé. Le bouton « Annuler » du bandeau jaune abandonne.

### Pseudo, avatar et identité

Clic sur ton nom (en bas) pour **changer de pseudo**, et sur « Changer l'avatar » dans l'inspecteur pour en choisir un (PNG, JPEG ou WebP) et le cadrer. Il se choisit aussi dans les Réglages, même sans être connecté. L'avatar est conservé **en mémoire sur le serveur seulement**
et disparaît quand tu pars. Le pseudo saisi sur l'écran de connexion est prioritaire à chaque connexion, sauf si un administrateur t'en a imposé un.

Ton **identité** est une clé créée au premier lancement : `identity.key`. Elle porte tes rôles et prouve que tu es toi : **sauvegarde-la, ne la partage jamais**, et copie-la pour changer d'ordinateur.
Les rôles, bans et pseudos imposés lui sont attachés : changer de pseudo, d'adresse ou de PC sans elle ne contourne rien.

### Chuchotements et annonces forcées

Menu **Whisper**. Un **profil** associe une **touche** (au choix) à des **destinataires** : des utilisateurs, des salons ou des rôles. Tant que tu tiens la touche, ta voix part
vers eux **à la place** de ton salon ; elle y revient dès que tu relâches. Tu peux avoir 8 profils, chacun avec une touche différente (et différente de celle du push-to-talk).
- Les destinataires sont retenus par **identifiant** : pseudo changé, salon renommé, reconnexion… le profil suit. Un destinataire absent est grisé mais conservé. Ils sont propres à chaque serveur.
- Il faut le droit `whisper`. Une **annonce forcée** demande en plus `whisper_forced` : elle est entendue **même casque coupé**, même si la personne a coupé ton émetteur chez elle,
  et s'affiche en **bandeau dans l'application** (« Annonce — Directeur de course Marc »), jamais en fenêtre par-dessus un jeu. Le volume local de l'émetteur est ignoré : l'annonce s'entend au moins à 100 %.
- Quand quelqu'un te chuchote, son avatar est **entouré de la couleur de son rôle** dans la liste et un haut-parleur s'affiche à côté de son nom (un mégaphone pour une annonce forcée). Seuls les destinataires le voient.
- **Raccourcis** : clic droit sur un utilisateur, un rôle ou un salon → « Chuchoter à… » pour l'ajouter à un profil ou créer un profil. **Ctrl + clic** ajoute une personne à la sélection, **Maj + clic** prend une plage :
  clic droit sur la sélection (ou sur un salon, pour « les personnes présentes ») pour tout ajouter d'un coup (16 destinataires par profil au plus).
- **Partager ses profils** : section « Partager mes profils » du menu Whisper. Le fichier d'export contient les noms, l'option « annonce forcée » et les destinataires **du serveur courant**, **jamais les touches** ;
  l'ami l'importe, choisit ses propres touches, et rien n'est écrasé (un nom pris devient « Nom (2) »). Utile entre personnes du même serveur.

### Messages privés

Double-clic sur un utilisateur, ou clic droit → « Envoyer un message privé… ». Chaque conversation a son **onglet**. Le serveur **relaie sans rien conserver** et n'écrit jamais le contenu dans son journal ;
l'historique ne vit que dans l'application, le temps de la session (il disparaît à la fermeture de l'onglet, à la déconnexion ou au changement de serveur).
Honnêtement : le chiffrement va de chaque client au serveur, **pas de bout en bout** — n'y mets pas ce qui doit rester secret même pour l'administrateur du serveur.

### Server Hub

La liste de tes serveurs (nom, adresse, pseudo facultatif). Un serveur peut avoir son **mot de passe retenu** : il est gardé dans le **coffre d'identifiants de Windows**, jamais dans les réglages de Riftcom.
Un **serveur préféré** (étoile) peut être rejoint automatiquement au lancement. Si le coffre refuse ou ne retrouve pas le mot de passe, l'application l'explique et te laisse le ressaisir.

- **Ajouter un serveur depuis la connexion directe** : sur l'écran de connexion, le bouton *Enregistrer ce serveur dans le Server Hub…* ouvre le Hub avec le formulaire déjà rempli (adresse, pseudo, mot de passe saisi).
  Rien n'est enregistré tant que tu ne valides pas ; le mot de passe, si tu le gardes, va dans le coffre de Windows.
- **Changer de serveur depuis le Hub** : « Se connecter » est disponible même si tu es déjà connecté ailleurs. Riftcom te prévient que cela te déconnectera du serveur actuel, puis change en un geste.
- **Trier** : glisse une ligne vers le haut ou vers le bas. L'ordre est retenu.
- **Nom et icône** : le Hub, les onglets et la liste des salons montrent ceux du serveur, même hors connexion pour le Hub. Si tu donnes toi-même un nom à un serveur, c'est le tien qui s'affiche. La bannière se masque dans les Réglages.

### Zone de notifications

« Réduire dans la zone de notifications » (ou, si tu le règles ainsi, la croix de la fenêtre) cache la fenêtre **sans te déconnecter** : voix, push-to-talk et chuchotements continuent. Clic droit sur l'icône : Ouvrir / Quitter.

### Langue

Réglages → Langue : automatique (langue de Windows), français, anglais, espagnol, italien ou allemand. Les pseudos, noms de salons et de rôles et les messages ne sont **jamais** traduits.
D'autres langues s'ajoutent avec un simple fichier de dictionnaire (`ui/lang/`, voir le LISEZMOI qui s'y trouve dans les sources).

## Administrer un serveur

### Rôles et permissions

Un **rôle** regroupe des permissions et a une **priorité** (de 1 à 1000 ; plus c'est haut, plus il est puissant). Règle d'or : **on n'agit que sur des personnes ou des rôles de priorité strictement inférieure à la sienne**, et on ne peut accorder que
des permissions que l'on possède soi-même. Le serveur décide de tout : l'interface ne fait que lui envoyer des demandes.

| Permission | Permet de |
|---|---|
| `kick` / `ban` | exclure / bannir une identité |
| `rename_users` | imposer un pseudo, retirer un avatar |
| `manage_groups` | créer et modifier les rôles, les attribuer, créer des clés de privilège |
| `manage_channels` | créer, déplacer, supprimer les salons, importer / exporter la liste |
| `whisper` / `whisper_forced` | chuchoter / faire des annonces forcées |
| `bypass_channel_access` | entrer dans les salons réservés à certains rôles |
| `move_users` / `mute_users` | déplacer de force / réduire au silence |
| `edit_welcome` | modifier le message d'arrivée |
| `soundboard` | utiliser le soundboard : afficher son menu et envoyer des sons |
| `long_sounds` | envoyer avec le soundboard des sons de plus de 30 secondes, 5 minutes au plus |
| `double_connection` | ouvrir une deuxième connexion au même serveur, dans un autre onglet |
| `edit_server` | personnaliser le serveur : nom, icône, bannière, nombre de places |
| `reserved_slot` | entrer quand il ne reste que des places réservées |
| `*` | toutes les permissions, y compris celles qui seront ajoutées plus tard |

- **Devenir administrateur** : la clé de privilège du premier démarrage. Pour donner un rôle à quelqu'un d'autre : Admin Node → *Clés et import/export*, ou `riftcom-server token <rôle>`,
  ou, une fois le rôle attribué, depuis l'inspecteur ou un clic droit. Une clé (`RFC-…`) est à usage unique et affichée une seule fois.
- **S'attribuer des rôles** : un administrateur peut se donner des rôles de priorité inférieure (pilotes, équipe A…) et les retirer, ce qui permet de s'en servir dans les listes de chuchotement. Il ne peut ni retirer son propre rôle d'administrateur,
  ni retirer un rôle à un autre administrateur (en ajouter, oui).
- **Rôle affiché** : à côté d'un pseudo, c'est le rôle de plus haute priorité. À égalité, celui qui donne le plus de permissions, puis le premier par ordre alphabétique.
- **Nom et couleur du rôle administrateur** : un administrateur qui a toutes les permissions peut renommer et recolorer **n'importe quel** rôle, y compris le sien (« Amiral », « Big boss »…). Sa priorité et ses droits restent figés.
- **Couleurs lisibles** : si la couleur d'un rôle est trop proche du fond du thème (presque noir sur fond sombre, pastel sur fond clair), le **texte** de son nom est éclairci ou assombri automatiquement ; la pastille garde la vraie couleur.
- Il reste toujours au moins un rôle avec tous les droits. Supprimer un rôle le retire aussitôt à ceux qui l'avaient, et un rôle encore réservé à un salon ne peut pas être supprimé.

### Admin Node (dans le client)

L'entrée **Admin Node** n'apparaît que pour qui possède `manage_channels` (onglet *Salons*), `manage_groups` (onglet *Rôles et permissions*), `ban` (onglet *Bannis*), `edit_welcome` (onglet *Message d'arrivée*), `edit_server` (onglet *Serveur*). Pour ajouter un salon sans l'ouvrir : **clic droit** dans la liste des salons → « Nouveau salon… », ou sur un salon → « Ajouter un sous-salon… » (`manage_channels`).
- **Salons** : créer (à la racine ou sous un autre salon, jusqu'à 8 niveaux), renommer, régler places et débit, monter / descendre, ranger sous un salon ou en sortir, supprimer, choisir le **salon d'arrivée**,
  réserver à des rôles, définir ou retirer un mot de passe. Les mots de passe de salon sont **enregistrés hachés** : personne ne peut les relire, pas même un administrateur. Un numéro de salon supprimé n'est jamais réutilisé.
  On ne supprime pas le salon d'arrivée, ni un salon qui a des sous-salons ; supprimer un salon renvoie ses occupants au salon d'arrivée.
- **Rôles** : créer, modifier (nom affiché, couleur, priorité, permissions), supprimer. Boutons « Silence / Parole » pour réduire au silence les membres d'un rôle.
- **Bannis** : liste (pseudo, motif, auteur, date) et « Lever le ban ».
- **Clés et import/export** : créer une clé de privilège pour un rôle ; exporter ou importer la liste des salons au format JSON (voir plus bas).
- **Message d'arrivée** (`edit_welcome`) : texte montré à chaque personne à sa connexion, dans le chat ou dans une fenêtre à fermer. `{pseudo}` y est remplacé par le pseudo de la personne ; un texte vide retire le message. 880 octets au plus. Il n'est pas remontré après une reconnexion automatique.
- **Serveur** (`edit_server`) : le **nom**, l'**icône** et la **bannière** que voient les personnes connectées, et le nombre de **places** (2 à 512). Des places peuvent être **réservées** : quand il ne reste qu'elles, seuls les rôles qui ont `reserved_slot` entrent. Une connexion en double et une clé d'API occupent chacune une place ; baisser le nombre de places n'exclut personne. Les images sont réduites avant l'envoi. Pour la bannière, tu choisis la partie à montrer (cadre cinq fois plus large que haut, 1200 × 240 idéalement). La bannière peut ouvrir une page web : son adresse est montrée en entier et confirmée avant.

### Modération : déplacer et réduire au silence

- **Déplacer** (`move_users`) : sélectionne une ou plusieurs personnes (Ctrl / Maj + clic) puis « Déplacer… », ou glisse-les sur un salon, ou clic droit sur un salon → « Déplacer ici » / « Déplacer un rôle ici ».
  Le déplacement est **forcé** : mot de passe, rôle requis et nombre de places sont ignorés. Chaque personne est prévenue.
- **Réduire au silence** (`mute_users`) : une personne, tous les occupants d'un salon, ou tous les membres connectés d'un rôle. Elle entend les autres et sait pourquoi on ne l'entend pas. Le silence suit **l'identité**
  (se reconnecter ne le lève pas) mais pas un redémarrage du serveur.
- **Donner ou retirer un rôle à plusieurs personnes** (`manage_groups`) : mêmes endroits (clic droit sur la sélection, sur un salon ou sur une personne). Le serveur revérifie chaque demande et indique combien de personnes sont concernées.
- Dans tous les cas, les personnes de rang égal ou supérieur sont ignorées, et le résumé le dit.

### Fichiers du serveur et modification à la main

Dossier de données : `%APPDATA%\Riftcom Server` (installation par application) ou `C:\Riftcom\data` (anciens scripts). Sous Linux : `/var/lib/riftcom/<nom>`, ou le volume `/data` avec Docker.
- `riftcom_channels.json` — salons (sous-salons dans `children`, `max_users`, `bitrate_kbps`, `default_channel`, protection par `access.password` et `access.groups`).
  Tout champ inconnu est refusé pour signaler les fautes de frappe ; un mot de passe écrit en clair à la main reste accepté et est haché au premier enregistrement fait par l'application.
- `riftcom_groups.json` — rôles, priorités, permissions (modifiables depuis l'Admin Node).
- `riftcom_welcome.json` — message d'arrivée (modifiable depuis l'Admin Node).
- `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` — nom, places, lien et images du serveur (modifiables depuis l'Admin Node).
- `riftcom_identities.json` — qui a quels rôles, pseudos imposés, bans. Il peut être édité **pendant que le serveur tourne** : il est relu à chaque modification, les personnes connectées sont mises à jour tout de suite,
  et un JSON invalide laisse l'ancien état en place (le journal le signale).
- `riftcom_tokens.json` — clés de privilège en attente (jamais stockées en clair).
- `server_settings.json` — port, mot de passe du serveur (**en clair** : ne le partage pas).
- `logs\riftcom_server.log` — le journal du serveur de l'application, avec la date (UTC) de chaque ligne. Voir « Journaux » ci-dessous.
- `servers\2`, `servers\3`… — les autres serveurs de l'application, avec les mêmes fichiers dans chaque dossier. Un serveur retiré est gardé dans `servers\removed-…`.

### Journaux

L'application serveur écrit son journal dans `logs\` (dossier des données). Le bouton **Ouvrir le dossier des journaux** du tableau de bord y mène directement.
La **rotation est automatique** : quand `riftcom_server.log` atteint 5 Mo, il devient `riftcom_server.log.1` (les précédents sont décalés) ; on garde au plus 5 archives, les plus anciennes sont supprimées.
Les journaux ne dépassent donc jamais **30 Mo** (6 fichiers). Le contenu du chat n'y figure pas, ni celui des messages privés. Les appels de l'API y sont inscrits avec le nom de la clé.

### Export / import JSON des salons

Admin Node → *Clés et import/export* (permission `manage_channels`). Le format est celui de `riftcom_channels.json`, avec ces facilités :
- `id` est facultatif ; les salons sont reconnus par leur **chemin de noms** (`Course › Stand A`) ; un champ absent prend sa valeur par défaut ; `"default": true` désigne le salon d'arrivée ;
- `access.password` peut être écrit en clair (le serveur le hache) ; **sans** mot de passe dans le fichier, l'ancien est **conservé** ; l'export n'inclut les mots de passe (hachés) que sur demande, et un tel export est un secret ;
- les rôles d'accès (`access.groups`) sont toujours ceux du fichier et doivent exister ;
- **Fusionner** crée et met à jour sans rien supprimer ; **Remplacer** supprime aussi les salons absents du fichier ;
- **tout ou rien** : une seule erreur et rien n'est modifié, le message dit où. Un fichier fait au plus 96 Ko.

## Automatiser : `riftcom-ctl` et API REST

Pour un compte « programme », on crée un rôle (le rôle `api` existe par défaut sur un nouveau serveur, avec la seule permission `manage_channels` ; ajoute-lui ce qu'il faut) et on lui donne une clé de privilège.
**Toute action est revérifiée par le serveur** d'après les droits du rôle : l'API n'a aucun pouvoir propre.

### `riftcom-ctl` (ligne de commande)

    riftcom-ctl srv.exemple.fr:9987 --password SECRET --token RFC-XXXX-XXXX-XXXX-XXXX --fingerprint AAAA-BBBB-... whoami
    riftcom-ctl srv.exemple.fr:9987 --password SECRET --fingerprint AAAA-... channels export salons.json
    riftcom-ctl srv.exemple.fr:9987 --password SECRET --fingerprint AAAA-... channels import salons.json --replace
    riftcom-ctl srv.exemple.fr:9987 --password SECRET --fingerprint AAAA-... token create commissaire

L'outil garde sa propre identité dans `riftcom_api.key` (à protéger comme un mot de passe : elle porte le rôle). **L'empreinte du serveur doit être fournie la première fois** (`--fingerprint`) et n'est jamais acceptée
automatiquement si elle change. Le mot de passe peut venir de la variable `RIFTCOM_PASSWORD`. Code de sortie 0 = succès.

### API REST (HTTPS)

**Dans l'application serveur Windows (recommandé)** : tableau de bord → carte **API REST (HTTPS)**.
1. Coche *Activer l'API* (port TCP 8443 par défaut ; *Accessible depuis le réseau* l'ouvre à tout le réseau, sinon seul cet ordinateur y accède), puis *Appliquer*.
2. L'application se connecte toute seule au serveur local. **Chaque clé a sa propre connexion** : son **nom devient son pseudo** sur le serveur et le **rôle** que tu choisis fixe ses droits.
3. *Créer une clé* pour chaque programme appelant : donne-lui un nom (par exemple `sms`) et choisis son rôle (`api` par défaut : gestion des salons et rien d'autre). Elle s'affiche **une seule fois** (seule son empreinte est gardée) et se retire d'un clic.
   Pour des droits particuliers, **crée d'abord un rôle** dans l'Admin Node (`api_sms`, par exemple) : il apparaît ensuite dans la liste. Le journal du serveur indique alors « API « sms » GET /v1/channels -> 200 », et la liste des connectés montre « sms » avec son rôle.
   Une pastille verte à côté de chaque clé indique que sa connexion au serveur fonctionne ; sinon la raison s'affiche (rôle supprimé, connexion perdue…).
4. L'**empreinte du certificat HTTPS** s'affiche : les clients doivent la vérifier ou l'épingler.

Réseau ouvert : ouvre aussi le port TCP dans le pare-feu Windows (l'application ne gère que la règle UDP de la voix). Si le port TCP est déjà pris, l'ancien réglage est conservé et l'erreur est expliquée.

**Autonome (`riftcom-api`)** :

    riftcom-server token api                      (clé de privilège pour la première connexion du service)
    riftcom-api key new mon-site                  (clé d'API d'un programme appelant, affichée une seule fois)
    riftcom-api monserveur.fr:9987 --password SECRET --token RFC-XXXX-... --fingerprint AAAA-BBBB-... --self-signed --listen 127.0.0.1:8443

HTTPS est intégré : `--cert` / `--key` pour un certificat existant (Let's Encrypt par exemple), ou `--self-signed` (empreinte SHA-256 affichée : épingle-la avec `curl --pinnedpubkey` ou `--cacert riftcom_api_cert.pem`).
Par défaut le service n'écoute que sur `127.0.0.1` ; pas de HTTP en clair. Si la connexion au serveur Riftcom est perdue, le service s'arrête : relance-le par une tâche planifiée.

**Authentification** : `Authorization: Bearer RFA-…` à chaque requête (sinon 401). Une clé par programme, révocable ; le journal indique quelle clé a fait quoi, jamais le contenu des requêtes.

**Routes** (JSON ; `{id}` = numéro de salon ; un utilisateur se désigne par son numéro de session ou son identifiant stable de 16 caractères hexadécimaux) :

| Méthode et route | Rôle |
|---|---|
| `GET /v1/me` | rôles et permissions du service, version du serveur |
| `GET /v1/channels`, `GET /v1/channels/{id}` | salons (arborescence par `parent`, rôles d'accès, occupants) |
| `POST /v1/channels` | créer : `name`, `parent` (numéro ou `null`), `max_users`, `bitrate_kbps`, `password`, `groups` |
| `PATCH /v1/channels/{id}` | modifier (champs facultatifs ; `password: null` retire la protection) |
| `POST /v1/channels/{id}/move` | `{ "parent": n \| null, "index": k }` |
| `POST /v1/channels/{id}/default` | salon d'arrivée |
| `DELETE /v1/channels/{id}` | supprimer |
| `GET /v1/channels/export[?passwords=true]`, `POST /v1/channels/import[?replace=true]` | liste JSON complète (mêmes règles que l'Admin Node : tout ou rien) |
| `GET /v1/users` | utilisateurs connectés, avec leurs rôles |
| `POST /v1/users/{u}/roles` `{ "role": … }`, `DELETE /v1/users/{u}/roles/{rôle}` | donner / retirer un rôle |
| `POST /v1/users/{u}/move` `{ "channel": n }` | déplacer |
| `GET /v1/roles`, `POST /v1/roles`, `PATCH /v1/roles/{nom}`, `DELETE /v1/roles/{nom}` | rôles (`permissions` visibles avec `manage_groups`) |
| `POST /v1/tokens` `{ "role": … }` | clé de privilège à usage unique |

Les « catégories » sont des salons qui en contiennent d'autres. Codes : 200/201 succès ; 400 requête mal formée ; 401 clé invalide ; 403 droits insuffisants ; 404 inconnu ; 409 existe déjà ;
422 valeur refusée par le serveur (le message l'explique) ; 503/504 serveur injoignable. Les commandes s'exécutent **une à la fois**. Les mots de passe de salon ne sont jamais renvoyés.

    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" https://127.0.0.1:8443/v1/channels
    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" \
         -d '{"name":"Stand A","parent":7,"max_users":4,"groups":["commissaire"]}' https://127.0.0.1:8443/v1/channels

*Limite connue* : les listes de chuchotement sont des réglages propres à chaque client, le serveur ne les connaît pas : l'API ne peut ni les lire ni les modifier (elles se partagent par export / import, voir plus haut).

## Personnaliser : thèmes et disposition

### Disposition

- **Menu de gauche réduit aux icônes** : bouton « Réduire le menu » en bas du menu (le même le rouvre).
- **Volet de droite (inspecteur) masquable** : bouton à droite de la barre du haut.
- **Redimensionner à la souris** : glisse le bord entre le menu et le contenu, entre la liste des salons et le chat, et entre le chat et l'inspecteur. **Double-clic** : taille d'origine.
  Au clavier : séparateur sélectionné (Tab), puis flèches gauche / droite (Maj : pas plus grand). Tirer le menu sous 130 px le réduit aux icônes.

Ces choix sont retenus sur l'ordinateur.

### Thèmes

Réglages → **Thème**, avec aperçu immédiat (« Annuler » revient au thème enregistré). Quatre thèmes sont fournis : **Riftcom sombre** (d'origine), **Cendre** (gris doux, bleu acier), **Indigo** (anthracite, accent indigo) et **Clair**.
Les couleurs d'état (vert connecté, ambre attention, rouge erreur) gardent leur sens dans tous les thèmes.

**Créer un thème** (un éditeur de texte suffit : aucun outil, aucune compilation) :

1. Réglages → **Dossier des thèmes** (ou, à la main, le dossier `themes` à côté de `settings.json`, dans `%APPDATA%\Riftcom`).
2. Y créer un dossier (minuscules, chiffres, `-` ou `_` ; par exemple `mon-theme`) contenant :
   - `theme.css` — les couleurs (prends `themes/riftcom-sombre/theme.css`, livré avec l'application, comme modèle) ;
   - `theme.json` (facultatif) : `{ "name": "Mon thème", "author": "Moi", "scheme": "dark" }` (`scheme` : `dark` ou `light`, pour les cases à cocher, menus et barres de défilement natifs).
3. Rouvrir les réglages : le thème apparaît dans la liste.

`theme.css` redéfinit des variables dans `:root`. Une couleur s'écrit en **trois nombres « R G B »** séparés par des espaces (`--accent: 88 101 242;`). Toute variable non redéfinie garde la valeur du thème d'origine.

| Variable | Rôle |
|---|---|
| `--bg-base`, `--bg-surface`, `--bg-elevated`, `--bg-hover` | fond de la page, des panneaux et barres, des éléments en relief (champs, cartes), survol |
| `--border-subtle`, `--border-strong` | bordures fines / marquées |
| `--text-1`, `--text-2`, `--text-2b`, `--text-3`, `--text-4`, `--text-5` | texte, du plus marqué au plus discret ; `--level-off` : barre de niveau éteinte |
| `--accent` | boutons pleins ; `--accent-soft` : teintes (fonds légers, bordures, anneaux) ; `--accent-text`, `--accent-text-hi` : texte accentué ; `--on-accent` : texte posé sur l'accent |
| `--ok`, `--err`, `--warn`, `--violet` (et leur variante `-hi`) | nuances de texte des états (vert, rouge, ambre, violet) |
| `--font-sans`, `--font-mono` | polices |
| `--nav-w`, `--list-w`, `--insp-w` | largeurs d'origine du menu, de la liste des salons et de l'inspecteur |

`theme.css` peut aussi contenir n'importe quelle règle CSS pour aller plus loin (voir la dernière règle du thème Indigo, qui rend le bouton de navigation actif plein).

**Sécurité** : un thème est du CSS, jamais du code : il ne peut ni lancer de script ni se connecter à Internet. Il peut en revanche changer l'apparence de n'importe quel élément :
**n'installe que des thèmes de personnes de confiance**.

## Fichiers à sauvegarder

| Fichier | Où | Pourquoi |
|---|---|---|
| `identity.key` | `%APPDATA%\Riftcom` (client) | ton identité et tes rôles. **Ne la partage jamais.** Pour changer de PC, copie-la. |
| `riftcom_server.key` | dossier de données du serveur | l'identité du serveur : sans elle, tous les clients voient une **empreinte différente** et les identités (rôles, bans) ne sont plus reconnues. **À sauvegarder, à ne jamais partager.** |
| `riftcom_channels.json`, `riftcom_groups.json`, `riftcom_identities.json`, `riftcom_welcome.json`, `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` | dossier de données du serveur | salons, rôles, qui a quoi, bans, message d'arrivée, nom et images du serveur. |
| `riftcom_api_<nom>_<…>.key` | dossier de données du serveur | identité de chaque clé d'API de l'application serveur (porte son rôle : secrète ; supprimée quand la clé est retirée). `riftcom_api.key` est celle de `riftcom-ctl` / `riftcom-api` autonome. |
| `settings.json`, `known_servers.txt`, `volumes.json`, `sounds\`, `soundboard.json`, `soundboard\` | `%APPDATA%\Riftcom` (client) | réglages, empreintes de confiance et volume choisi pour chaque personne ; sons personnels ; grille et sons du soundboard. Aucun mot de passe n'y figure. |

La désinstallation ne supprime **jamais** ces dossiers.

## Sécurité

**Ce qui est protégé**
- Voix, pseudos et mots de passe sont **chiffrés et authentifiés** (ChaCha20-Poly1305), avec des clés propres à chaque session et une **confidentialité persistante** : un enregistrement du trafic reste illisible même si la clé du serveur fuit plus tard.
- **Usurpation du serveur** détectée grâce à l'empreinte épinglée ; le mot de passe n'est envoyé qu'après vérification.
- Paquets falsifiés, rejoués ou venus d'inconnus : ignorés. Essais de mot de passe : adresse bloquée 60 secondes après 5 échecs. Le serveur ne répond jamais aux paquets invalides et ses réponses sont plus petites que les requêtes (pas d'amplification).
- Aucun mot de passe de serveur n'est écrit dans les réglages du client ; ceux que tu choisis de retenir vont dans le coffre de Windows. Les mots de passe de salon sont hachés (PBKDF2-SHA256).

**Ce qui ne l'est pas (encore)**
- Un observateur du réseau peut deviner *quand* quelqu'un parle et la taille des paquets (inhérent à Opus en débit variable).
- À la toute première connexion, si l'empreinte n'est pas comparée, un attaquant actif présent à cet instant précis peut s'intercaler : **compare toujours l'empreinte**.
- Les messages privés ne sont pas chiffrés de bout en bout (voir plus haut).
- Le décodeur Opus est `unsafe-libopus` (le libopus officiel traduit en Rust : même flux audio, rien à installer). Un passage au libopus d'origine est prévu avant une large diffusion.
- L'application serveur garde le mot de passe du serveur **en clair** dans `server_settings.json` : protège ce dossier.

## Versions et mises à jour

- Numérotation `0.<jalon>.<correctif>`. Le **protocole réseau** a son propre numéro (10 aujourd'hui) : un client et un serveur ne se comprennent que s'il est identique.
- Face à une autre version, l'application affiche « serveur trop ancien : mets-le à jour » ou « serveur plus récent : mets ton client à jour » au lieu de rester muette.
- **Mets toujours le serveur à jour avant les clients.** La version du client s'affiche sous le logo (survol : version du protocole), celle du serveur dans l'en-tête.
- Pour mettre à jour, clique sur *Mettre à jour* dans le client (à partir de la 0.27.0) ou dans l'application serveur (à partir de la 0.28.0), ou lance le nouvel installeur : les données ne sont pas touchées.
- **Notification de nouvelle version** : au lancement (une fois par heure au plus), puis une fois par jour s'il reste ouvert, le client demande à GitHub quelle est la dernière version publiée.
  Si elle est plus récente, un **bandeau dans l'application** (jamais une fenêtre par-dessus ton jeu) propose *Mettre à jour*, *Ignorer cette version* ou *Plus tard*.
  Sous Windows, *Mettre à jour* télécharge l'installeur, vérifie sa signature, puis ferme, installe et relance l'application. Si tu es connecté à un serveur, rien n'est coupé avant que tu cliques sur *Installer et redémarrer*. En cas d'échec, le bouton *Télécharger* ouvre la page de la version.
  Aucune information sur toi n'est envoyée, et rien n'est installé sans toi. Réglages → *Prévenir quand une nouvelle version est disponible* pour désactiver, ou *Vérifier maintenant* pour tester à la demande. La réponse s'ouvre dans une fenêtre de l'application.
- **L'application serveur prévient aussi** : un bandeau en haut du tableau de bord (*Mettre à jour* / *Ignorer cette version* / *Plus tard*). Une fois l'installeur téléchargé et vérifié, elle affiche **combien de personnes sont connectées** et attend ton accord avant de couper le serveur ; s'il n'y a personne, elle installe directement. Le serveur redémarre tout seul, puis les clients se reconnectent. Comme le serveur tourne des semaines sans être ouvert, il vérifie toutes les heures si un jour est passé depuis le dernier appel à GitHub. La case se trouve dans les réglages du tableau de bord et s'applique tout de suite, sans redémarrer le serveur. Le serveur en ligne de commande, lui, ne vérifie rien.
- Venant de **OpenVox** (ancien nom du projet) ? Au premier lancement, Riftcom **copie** (sans rien supprimer) l'identité, les réglages, les serveurs connus et, côté serveur, la clé, les salons, les rôles et les identités : empreinte et rôles sont conservés.
  Les installeurs désinstallent OpenVox. Une fois que tout fonctionne, tu peux effacer à la main `%APPDATA%\OpenVox` et `%APPDATA%\OpenVox Server` (garde d'abord `identity.key` et `openvox_server.key`).

## En cas de problème

- **Personne ne peut se connecter au serveur** : pare-feu (règle UDP de Riftcom Server ; bouton « Réparer la règle »), redirection de port de la box, bon port saisi, mot de passe correct. Le journal du serveur dit pourquoi un client est refusé.
- **« Je n'entends rien » / « on ne m'entend pas »** : choisis le bon périphérique dans les Réglages, vérifie que Windows autorise le micro, et que ton seuil de voix n'est pas trop haut (la barre verte doit dépasser le trait orange).
- **Le push-to-talk ne marche pas dans un jeu** : lance Riftcom en administrateur si le jeu l'est.
- **L'antivirus signale l'installeur du serveur** (« Trojan » ou similaire) : c'est un *faux positif*, fréquent pour un programme nouveau et non signé qui ouvre le pare-feu, démarre avec Windows et n'a pas de fenêtre. Riftcom n'utilise ni PowerShell ni commande encodée.
  Tu peux signaler le fichier à Microsoft (<https://www.microsoft.com/wdsi/filesubmission>, « Software developer ») ou exclure `%LOCALAPPDATA%\Riftcom Server`. La vraie solution est la signature de code de l'exécutable.
- **Le mot de passe retenu ne marche pas** : l'application te dit si le coffre de Windows refuse ou ne retrouve rien ; ressaisis le mot de passe.
- **« Empreinte différente »** : le serveur a changé (réinstallation sans sa clé `riftcom_server.key`) ou quelqu'un s'interpose. N'accepte qu'après vérification auprès de l'administrateur ; il faut taper `REMPLACER` pour confirmer.

## Compiler depuis les sources

Prérequis (Windows) : Rust, les outils C++ de Visual Studio, `cargo install tauri-cli --locked` (WebView2 est fourni avec Windows 11).

    cargo test                                        (tests de tout le projet)
    cargo build --release -p riftcom-server           (serveur en ligne de commande)
    docker build -t riftcom-server .                  (image Docker du serveur)
    cd apps\desktop        && cargo tauri build       (installeur du client : src-tauri\target\release\bundle\nsis\)
    cd apps\server-desktop && cargo tauri build       (installeur du serveur)

Organisation : `crates/protocol` (messages, chiffrement), `crates/server`, `crates/client`, `crates/app` (moteur de l'application de bureau, sans interface), `crates/api` (`riftcom-api`),
`apps/desktop` et `apps/server-desktop` (applications Tauri 2, interface web dans `ui/`). Chaque application a son propre dossier `target`.
Ajouter un thème fourni d'origine : créer `apps/desktop/ui/themes/<id>/` (mêmes fichiers) et l'ajouter à `ui/themes/themes.js` ; recompiler `ui/tailwind.css` (`npm run build:css`) n'est nécessaire que si de nouvelles classes Tailwind sont ajoutées.
Les en-têtes réseau et étiquettes de chiffrement gardent volontairement l'ancien nom interne « OpenVox » : les changer casserait les identités existantes.
