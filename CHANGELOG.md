# Journal des changements

Numérotation : `0.<jalon>.<correctif>`. Le numéro de **protocole** réseau est indépendant : un client et un serveur ne se comprennent que s'il est identique.
Quand le protocole change, **mets le serveur à jour avant les clients**. Le guide complet est dans `README`.

## 0.37.0 — anti-écho sur haut-parleurs (protocole 10, inchangé)

- **Anti-écho** (Réglages, désactivé par défaut) : si tu écoutes sur haut-parleurs, ton micro ne renvoie plus aux autres les voix et les sons joués par Riftcom.
- Il n'agit pas sur le son des jeux ou des autres logiciels. Avec un casque, laisse-le désactivé.
- Le serveur ne change pas.

## 0.36.3 — fin de la reprise d'un serveur Docker (protocole 10, inchangé)

- **Serveur Docker** : à la fin de `riftcom-docker adopt`, le script te laisse vérifier, puis propose de supprimer l'ancien conteneur si tout marche, ou de le remettre. Les données ne sont jamais effacées.
- Rien ne change dans les applications Windows.

## 0.36.2 — Docker Compose installé par le script (protocole 10, inchangé)

- **Serveur Docker** : quand Docker Compose manque, répondre « o » l'installe vraiment. La réponse était ignorée.
- Rien ne change dans les applications Windows.

## 0.36.1 — script Docker (protocole 10, inchangé)

- **Serveur Docker** : un seul script, `install-docker.sh`, installe, met à jour, arrête, démarre et règle les serveurs. Il s'appelle ensuite `riftcom-docker`.
- **Docker Compose** est maintenant demandé. S'il manque, le script propose de l'installer sur Debian, Ubuntu et Mint.
- **Serveur déjà lancé à la main** : `riftcom-docker adopt <conteneur>` le reprend avec ses données.
- Rien ne change dans les applications Windows.

## 0.36.0 — cadrage des images et rôle affiché (protocole 10, inchangé)

- **Cadrage** : un avatar ou l'icône d'un serveur se cadre avant l'envoi, comme la bannière.
- **Image entière** : pour un avatar, une icône ou une bannière, on peut réduire l'image jusqu'à la voir en entier. Le vide est rempli par l'image elle-même, floutée.
- **Avatar dans les Réglages** : on le choisit sans être connecté.
- **Rôle affiché** : quand plusieurs rôles ont la même priorité, celui qui donne le plus de permissions s'affiche, puis le premier par ordre alphabétique. Il ne dépend plus de l'ordre d'attribution. **Le serveur doit être à jour.**

## 0.35.0 — sons longs au soundboard (protocole 10, inchangé)

- **Nouvelle permission** `long_sounds` (*Sons longs*) : les rôles qui l'ont envoient des sons de 5 minutes au plus, par exemple un hymne avant une course. Sans elle, la limite reste de 30 secondes. Les rôles qui ont tous les droits l'ont déjà.
- **Mets le serveur à jour d'abord**, puis les clients qui envoient ces sons. Ceux qui écoutent n'ont rien à faire.

## 0.34.3 — nouvelles versions annoncées plus tôt (protocole 10, inchangé)

- **Nouvelle version** : le client et l'application serveur la cherchent à chaque ouverture (une fois par heure au plus), puis une fois par jour s'ils restent ouverts. Avant, l'annonce pouvait attendre le lendemain.

## 0.34.2 — réponse visible à « Vérifier maintenant » (protocole 10, inchangé)

- **Vérifier maintenant** (client et application serveur) : une nouvelle version s'annonce dans une fenêtre de l'application. Avant, le bandeau apparaissait en haut, hors de vue. La recherche automatique garde son bandeau discret.

## 0.34.1 — onglets plus clairs, double-clic (protocole 10, inchangé)

- Onglets : le micro et le casque coupés se voient sur chaque onglet, même quand il n'est pas affiché.
- Double-clic sur une personne : ouvre ses messages privés.
- Interface en anglais, espagnol, italien et allemand : les droits des rôles, les raccourcis combinés et les détails des salons sont maintenant traduits.

## 0.34.0 — serveur Linux (protocole 10, inchangé)

