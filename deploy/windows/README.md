# Déployer le serveur Riftcom sur Windows Server

Ces scripts installent le serveur **en ligne de commande** comme tâche qui démarre avec Windows, même sans session ouverte.
Pour un usage courant sur un PC ou un serveur où tu ouvres une session, l'**application serveur Windows** (installeur sur la page *Releases* du dépôt)
est plus simple : fenêtre, icône près de l'horloge, journaux avec rotation, API intégrée.
Ces scripts n'ont pas été vérifiés sur tous les Windows Server ; si une étape échoue, copie le message d'erreur dans un ticket GitHub.

## 1. Compiler un exécutable autonome (sur la machine de compilation)

Dans PowerShell, à la racine du projet :

    $env:RUSTFLAGS = "-C target-feature=+crt-static"
    cargo build --release -p riftcom-server
    Remove-Item Env:RUSTFLAGS

Résultat : `target\release\riftcom-server.exe`. Le `+crt-static` l'embarque avec ce dont il a besoin :
rien à installer sur le serveur (pas de « Visual C++ Redistributable »).

## 2. Copier sur le serveur

Mets dans un même dossier du serveur (copier-coller par le Bureau à distance, ou `scp`) :
`riftcom-server.exe`, `install-server.ps1`, `uninstall-server.ps1`.

## Mettre à jour

**Mets toujours le serveur à jour avant les clients.** Si les versions du protocole réseau diffèrent, l'application affiche
« serveur trop ancien » ou « serveur plus récent » au lieu de rester muette (le numéro de protocole est indiqué dans le CHANGELOG).
Pour mettre à jour le serveur : voir « Maintenance » plus bas.

## 3. Installer

PowerShell **en tant qu'administrateur**, dans ce dossier :

    Set-ExecutionPolicy -Scope Process Bypass
    .\install-server.ps1

Le script crée `C:\Riftcom`, ouvre le pare-feu Windows (UDP 9987), enregistre une tâche qui démarre
avec Windows et se relance après un plantage, puis affiche :
- le **mot de passe** (généré, ou celui donné avec `-Password`), à noter tout de suite ;
- l'**empreinte** du serveur, à transmettre à tes utilisateurs ;
- au tout premier démarrage, une **clé de privilège administrateur** (`RFC-XXXX-…`, usage unique) : saisis-la dans le champ « Clé de privilège » de l'application à ta première connexion pour devenir administrateur. Plus tard : `C:\Riftcom\riftcom-server.exe token admin` (lancé depuis `C:\Riftcom\data`).

## 4. Vérifier le pare-feu de l'hébergeur

Beaucoup d'hébergeurs (OVH, par exemple) proposent un pare-feu réseau en plus de celui de Windows.
S'il est activé pour l'adresse IP du serveur, ajoute une règle qui autorise
le protocole UDP vers le port du serveur (9987 par défaut) ; elle se règle dans l'interface de l'hébergeur.

## 5. Tester

Depuis un PC, dans l'application : adresse `IP_DU_SERVEUR:9987` (ou juste l'IP), ton pseudo, le mot de passe.
La première fois, l'application montre l'empreinte : compare-la à celle affichée par le script.

## 6. Ce que tu donnes à tes utilisateurs

1. L'adresse (`IP:9987`) ; 2. le mot de passe ; 3. l'empreinte (par un autre canal que le serveur lui-même,
par exemple en vocal ou en message privé) ; 4. l'application : l'installeur du client sur la page *Releases* du dépôt GitHub.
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

**Sauvegarde** : copie `C:\Riftcom\data\riftcom_server.key`, `riftcom_identities.json` (rôles et bans), `riftcom_groups.json` (rôles) et `riftcom_channels.json` (salons). C'est l'identité de ton serveur : si elle est perdue,
tous les utilisateurs verront « l'identité du serveur a changé » et devront retaper `REMPLACER`.
Les heures du journal sont en UTC. Au démarrage du serveur, un journal de plus de 5 Mo est mis de côté (`server.log.1`) ; supprime ce dernier de temps en temps.

## Limites connues

- Le mot de passe se trouve en clair dans `C:\Riftcom\start-server.cmd`, dossier réservé aux administrateurs.
- Le serveur ne gère pas encore une inondation de fausses demandes de connexion : pendant une attaque de ce type,
  les nouvelles connexions peuvent être refusées (les utilisateurs déjà connectés ne sont pas touchés).
  Chez de nombreux hébergeurs, la protection anti-DDoS filtre déjà l'essentiel au niveau du réseau (à vérifier auprès du tien).
