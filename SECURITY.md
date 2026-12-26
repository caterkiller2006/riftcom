# Sécurité / Security

**Français** — Si tu trouves une faille de sécurité dans Riftcom, **ne l'écris pas dans un ticket public**.
Utilise l'onglet *Security → Report a vulnerability* du dépôt GitHub (signalement privé). Indique la version
(`v0.x.y`), ce que tu as observé et, si possible, comment le reproduire. Les failles sont corrigées en priorité
et mentionnées dans le CHANGELOG une fois la correction publiée.

Sont particulièrement utiles : le chiffrement et la poignée de main du serveur, l'authentification (mots de passe,
clés de privilège, clés d'API), la gestion des rôles et des permissions, et l'API REST.

**English** — If you find a security vulnerability in Riftcom, **do not open a public issue**. Use the repository's
*Security → Report a vulnerability* tab (private report). Include the version (`v0.x.y`), what you observed and,
if possible, how to reproduce it. Fixes are prioritised and credited in the CHANGELOG once released.

## Rappels / Reminders

- `identity.key`, `riftcom_server.key` et les clés d'API sont secrets : ne les partage jamais, ne les publie pas. / Never share or publish them.
- N'installe que des thèmes de confiance (ce sont des fichiers CSS). / Only install trusted themes.
