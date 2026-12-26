# Ajouter une langue à Riftcom

L'interface est écrite en français. Chaque autre langue est un dictionnaire : « texte français » → « traduction ».

1. Copie `lang/en.js` en `lang/<code>.js` (par exemple `de.js`) et change `window.OV_LANGS.en` en `window.OV_LANGS.de`.
2. Traduis les valeurs (à droite des deux-points). Ne touche pas aux clés (à gauche).
   - `{0}`, `{1}`… sont des valeurs qui changent (un pseudo, un nombre) : garde-les dans la traduction, dans l'ordre qui convient à ta langue.
   - `{0:t}` (dans une clé seulement) : cette valeur est elle-même un texte à traduire (par exemple un message d'erreur).
3. Dans `i18n.js`, ajoute la langue à `LANG_NAMES` (`de: 'Deutsch'`), et dans `index.html` une balise `<script src="lang/de.js"></script>`
   avant `i18n.js`. Dans `src-tauri/src/main.rs`, les libellés du menu de l'icône sont dans `tray_labels`.
4. Même chose pour l'application serveur (`apps/server-desktop/ui`), qui a son propre dictionnaire.

Un texte sans traduction reste en français. Les contenus des utilisateurs (pseudos, noms de salons, messages) ne sont jamais traduits.