- **Serveur Linux** pour VPS, Raspberry Pi ou PC (x86_64 et ARM 64 bits), à installer avec un seul script. Il tourne en service, redémarre avec la machine, et peut héberger plusieurs serveurs.
- **Image Docker**, avec un exemple prêt à l'emploi pour deux serveurs.
- **`riftcom-server`** : un seul dossier de données (`--data`), réglages par variables d'environnement, mot de passe dans un fichier, et arrêt propre.
- Les fichiers sont les mêmes que sous Windows : un serveur peut passer de l'un à l'autre en gardant son empreinte.
- Rien ne change dans les applications Windows. L'API REST pour Linux viendra plus tard.

## 0.33.1 — onglets et serveurs triables (protocole 10, inchangé)

- **Onglets** : glisse un onglet pour le déplacer. La touche « onglet suivant » suit ce nouvel ordre.
- **Server Hub** : glisse une ligne pour changer l'ordre de tes serveurs. Il est retenu d'un lancement à l'autre.
- Rien ne change côté serveur.

## 0.33.0 — personnalisation et plusieurs serveurs (protocole 10, inchangé)

- **Personnalisation** : donne à ton serveur un nom, une icône et une bannière, dans le nouvel onglet *Serveur* de l'Admin Node. Tout le monde les voit aussitôt, à la place de l'adresse.
- **Le client retient** l'icône et le nom de chaque serveur : le Server Hub les montre même hors connexion. Quand un serveur change d'icône, la nouvelle remplace l'ancienne.
- **Nombre de places** réglable de 2 à 512, avec des places réservées si tu veux.
- **Nouvelles permissions** `edit_server` (personnaliser) et `reserved_slot` (utiliser les places réservées). Les rôles qui ont tous les droits les ont déjà.
- **Plusieurs serveurs** dans la même application, chacun avec son port, son mot de passe, ses salons, ses rôles et ses bannis. Ton serveur actuel ne change pas : il devient le premier de la liste.
- **Serveur plein** : une clé de privilège n'est plus perdue si toutes les places sont prises.
- Mets à jour le **serveur** puis les clients. Les versions plus anciennes se connectent toujours, sans voir la personnalisation.

## 0.32.0 — onglets, plusieurs serveurs à la fois (protocole 10, inchangé)

- **Onglets** : ouvre d'autres connexions avec le bouton **+**, jusqu'à huit, vers d'autres serveurs ou vers le même. Chaque onglet a son salon et son chat.
- **Micro automatique** : il ne parle que dans l'onglet actif et se tait dans les autres, que tu continues d'entendre à un volume réglable. Un clic ou une touche, même en jeu, passe de l'un à l'autre.
- **Témoins** dans les autres onglets : quelqu'un parle, te chuchote ou t'a écrit.
- **Nouvelle permission** `double_connection` : se connecter deux fois au même serveur, dans deux salons. Un petit **2** marque la deuxième connexion. Les rôles qui ont tous les droits l'ont déjà.
- Après une coupure, chaque onglet reprend sa place sans laisser de « fantôme ».
- Mets à jour le **serveur** d'abord pour la connexion en double. Des serveurs différents fonctionnent sans attendre.

## 0.31.0 — soundboard (protocole 10, inchangé)

- **Soundboard** : une grille de sons à lancer d'un clic ou d'une touche, même en jeu. Tu choisis le nombre de lignes et de colonnes, et pour chaque case le nom, la couleur, le fichier (30 secondes au plus), le volume et la destination : ton salon ou un profil Whisper.
- **Nouvelle permission** `soundboard` : le menu n'apparaît que pour les rôles qui l'ont. Les rôles qui ont tous les droits l'ont déjà.
- **Micro coupé pendant le son**, réglable case par case. *Écouter pour moi seul* permet d'essayer sans déranger, et *Stop* arrête tout.
- **Partage** : exporte ta grille avec ses sons, ou importe celle de quelqu'un. Les touches ne sont pas partagées.
- Mets à jour le **serveur** d'abord : sans lui, la permission n'existe pas et le menu reste caché. Les clients plus anciens entendent les sons sans mise à jour.

## 0.30.0 — message d'arrivée et sons (protocole 10, inchangé)

