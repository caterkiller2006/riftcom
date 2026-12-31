# Riftcom Desktop

Application de bureau (Tauri 2) : interface web + moteur Rust (`crates/app`).
L'interface ne contient aucune logique réseau ou audio : elle affiche l'état envoyé par le moteur
et lui envoie des commandes (voir `src-tauri/src/main.rs` pour la liste).

## Lancer

Prérequis (Windows) : Rust, l'outil C++ de Visual Studio (déjà installés pour le reste du projet),
`cargo install tauri-cli --locked`. WebView2 est fourni avec Windows 11.

    cd apps\desktop
    cargo tauri dev            # lance l'application (première compilation : 10 à 20 minutes)
    cargo tauri build          # installateur Windows (.exe) dans src-tauri\target\release\bundle\
    cargo tauri build --no-bundle   # seulement l'exécutable, sans installateur

Démarre d'abord un serveur (dans le dossier principal : `cargo run --release -p riftcom-server`).
Cette application a son propre dossier `target`, séparé de celui du serveur et du client console.

Windows doit autoriser l'accès au micro : Paramètres > Confidentialité > Microphone >
« Autoriser les applications de bureau à accéder à votre microphone ».

## Push-to-talk et reconnexion

- **Push-to-talk** : Réglages > Mode d'émission > Push-to-talk > « Choisir… », puis appuie sur une touche du clavier
  ou un bouton de souris (3 à 5). Il fonctionne même quand un jeu est au premier plan. Si le jeu est lancé « en tant
  qu'administrateur », lance aussi Riftcom en administrateur (sinon Windows ne lui transmet pas les touches).
- **Reconnexion automatique** : si le serveur ne répond plus pendant 8 secondes, l'application réessaie toute seule
  (2, 3, 5, 8, 13, 20 puis 30 secondes entre les essais), puis te remet dans ton salon (mot de passe de salon compris)
  avec ton état muet/sourd. Elle s'arrête si le mot de passe du serveur a changé ou si son identité a changé
  (une question d'empreinte s'affiche alors). Le bouton « Annuler » du bandeau jaune abandonne.
  Pendant quelques secondes après une coupure réseau brève, ton ancien « fantôme » peut rester visible des autres.

## Identité et rôles

Au premier lancement, l'application crée ton **identité** (`identity.key`, dans `%APPDATA%\Riftcom`). **Sauvegarde-la** :
c'est elle qui porte tes rôles et protège ton compte ; si tu la perds, tu repars de zéro sur les serveurs, et si on te la
prend, on peut se faire passer pour toi. Pour changer de PC, copie ce fichier.

- Le champ **Clé de privilège** de l'écran de connexion sert une seule fois : il te donne un rôle (administrateur,
  commissaire…) sur ce serveur ; ensuite ton identité suffit.
- Les rôles sont colorés dans la liste des salons et dans le chat. Dans l'**inspecteur** (clic sur un utilisateur) apparaissent,
  selon tes droits et ton rang : Exclure, Bannir, Renommer, et les pastilles de rôles à donner ou retirer.
- Un pseudo imposé reste imposé, même si la personne se reconnecte, jusqu'à ce qu'on le lui rende (champ vide).
- Si tu es exclu ou banni, l'application te le dit avec le motif et **ne se reconnecte pas toute seule**.

## Chuchotements

Menu **Whisper** de la barre latérale (enregistrement immédiat, pas de bouton « Enregistrer »). Pour chaque profil (8 au plus) :
un nom, **une touche** (clavier ou bouton de souris 3 à 5, avec « Choisir… »), des destinataires (utilisateur, salon ou rôle ;
des suggestions sont proposées d'après le serveur connecté) et la case **Annonce forcée** (grisée si ton rôle n'en a pas le
droit). Chaque touche doit être différente, et différente de celle du push-to-talk. Le menu reste utilisable hors connexion.
- **Clic droit** sur un utilisateur ou un salon de la liste : « Chuchoter à… » ouvre la liste de tes profils (✓ = déjà
  dedans, un clic ajoute ou retire) et « Nouveau profil avec ce destinataire ». Sur un utilisateur qui a un rôle, on peut aussi
  viser son rôle. Le même menu propose « Couper chez moi » et, selon tes droits, Renommer, Exclure, Bannir. Le bouton
  « Whisper » de l'inspecteur ouvre la même liste de profils. Ces propositions n'apparaissent que si ton rôle a le droit de chuchoter.
