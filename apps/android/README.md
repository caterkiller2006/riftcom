# Riftcom pour Android

Android 8 ou plus récent, processeur 64 bits (`arm64-v8a`).

- `app/src/main/assets/ui/` : l'interface, une page embarquée sans accès au réseau.
- `app/src/main/java/` : le service vocal, l'écran verrouillé, les notifications, le coffre des mots de passe et les mises à jour.
- `../../crates/mobile/` : le moteur (connexion, chiffrement, voix), commun avec l'application PC.

## Fabriquer

`bash apps/android/construire.sh` donne une version d'essai (« Riftcom essai »), qui s'installe à côté de la vraie. Les outils nécessaires sont décrits en tête du script.

## Publier une version

Android n'accepte une mise à jour que si elle est signée avec la même clé que la version installée. À faire **une seule fois** :

1. Créer la clé, dans un dossier hors du dépôt, en choisissant un mot de passe :
   `keytool -genkeypair -keystore riftcom-android.jks -storetype PKCS12 -alias riftcom -keyalg RSA -keysize 4096 -validity 18250 -dname CN=Riftcom`
2. Sur GitHub, Settings > Secrets and variables > Actions, créer `ANDROID_KEYSTORE` (le fichier `.jks` converti en base64) et `ANDROID_KEYSTORE_PASSWORD`.
3. **Sauvegarder la clé et son mot de passe.** S'ils sont perdus, aucune mise à jour ne sera plus possible : chacun devra désinstaller l'application, donc perdre son identité et ses rôles.

Ensuite, pour chaque version :

1. Changer `versionAndroid` dans `app/build.gradle.kts` et ajouter une section à `CHANGELOG.md`.
2. Pousser l'étiquette `android-vX.Y.Z`. GitHub fabrique, signe et publie l'APK sur la page `android`, dont l'adresse ne change jamais.

Les versions Android et Windows sont indépendantes. **Seule exception : quand le numéro de protocole change, publier les deux**, sinon les téléphones ne pourront plus se connecter aux serveurs à jour.

La page `android` est une « pre-release » : la dernière version du dépôt doit rester celle de Windows, car c'est elle que lisent les applications PC et `install.sh`.

## Règles de Google à surveiller

Google étend en 2027 au monde entier la vérification des développeurs, y compris hors du Play Store. Sans inscription, l'installation d'un APK demandera des étapes de plus.
Un compte gratuit « diffusion limitée » existe pour un petit cercle (50 appareils) : <https://developer.android.com/developer-verification>.