- **Message d'arrivée** : écris dans l'Admin Node un texte montré à chaque connexion, dans le chat ou dans une fenêtre. `{pseudo}` y devient le pseudo de la personne.
- **Nouvelle permission** `edit_welcome` pour choisir les rôles qui peuvent le modifier. Les rôles qui ont tous les droits l'ont déjà.
- **Sons** quand tu entres dans un salon, quand quelqu'un y arrive ou le quitte, à la déconnexion et, si tu le veux, pour les messages privés. Quatre styles, volume à part, et tes propres fichiers si tu préfères.
- **Pas de rafale** : cinquante personnes déplacées d'un coup ne donnent qu'un seul son. Casque coupé, aucun son.
- Mets à jour le **serveur** puis les clients pour le message d'arrivée. Les clients plus anciens se connectent toujours, sans le voir.
- **Icône blanche corrigée** : après une désinstallation puis une réinstallation, la barre des tâches affiche de nouveau l'icône de Riftcom. L'épingle, elle, est à refaire dans ce cas ; une mise à jour en un clic la conserve.
- **Installeur** : par-dessus une version plus ancienne, il propose maintenant d'installer directement la nouvelle, sans désinstaller. Les réglages et l'épingle sont conservés.

## 0.29.1 — volume par personne (protocole 10, inchangé)

- **Volume par personne plus efficace** : à 200 %, on entend la personne environ deux fois plus fort (+10 dB au lieu de +6).
- **Plus de saturation** : un limiteur retient les pointes au lieu de les couper, même quand plusieurs personnes parlent fort en même temps.
- **Volume retenu** pour chaque personne et chaque serveur, même après une reconnexion, un redémarrage ou un changement de pseudo. Une personne réglée à 0 % est signalée dans la liste.
- Annonces forcées : elles s'entendent au moins à 100 %, et gardent un volume que tu aurais augmenté.

## 0.29.0 — chuchotements visibles et petites fenêtres (protocole 10, inchangé)

- **On voit qui te chuchote** : son avatar est entouré de la couleur de son rôle, avec un haut-parleur à côté de son nom, ou un mégaphone pour une annonce forcée. Seuls les destinataires d'un chuchotement le voient.
- **Ajouter un salon par clic droit** depuis la fenêtre principale : dans la liste des salons (*Nouveau salon…*) ou sur un salon (*Ajouter un sous-salon…*), pour qui peut gérer les salons.
- **Admin Node** n'apparaît plus que pour les personnes qui ont des droits d'administration.
- **Petites fenêtres** : le chat garde toujours une largeur utilisable, les colonnes se resserrent d'elles-mêmes puis reprennent la largeur choisie ; plus de textes superposés ni de bouton *Envoyer* qui disparaît.

## 0.28.1 — maintenance (protocole 10, inchangé)

- **Application serveur** : les boutons du bas du tableau de bord sont alignés et regroupés ; *Quitter* est à part.
- Clés d'API : le champ du nom de la clé, écrasé et presque invisible, a retrouvé sa place.

## 0.28.0 — mise à jour en un clic du serveur (protocole 10, inchangé)

- **Application serveur : la mise à jour s'installe depuis le tableau de bord.** Le bandeau propose *Mettre à jour* : le téléchargement se fait pendant que le serveur tourne, puis l'application s'installe et redémarre avec le serveur.
- **Personne n'est coupé sans ton accord** : le bandeau indique combien de personnes sont connectées et attend que tu cliques sur *Installer et redémarrer*. S'il n'y a personne, l'installation est immédiate. Les clients se reconnectent ensuite tout seuls.
- Même protection que le client : un installeur dont la signature ou la version ne correspond pas est refusé.
- Pour l'application serveur, cette version s'installe encore à la main ; les suivantes se feront en un clic.

## 0.27.1 — maintenance (protocole 10, inchangé)

- Première version proposée par la mise à jour en un clic aux clients 0.27.0. Rien ne change à l'utilisation.
- Tests du serveur isolés d'une éventuelle ancienne installation d'OpenVox sur le même PC.

## 0.27.0 — mise à jour en un clic (protocole 10, inchangé)

- **Client Windows : la mise à jour s'installe depuis l'application.** Le bandeau propose *Mettre à jour* : le téléchargement se fait en arrière-plan, puis l'application se ferme, s'installe et redémarre. Si tu es connecté à un serveur, elle attend que tu cliques sur *Installer et redémarrer*.
- **Mises à jour signées** : un installeur dont la signature ou la version ne correspond pas est refusé. En cas d'échec, le bouton ouvre la page de téléchargement, comme avant.
- Cette version s'installe encore à la main ; les suivantes se feront en un clic. L'application serveur continue de prévenir seulement.

## 0.26.0 — espagnol, italien et allemand (protocole 10, inchangé)