- Les destinataires sont retenus par **identifiant** : pseudo changé, salon renommé, reconnexion… le profil suit tout seul (le nom affiché se met à jour). Un destinataire absent est grisé mais conservé, et retrouvé à son retour. On ajoute un destinataire à la main en tapant son nom parmi ceux du serveur connecté (hors connexion, on peut voir les profils mais pas ajouter). Les destinataires sont propres à chaque serveur.
- Tant que la touche est tenue, le micro s'ouvre (même si ton seuil de voix n'est pas atteint) et ta voix ne part que vers
  le profil ; une pastille violette « Chuchotement → … » (ou « Annonce → … ») s'affiche dans la barre du bas.
- Le profil indique **actif** s'il est enregistré sur le serveur : il faut le droit, et au moins un destinataire en ligne.
- Quand tu **reçois** une annonce forcée, un bandeau « Annonce — [rôle] [pseudo] » apparaît en haut de l'application et
  disparaît tout seul. L'application n'ouvre jamais de fenêtre par-dessus ton jeu.

## Messages privés

Clic droit sur un utilisateur → « Envoyer un message privé… », ou bouton « Message privé » de l'inspecteur. Chaque conversation
a son **onglet** (point vert = en ligne, pastille bleue = messages non lus, × = fermer et effacer) à côté de l'onglet « Salon ».
Une pastille s'affiche aussi sur « Client Vocal » quand tu es dans un autre menu. Rien n'est enregistré : l'historique vit en
mémoire pendant la session et disparaît à la fermeture de l'onglet, à la déconnexion ou au changement de serveur.

## Versions

La version de l'application s'affiche sous le logo (survol : version du protocole réseau) et celle du serveur dans l'en-tête
(« serveur v0.36.2 », si le serveur l'annonce).

## Publier une version (mise à jour en un clic)

Le client et l'application serveur n'installent que des mises à jour signées avec la clé privée du projet. À faire **une seule fois** :

1. `cargo tauri signer generate -w <dossier hors du dépôt>\riftcom-update.key` (choisir un mot de passe) : crée la clé privée et `riftcom-update.key.pub`.
2. Copier le contenu du fichier `.pub` dans `src-tauri/tauri.conf.json` **des deux applications** (`apps/desktop` et `apps/server-desktop`), champ `plugins > updater > pubkey` (cette clé-là est publique).
3. Sur GitHub, Settings > Secrets and variables > Actions, créer `TAURI_SIGNING_PRIVATE_KEY` (contenu du fichier `.key`) et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. **Sauvegarder la clé privée et son mot de passe.** S'ils sont perdus, les applications installées refuseront les versions suivantes : il faudra les réinstaller à la main.

Ensuite, chaque étiquette `vX.Y.Z` publie les installeurs signés, `latest.json` (consulté par les clients) et `latest-server.json` (consulté par l'application serveur), écrits par `deploy/latest-json.ps1`.

La même étiquette construit le **serveur Linux** (archives x86_64 et ARM, `install.sh`, `SHA256SUMS`, image `ghcr.io/caterkiller2006/riftcom-server`), après l'avoir installé et essayé pour de vrai (`deploy/linux/test.sh`). Un échec de cette partie ne bloque pas Windows.
**Une seule fois**, après la première publication : sur GitHub, Packages > riftcom-server > Package settings > Change visibility > *Public*, sinon personne d'autre ne peut télécharger l'image.
Une compilation locale (`cargo tauri build`) n'a pas besoin de la clé : la signature n'est activée que par `src-tauri/tauri.release.conf.json`.

## Données

`%APPDATA%\Riftcom\` : `settings.json` (pseudo, dernier serveur, périphériques audio, seuil de voix, volume),
`known_servers.txt` (empreintes des serveurs de confiance) et `volumes.json` (volume choisi pour chaque personne). Les mots de passe ne sont jamais dans ces fichiers : si tu choisis de retenir celui d'un serveur du Hub, il va dans le coffre d'identifiants de Windows.

## Modifier l'interface

Les fichiers sont dans `ui/` (`index.html`, `app.js`, `app.css`, et `themes/` pour les thèmes : voir le README principal, « Thèmes d'interface »). Le CSS Tailwind est déjà compilé
(`ui/tailwind.css`) ; si tu ajoutes de nouvelles classes Tailwind : `npm install` puis `npm run build:css`.
Les polices (Inter, JetBrains Mono) sont embarquées dans `ui/fonts/` : l'application n'appelle aucun site externe.
