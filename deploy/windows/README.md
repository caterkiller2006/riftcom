# Déployer le serveur Riftcom sur Windows Server

Testé uniquement sur le papier : ces scripts n'ont pas été exécutés sur un vrai Windows Server.
Si une étape échoue, copie le message d'erreur.

## 1. Compiler un exécutable autonome (sur ton PC)

Dans PowerShell, dossier `C:\riftcom` :

    $env:RUSTFLAGS = "-C target-feature=+crt-static"
    cargo build --release -p riftcom-server
    Remove-Item Env:RUSTFLAGS

Résultat : `target\release\riftcom-server.exe`. Le `+crt-static` l'embarque avec ce dont il a besoin :
rien à installer sur le serveur (pas de « Visual C++ Redistributable »).

## 2. Copier sur le serveur OVH

Mets dans un même dossier du serveur (copier-coller par le Bureau à distance, ou `scp`) :
`riftcom-server.exe`, `install-server.ps1`, `uninstall-server.ps1`.

## Mise à jour depuis une version précédente (important)

Cette version change le protocole : **serveur et applications doivent être mis à jour ensemble**. Un ancien client ne
verra plus le serveur (« pas de réponse »), et inversement. Prévois l'installateur à jour pour tout le monde avant de
relancer le serveur. Chaque utilisateur reçoit automatiquement son identité au premier lancement.

Les chuchotements ajoutent de nouveaux messages : un ancien serveur ou un ancien client les ignore (tout le reste fonctionne),
mais ils ne marcheront que si le serveur ET les applications sont à jour. Les droits se règlent dans `riftcom_groups.json`
(`whisper`, `whisper_forced`) ; par défaut, directeur de course et commissaire les ont.

## 3. Installer

PowerShell **en tant qu'administrateur**, dans ce dossier :

    Set-ExecutionPolicy -Scope Process Bypass
    .\install-server.ps1

Le script crée `C:\Riftcom`, ouvre le pare-feu Windows (UDP 9987), enregistre une tâche qui démarre
avec Windows et se relance après un plantage, puis affiche :
- le **mot de passe** (généré, ou celui donné avec `-Password`), à noter tout de suite ;
- l'**empreinte** du serveur, à transmettre à tes utilisateurs ;
- au tout premier démarrage, une **clé de privilège administrateur** (`OVX-XXXX-…`, usage unique) : saisis-la dans le champ « Clé de privilège » de l'application à ta première connexion pour devenir administrateur. Plus tard : `C:\Riftcom\riftcom-server.exe token admin` (lancé depuis `C:\Riftcom\data`).

## 4. Vérifier côté OVH

Les serveurs dédiés OVH peuvent avoir un pare-feu réseau (« Network Firewall ») en plus de celui de Windows.
Par défaut il laisse tout passer ; s'il est activé pour ton adresse IP, ajoute une règle qui autorise
le protocole UDP vers le port 9987 (à vérifier dans ton interface OVH).

## 5. Tester

Depuis ton PC, dans l'application : adresse `IP_DU_SERVEUR:9987` (ou juste l'IP), ton pseudo, le mot de passe.
La première fois, l'application montre l'empreinte : compare-la à celle affichée par le script.

## 6. Ce que tu donnes à ton ami

1. L'adresse (`IP:9987`) ; 2. le mot de passe ; 3. l'empreinte (par un autre canal que le serveur lui-même,
par exemple en vocal ou en message privé) ; 4. l'application (installateur `cargo tauri build`).
Windows affichera « SmartScreen a empêché le démarrage… » car l'application n'est pas signée :
« Informations complémentaires » puis « Exécuter quand même ».

## Maintenance

| Action | Commande |
|---|---|
| Voir le journal en direct | `Get-Content C:\Riftcom\data\server.log -Tail 50 -Wait` |
| Arrêter / démarrer | `Stop-ScheduledTask "Riftcom Server"` / `Start-ScheduledTask "Riftcom Server"` |
| Mettre à jour | copier le nouveau `riftcom-server.exe` à côté du script, relancer `.\install-server.ps1` (même mot de passe : `-Password`) |
| Changer les salons | éditer `C:\Riftcom\data\riftcom_channels.json`, puis redémarrer la tâche |
| Désinstaller | `.\uninstall-server.ps1` (`-RemoveData` pour tout effacer) |

**Sauvegarde** : copie `C:\Riftcom\data\riftcom_server.key` et `C:\Riftcom\data\riftcom_identities.json` (rôles et bans). C'est l'identité de ton serveur : si elle est perdue,
tous les utilisateurs verront « l'identité du serveur a changé » et devront retaper `REMPLACER`.
Les heures du journal sont en UTC. Le journal grossit lentement ; supprime-le de temps en temps.

## Limites connues

- Le mot de passe se trouve en clair dans `C:\Riftcom\start-server.cmd`, dossier réservé aux administrateurs.
- Le serveur ne gère pas encore une inondation de fausses demandes de connexion : pendant une attaque de ce type,
  les nouvelles connexions peuvent être refusées (les utilisateurs déjà connectés ne sont pas touchés).
  À ma connaissance, la protection anti-DDoS d'OVH filtre déjà l'essentiel au niveau du réseau.
