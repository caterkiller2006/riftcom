//! Message d'arrivée : montré à chaque personne à sa connexion, modifiable depuis l'Admin Node (permission « edit_welcome »).
//!
//! Le texte part tel quel ; c'est le client qui remplace `{pseudo}` par le pseudo de la personne.

use std::path::Path;

use riftcom_protocol::{perm, sanitize_welcome, Control};
use serde::{Deserialize, Serialize};

use crate::{store, Server};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Welcome {
    /// Vide : pas de message.
    pub text: String,
    /// `true` : dans une fenêtre, à fermer ; `false` : dans le chat.
    pub popup: bool,
}

impl Welcome {
    /// Fichier absent : aucun message. Illisible : aucun message, et une ligne dans le journal (jamais de quoi empêcher le démarrage).
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        match serde_json::from_str::<Welcome>(&text).ok().and_then(|w| Some(Welcome { text: sanitize_welcome(&w.text)?, ..w })) {
            Some(w) => w,
            None => {
                crate::log_line(&format!("ATTENTION : message d'arrivée illisible, ignoré : {}", path.display()));
                Self::default()
            }
        }
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        store::write_atomic(path, &(serde_json::to_string_pretty(self).expect("sérialisation") + "\n"))
    }

    pub(crate) fn control(&self) -> Control {
        Control::Welcome { popup: self.popup, text: self.text.clone() }
    }
}

impl Server {
    pub(crate) async fn set_welcome(&mut self, actor: u32, popup: bool, text: &str) {
        let Some((nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::EDIT_WELCOME) {
            self.notice(actor, "Tu n'as pas la permission de modifier le message d'arrivée.").await;
            return;
        }
        let Some(text) = sanitize_welcome(text) else {
            self.notice(actor, "Message d'arrivée refusé : trop long, ou caractères non autorisés.").await;
            return;
        };
        self.welcome = Welcome { text, popup };
        // Le contenu n'est pas journalisé, comme le chat.
        crate::log_line(&format!("{nick} {} le message d'arrivée", if self.welcome.text.is_empty() { "retire" } else { "modifie" }));
        if let Some(Err(e)) = self.cfg.welcome_path.as_deref().map(|p| self.welcome.save(p)) {
            crate::log_line(&format!("ATTENTION : message d'arrivée non enregistré sur disque : {e}"));
            self.notice(actor, "Message d'arrivée modifié, mais il n'a pas pu être enregistré sur le disque du serveur : l'ancien reviendra au prochain redémarrage.").await;
        }
        // Les personnes déjà là ne le revoient pas : il ne sert qu'à garder les éditeurs à jour.
        let ctl = self.welcome.control();
        self.broadcast_to_admins(perm::EDIT_WELCOME, &ctl).await;
    }
}
