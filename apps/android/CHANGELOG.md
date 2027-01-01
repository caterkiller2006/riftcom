# Journal des changements : Riftcom pour Android

La numérotation est propre à Android. Le **protocole** réseau, lui, est commun : le téléphone et le serveur ne se comprennent que s'il est identique.

## 0.4.1 — choix des sons corrigé (protocole 10)

- **Sons** : le choix passe par le sélecteur de fichiers d'Android. Sur certains téléphones, l'application de musique se proposait aussi, mais sans donner accès au fichier : « Son illisible ».
- **Journal** : si un fichier est encore refusé, la raison y est détaillée, sans son nom.

## 0.4.0 — soundboard (protocole 10)

- **Sons** : un nouvel onglet, si ton rôle a la permission `soundboard`. Choisis des fichiers audio du téléphone, puis touche une case pour les envoyer. Elle se touche de nouveau pour arrêter.
- **Qui l'entend** : ton salon, ou un salon, un rôle ou une personne à qui le son est chuchoté. *Pour moi seul* ne l'envoie à personne.
- **Réglages de chaque son** : nom, couleur, volume, et micro coupé ou non pendant qu'il joue. La grille a 2 ou 3 colonnes.
- **Durée** : 30 secondes, ou 5 minutes avec la permission `long_sounds`.
- **Son en cours** : il s'affiche au-dessus du micro dans tous les onglets, avec *Stop*. Un appel téléphonique l'arrête.

## 0.3.0 — son haute qualité, cadrage de l'avatar (protocole 10)

- **Son haute qualité**, à activer dans les réglages, pour le haut-parleur et les casques filaires : les voix et les sons passent par la voie de la musique au lieu de celle d'un appel. Sur haut-parleur, les autres peuvent s'entendre en écho : dans ce cas, désactive-le.
- **Casque Bluetooth** : son micro reste toujours utilisé, donc le son est celui d'un appel, sauf si le téléphone et le casque gèrent tous deux Bluetooth LE Audio. Les réglages indiquent si le téléphone le gère.
- **Casque branché ou connecté en cours de conversation** : le son y passe tout seul, et revient au téléphone quand on le retire.
- **Avatar** : on choisit la partie à montrer avec un ou deux doigts, ou l'image entière.
- **Réglages** en bas de l'écran dès l'ouverture, comme après la connexion.
- **Rôle affiché** : le même que sur PC quand plusieurs rôles ont la même priorité (avec un serveur 0.36.0).

## 0.2.2 — nouvelles versions annoncées plus tôt (protocole 10)

- **Nouvelle version** cherchée à chaque ouverture de l'application, une fois par heure au plus. Avant, l'annonce pouvait attendre le lendemain.

## 0.2.1 — mises à jour plus visibles (protocole 10)

- **Vérifier maintenant** ouvre une fenêtre quand une nouvelle version existe. Avant, une ligne apparaissait tout en haut des réglages, hors de vue.
- **Téléchargement** suivi dans cette fenêtre, qu'on peut fermer pour continuer en arrière-plan.

## 0.2.0 — chuchotements (protocole 10)

- **Chuchoter** à une ou plusieurs personnes, à un salon entier ou à un rôle : touche une personne ou un salon, puis *Chuchoter*. Une barre violette apparaît au-dessus du micro : on la maintient pour parler, même en détection de voix. Le **+** ajoute des destinataires (16 au plus). Le rôle doit donner le droit de chuchoter, comme sur PC.
- **Chuchotement reçu** : la personne est entourée de violet, et la barre propose de lui répondre. La croix ramène au groupe choisi avant.
- **Écran verrouillé** : le bouton violet s'ajoute au grand bouton *Maintenir*.
- **Mise à jour plus simple** : à partir d'Android 12, le téléphone peut installer la version suivante sans redemander confirmation. Une notification propose ensuite de rouvrir Riftcom.

## 0.1.0 — première version (protocole 10)

- **Salons et voix**, avec détection de voix ou *Maintenir pour parler*, réduction de bruit et volume par personne.
- **Écran éteint ou verrouillé** : la voix continue, et un grand bouton *Maintenir* s'ouvre depuis la notification.
- **Chat des salons et messages privés**, avec notifications.
- **Avatars, icône et bannière** du serveur.
- Thème sombre ou clair ; français, anglais, espagnol, italien et allemand.
- L'application prévient quand une nouvelle version est disponible.
