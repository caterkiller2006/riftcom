# Contribuer à Riftcom / Contributing

Merci de ton intérêt ! / Thanks for your interest!

**Signaler un bug ou proposer une idée** : ouvre un ticket (*Issues*) en précisant ta version, ton système
(Windows/Linux), ce que tu as fait, ce que tu attendais et ce qui s'est passé. Pour une faille de sécurité, voir `SECURITY.md`.
*Report a bug or suggest an idea*: open an issue with your version, OS, steps, expected and actual result.

**Proposer du code** : ouvre une *pull request* petite et ciblée. Avant, vérifie :
```bash
cargo build --workspace
cargo test --workspace
```
Règles importantes / Important rules :
- Le français est la langue source ; toute nouvelle phrase de l'interface s'ajoute aussi dans `lang/en.js` (client et serveur).
- **Ne renomme jamais** les étiquettes cryptographiques du protocole (`OpenVox identity v1`, `OpenVox v2 handshake`, `openvox/user-id/v1`) ni la signature de trame « OV » : cela casserait la compatibilité.
- Les mots de passe ne sont jamais écrits dans les réglages ; le contenu des messages n'est jamais journalisé.
- **Publier une version** (mainteneur) : monter le numéro (`Cargo.toml`, `tauri.conf.json`, `package.json`, `index.html`…), compléter les CHANGELOG, puis `git tag vX.Y.Z && git push --tags` : GitHub Actions construit les installeurs Windows et crée la version.
- Licence : MPL-2.0 (voir `LICENSE`). En contribuant, tu acceptes que ton code soit publié sous cette licence.