- **Trois nouvelles langues** pour le client et l'application serveur : espagnol, italien et allemand (Réglages → Langue). Ce sont des traductions automatiques : la relecture par des locuteurs natifs est la bienvenue.
- Le README et ce journal existent dans ces langues ; les installeurs proposent la page dans la langue de Windows (l'assistant d'installation lui-même est aussi disponible dans ces langues). Le menu de l'icône est traduit lui aussi.
- La confirmation d'une empreinte modifiée accepte le mot affiché dans la langue courante (REEMPLAZAR, SOSTITUISCI, ERSETZEN…), en plus de REMPLACER et REPLACE.

## 0.25.6 — notification de version (protocole 10, inchangé)

- Le contrôle « une fois par jour » n'est plus marqué comme fait quand GitHub n'a pas répondu ou qu'aucune version n'était encore publiée : un échec ne bloque plus la notification pendant 23 heures. Le client re-vérifie aussi toutes les heures.

## 0.25.5 — application serveur (protocole 10, inchangé)

- **L'application serveur prévient des nouvelles versions** : bandeau dans le tableau de bord (Télécharger / Ignorer cette version / Plus tard), vérification au plus une fois par jour (le serveur re-contrôle toutes les heures car il reste ouvert longtemps), case à cocher et bouton « Vérifier maintenant ».

## 0.25.4 — présentation GitHub (protocole 10, inchangé)

- README : logo, badges, captures d'écran (français et anglais) et liste des points forts en tête de page GitHub ; ce bloc n'est pas repris dans les pages installées avec l'application.

## 0.25.3 — documentation (protocole 10, inchangé)

- `deploy/windows` : guide et script d'installation rendus génériques (plus de référence à un hébergeur ou à un serveur particulier).

## 0.25.2 — scripts de déploiement (protocole 10, inchangé)

- **`deploy/windows`** : le script d'installation cherchait encore l'ancien préfixe de clé (`OVX-`) et n'affichait donc pas la clé de privilège administrateur du premier démarrage (`RFC-…`) ; corrigé. Le journal est mis de côté au-delà de 5 Mo. Le guide est remis à jour (ancienne section sur le protocole supprimée, renvoi vers l'application serveur et la page des versions).

## 0.25.1 — dépôt GitHub (protocole 10, inchangé)

- La notification de nouvelle version interroge désormais le dépôt `caterkiller2006/riftcom`. `.gitignore` écarte aussi les raccourcis `.lnk`.

## 0.25.0 — publication (protocole 10, inchangé)

- **Projet prêt pour GitHub** : licence MPL-2.0 (`LICENSE`), `SECURITY.md`, `CONTRIBUTING.md`, modèles de tickets, `.gitignore` (qui écarte clés et réglages locaux).
- **GitHub Actions** : tests à chaque modification (`ci.yml`) ; à chaque étiquette `vX.Y.Z`, les installeurs Windows du client et de l'application serveur sont construits et publiés (`release.yml`).
- **Client : notification de nouvelle version** — bandeau dans l'application (Télécharger / Ignorer cette version / Plus tard), vérification au plus une fois par jour, réglable et testable à la demande dans les Réglages. La mise à jour automatique en un clic viendra ensuite.

## 0.24.3 — installeur (protocole 10, inchangé)

- **L'épingle de la barre des tâches survit aux mises à jour** (client et application serveur) : l'installeur met le raccourci épinglé de côté avant de désinstaller l'ancienne version, puis le remet en place. La protection s'applique à partir de la mise à jour *suivante* (c'est le désinstalleur de l'ancienne version qui doit la connaître).

## 0.24.2 — correctifs et améliorations (protocole 10, inchangé)

**Application serveur**
- **Une clé d'API = sa propre identité** : son **nom devient son pseudo** sur le serveur et on choisit son **rôle** à la création (plus de rôle « api » obligatoire). Plusieurs API se distinguent dans les journaux et dans la liste des connectés.
  Une pastille indique si la connexion de chaque clé fonctionne. Pour des droits particuliers, créer d'abord un rôle dans l'Admin Node.
