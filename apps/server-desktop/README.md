# Riftcom Server (application Windows)

Le serveur Riftcom dans une application : pas de fenêtre de console, une icône dans la zone de notifications, un assistant
au premier lancement et un tableau de bord. Même principe que le client (Tauri 2), mais le moteur est `riftcom_server::host`.

## Compiler l'installeur

Prérequis : les mêmes que pour le client (Rust, outils C++ de Visual Studio, `cargo install tauri-cli --locked`).

    cd C:\riftcom\apps\server-desktop
    cargo tauri build          # installeur dans src-tauri\target\release\bundle\nsis\

Résultat : `Riftcom Server_0.34.0_x64-setup.exe`. Il s'installe pour l'utilisateur courant (aucun droit d'administrateur).

## Premier lancement

1. Assistant : mot de passe (ou « serveur ouvert »), port UDP, démarrage avec Windows.
2. **Windows demande l'autorisation d'ouvrir le port dans le pare-feu : accepte.** (Refusée ? Le serveur tourne, mais
   personne ne peut s'y connecter de l'extérieur : bouton « Réparer la règle de pare-feu » du tableau de bord.)
3. L'assistant affiche l'empreinte du serveur et la clé de privilège administrateur (à saisir une fois dans le client).

Si une ancienne installation par script existe (`C:\Riftcom\data`), ses données sont copiées : même identité, mêmes salons,
mêmes rôles, mêmes utilisateurs. **Arrête-la d'abord** (`deploy\windows\uninstall-server.ps1`, en administrateur, sans `-RemoveData`),
sinon le port est déjà pris.

## Au quotidien

- Icône près de l'horloge : clic gauche = fenêtre ; clic droit = Ouvrir / Changer le port… / Quitter.
- Changer le port, le mot de passe : tableau de bord > Réglages > Appliquer. Le serveur redémarre ; les clients se reconnectent
  tout seuls. Si le nouveau port ne démarre pas (déjà pris), l'ancien réglage est conservé.
- Mettre à jour (à partir de la 0.28.0) : bandeau du tableau de bord > Mettre à jour. S'il y a des personnes connectées, leur nombre s'affiche et rien
  n'est coupé avant « Installer et redémarrer ». Clé de signature et publication : voir `apps/desktop/README.md`, « Publier une version ».
- La croix de la fenêtre ne ferme pas le serveur. « Quitter » le fait (les utilisateurs sont déconnectés).

## Où sont les fichiers

`%APPDATA%\Riftcom Server` : `riftcom_server.key` (identité du serveur : **à sauvegarder, à ne jamais partager**),
`riftcom_channels.json`, `riftcom_groups.json`, `riftcom_identities.json`, `riftcom_tokens.json`, `riftcom_welcome.json`, `server_settings.json`
(port, mot de passe du serveur en clair : ce fichier ne doit pas être partagé non plus). La désinstallation ne les supprime pas.

## Modifier les rôles à la main

`riftcom_identities.json` (dans `%APPDATA%\\Riftcom Server`) peut être édité pendant que le serveur tourne : il est relu à chaque modification
(rôles, bans, pseudos imposés), sans redémarrage, et les personnes connectées sont mises à jour. Si le JSON est invalide, l'ancien état est
conservé et le journal le signale. Les rôles eux-mêmes (`riftcom_groups.json`) se modifient depuis l'Admin Node du client.

## Antivirus : « Trojan » détecté ?

Windows Defender (ou un autre antivirus) peut signaler un programme **nouveau et non signé** qui ouvre le pare-feu, s'ajoute au démarrage et
tourne sans fenêtre : ce sont exactement les gestes d'un logiciel malveillant, même si le code est inoffensif. C'est un *faux positif*.

Ce que fait Riftcom pour limiter le risque (depuis la 0.17.0) : aucun PowerShell, aucune commande encodée, aucun `reg.exe` ; `netsh` et le
registre sont appelés directement et de façon lisible.

Ce qui reste de ton côté :
- **Signer l'exécutable** (certificat de signature de code ou service de signature) : c'est la vraie solution. Sans signature, la détection
  dépend de la réputation du fichier, qui se construit avec le nombre d'installations.
- **Signaler le faux positif à Microsoft** : <https://www.microsoft.com/wdsi/filesubmission> (choisir « Software developer », joindre l'installeur).
  Les détections sont en général levées sous quelques jours.
- En attendant, ajouter le dossier `%LOCALAPPDATA%\Riftcom Server` (ou l'installeur) aux exclusions de l'antivirus.