- **Les appels d'API sont dans le journal du serveur**, avec le nom de la clé.
- **Journaux sur disque avec rotation** (`logs\`, 5 Mo par fichier, 6 fichiers au plus, soit 30 Mo) et bouton **Ouvrir le dossier des journaux**.
- Les clés d'API déjà créées continuent de fonctionner (rôle « api » ; elles se reconnectent avec leur nom comme pseudo).

**Client**
- **Connexion directe** : bouton *Enregistrer ce serveur dans le Server Hub…* qui ouvre le Hub avec le formulaire rempli.
- **Le bandeau audio du bas (micro, casque, seuil, volume, déconnexion) reste visible sur toutes les pages** : Whisper, Server Hub et Admin Node.
- **Liste des salons** : les utilisateurs sont triés par poids de leur rôle le plus élevé (un admin au-dessus d'un pilote), puis par ordre alphabétique.
- **Server Hub** : on peut se connecter à un autre serveur sans repasser par le client vocal ; un avertissement précise que cela déconnecte du serveur actuel.

## 0.24.1 — correctif (protocole 10, inchangé)

- **Menu réduit : logo et icônes corrigés** (le logo n'est plus déformé, les icônes sont centrées dans leur surlignage ; pastille de messages privés conservée).
- **Anglais : la confirmation d'une empreinte modifiée** acceptait seulement « REMPLACER » alors que l'écran demandait « REPLACE » : les deux sont acceptés.
- **Documentation** : README et journal des changements réécrits, en français et en anglais. Les installeurs les copient à côté du programme (pages HTML) et proposent de les ouvrir en fin d'installation.

## 0.24.0 — jalon 24 (protocole 10, inchangé)

**Disposition réglable**
- Le menu de gauche peut être **réduit aux icônes** ; le volet de droite (inspecteur) peut être **masqué**.
- Les **séparateurs se déplacent à la souris** (menu, liste des salons, inspecteur) ; double-clic = taille d'origine ; flèches du clavier ; les choix sont retenus.

## 0.23.1 — correctif (protocole 10, inchangé)

- **Corrigé : couleurs de rôle, indentations et pastilles disparues** dans l'Admin Node et ailleurs (conséquence technique des thèmes).
- **Nom et couleur du rôle administrateur modifiables** : un rôle qui a toutes les permissions peut renommer et recolorer n'importe quel rôle, y compris le sien (« Amiral », « Big boss »…).
  Sa priorité et ses droits restent figés ; le serveur refuse tout autre changement.
- Mettre à jour le serveur pour profiter du renommage des rôles.

## 0.23.0 — jalon 23 (protocole 10, inchangé)

**Thèmes**
- Quatre thèmes fournis (**Riftcom sombre**, **Cendre**, **Indigo**, **Clair**), choix dans Réglages avec aperçu immédiat.
- **Thèmes personnalisés** : un dossier avec un fichier `theme.css`, sans aucun outil ni recompilation ; bouton « Dossier des thèmes » dans Réglages. Guide dans le README.
- **Couleurs de rôle toujours lisibles** : le texte d'un rôle presque noir (ou presque blanc, ou pastel) est éclairci ou assombri selon le thème, la pastille garde la vraie couleur.

## 0.22.0 — jalon 22 (protocole 10, inchangé)

- **Sélection de plusieurs personnes** : Ctrl + clic (ajouter / retirer) et Maj + clic (plage).
- **Chuchotements** : ajouter une sélection, un salon (ses occupants) à un profil, ou créer un profil avec ces personnes (16 destinataires au plus).
- **Rôles en lot** : donner ou retirer un rôle à une sélection, aux occupants d'un salon, ou à une seule personne, avec compte rendu.

## 0.21.0 — jalon 21 (protocole 10, inchangé)

- **API REST intégrée à l'application serveur** : carte « API REST (HTTPS) » du tableau de bord (activation, port, accès réseau, clés d'API créées et retirées d'un clic,
  empreinte du certificat). Elle redémarre avec le serveur et se donne seule son rôle `api`. `riftcom-api` reste disponible en programme autonome.

## 0.20.0 — jalon 20 (protocole 10, inchangé)

- **Messages privés** : l'avatar de l'interlocuteur s'affiche.
- **Touches** : les noms suivent la disposition réelle du clavier (AZERTY compris : « & », « é », « ! »…) ; davantage de touches utilisables (Pause, Verr. Num, touches multimédia…).
- **Mot de passe retenu** : plus d'échec silencieux (le coffre de Windows est relu après enregistrement, et les problèmes sont expliqués).
- **Réduction de bruit** (option dans Réglages, calcul local, désactivée par défaut).

## 0.19.0 — jalon 19 (protocole 10, inchangé)

- **API REST en HTTPS : `riftcom-api`** : salons, utilisateurs, rôles, clés de privilège, export / import ; clés d'API révocables ; le serveur revérifie chaque action.
- **Partage de profils de chuchotement** : export et import (sans les touches).

## 0.18.0 — jalon 18 (protocole 10)

- **Le projet devient Riftcom** : nouveau nom, nouvelles icônes. Les données de l'ancienne installation sont **copiées** au premier lancement (identité, serveurs connus, réglages ;
  côté serveur : clé, salons, rôles, identités). Les installeurs désinstallent OpenVox sans toucher aux données.
- **Raccourcis combinés** (jusqu'à 4 touches) pour le push-to-talk et les chuchotements ; nouveaux raccourcis **Couper le micro** et **Sourdine**.
- **Un administrateur peut s'attribuer des rôles** de priorité inférieure à la sienne.
- **Clés de privilège depuis l'application** (Admin Node › Clés et import/export).
- **Export / import JSON des salons**, fusion ou remplacement, tout ou rien.
- **`riftcom-ctl`** : outil en ligne de commande pour automatiser un serveur ; rôle `api` par défaut.
- Protocole 10 : reconstruire serveur et clients ensemble.

## 0.17.0 — jalon 17 (protocole 9)

- **Rôles relus depuis `riftcom_identities.json`** : une modification à la main est prise en compte tout de suite, sans redémarrage, y compris pour les personnes connectées.
- **Un administrateur peut ajouter un rôle à un autre administrateur** (jamais en retirer).
- **Réduit au silence** : micro barré en rouge. **« X a coupé votre son »** : tu es prévenu quand quelqu'un te coupe chez lui.
- **Niveau du micro** réglable (0 à 300 %), avec essai en direct.
- Protocole 9.

## 0.16.1 — correctifs (protocole 8, inchangé)

- Serveur Windows : faux avertissement « le pare-feu ne laisse pas passer le port » corrigé.
- Serveur Windows : le sélecteur de langue ne revient plus sur l'ancienne langue.

## 0.16.0 — jalon 16 (protocole 8, inchangé)

- **Server Hub** : mot de passe facultatif par serveur (gardé dans le coffre d'identifiants de Windows, jamais dans les réglages) ; **serveur préféré** et connexion automatique au lancement.
- Serveur Windows : la liste des rôles se met à jour en direct ; moins de signalements antivirus (plus de PowerShell ni de commande encodée).

## 0.15.0 — jalon 15 (protocole 8, inchangé)

- **Traduction français / anglais** du client et de l'application serveur (automatique, français ou anglais), extensible par un fichier de dictionnaire. Les pseudos, noms de salons et de rôles et les messages ne sont jamais traduits.
- Icône propre au serveur. Installeurs en français et en anglais.

## 0.14.0 — jalon 14 (protocole 8, inchangé)

- **Riftcom Server pour Windows** : application sans console, icône dans la zone de notifications, assistant au premier lancement, tableau de bord, règle de pare-feu automatique, installeur.
  Reprise des données d'une installation par script (`C:\Riftcom\data`).
- Client : « Réduire dans la zone de notifications ».

## 0.13.0 — jalon 13 (protocole 8)

- **Zone de notifications** : le client peut être réduit sans se déconnecter (voix, push-to-talk et chuchotements continuent).
- **Server Hub** : liste de tes serveurs.
- **Bannis** : liste et « Lever le ban » dans l'Admin Node.

## 0.12.0 — jalon 12 (protocole 7)

- **Déplacer un rôle entier** vers un salon.
- **Changer son pseudo** soi-même (le pseudo de l'écran de connexion reste prioritaire, sauf pseudo imposé).
- **Avatars** (images recadrées et réduites, gardées en mémoire sur le serveur seulement).

## 0.11.0 — jalon 11 (protocole 6)

- **Déplacements forcés** (une ou plusieurs personnes, même vers un salon fermé ou plein) et **mise au silence imposée** (une personne, un salon, un rôle) ; sélection multiple et glisser-déposer.
- Nouvelles permissions `move_users` et `mute_users` à accorder dans l'Admin Node sur un serveur existant.

## 0.10.0 — jalon 10 (protocole 5)

- **Admin Node** : gestion des salons et éditeur graphique de rôles et permissions, avec garde-fous côté serveur.
- Mots de passe de salon enregistrés hachés.

## 0.9.0 — jalon 9 (protocole 4)

- Destinataires de chuchotement retenus par **identifiant** (renommer ne casse plus rien).
- **Messages privés** en onglets, sans conservation côté serveur.
- Numéros de version affichés (client et serveur).

## Avant

Jalons 1 à 8 : protocole et relais UDP chiffré, client console, mot de passe, salons et chat, application de bureau, push-to-talk, reconnexion automatique, identités, rôles et permissions,
chuchotements et annonces forcées, avertissement de version incompatible, déploiement Windows.
