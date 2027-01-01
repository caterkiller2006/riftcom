//! Mots de passe de serveurs que l'utilisateur choisit de retenir (Server Hub).
//!
//! Ils ne vont jamais dans le fichier de réglages : ils sont confiés au coffre de mots de passe du système
//! (chiffré pour la session de l'utilisateur). Sans coffre (autre système), l'enregistrement échoue avec un message clair.
//!
//! Rien n'échoue en silence : l'enregistrement est relu aussitôt (un coffre qui accepte l'écriture sans rien conserver est
//! signalé), et la lecture distingue « rien d'enregistré » d'« impossible de lire le coffre » pour que l'interface puisse
//! l'expliquer au lieu de se connecter avec un mot de passe vide.

const SERVICE: &str = "Riftcom";
/// Nom du coffre du temps d'OpenVox : un mot de passe retenu à l'époque est repris (puis retiré de l'ancien nom) à la première lecture.
const LEGACY_SERVICE: &str = "OpenVox";

/// Un coffre d'identifiants (celui de Windows en vrai, une table en mémoire dans les tests).
pub trait Vault {
    fn set(&self, service: &str, key: &str, secret: &str) -> Result<(), String>;
    /// `Ok(None)` : rien d'enregistré. `Err` : le coffre n'a pas pu être lu.
    fn get(&self, service: &str, key: &str) -> Result<Option<String>, String>;
    fn delete(&self, service: &str, key: &str);
}

/// Le coffre du système (Gestionnaire d'identifiants de Windows).
pub struct SystemVault;

impl Vault for SystemVault {
    fn set(&self, service: &str, key: &str, secret: &str) -> Result<(), String> {
        keyring::Entry::new(service, key).and_then(|e| e.set_password(secret)).map_err(|e| e.to_string())
    }
    fn get(&self, service: &str, key: &str) -> Result<Option<String>, String> {
        match keyring::Entry::new(service, key).and_then(|e| e.get_password()) {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn delete(&self, service: &str, key: &str) {
        if let Ok(e) = keyring::Entry::new(service, key) {
            let _ = e.delete_credential();
        }
    }
}

fn key_of(address: &str) -> String {
    address.trim().to_lowercase()
}

/// Retient le mot de passe de ce serveur (écrase l'ancien) et vérifie qu'il a bien été conservé.
pub fn save_in(v: &dyn Vault, address: &str, password: &str) -> Result<(), String> {
    let key = key_of(address);
    v.set(SERVICE, &key, password).map_err(|e| format!("Impossible d'enregistrer le mot de passe dans le coffre de mots de passe du système : {e}"))?;
    match v.get(SERVICE, &key) {
        Ok(Some(back)) if back == password => Ok(()),
        Ok(_) => Err("Le coffre de mots de passe du système a accepté le mot de passe mais ne l'a pas conservé : il ne pourra pas être retrouvé au prochain lancement.".to_string()),
        Err(e) => Err(format!("Mot de passe enregistré, mais impossible de le relire dans le coffre de mots de passe du système : {e}")),
    }
}

/// Mot de passe retenu pour ce serveur : `Ok(None)` s'il n'y en a pas, `Err` si le coffre est illisible.
pub fn load_in(v: &dyn Vault, address: &str) -> Result<Option<String>, String> {
    let key = key_of(address);
    if let Some(p) = v.get(SERVICE, &key).map_err(|e| format!("Impossible de lire le coffre de mots de passe du système : {e}"))? {
        return Ok(Some(p));
    }
    // Ancien nom (OpenVox) : un échec de lecture ici ne doit pas masquer l'absence de mot de passe.
    let Ok(Some(pw)) = v.get(LEGACY_SERVICE, &key) else { return Ok(None) };
    if v.set(SERVICE, &key, &pw).is_ok() {
        v.delete(LEGACY_SERVICE, &key); // déplacé : plus rien sous l'ancien nom
    }
    Ok(Some(pw))
}

/// Oublie le mot de passe de ce serveur (sans erreur s'il n'y en avait pas), y compris la copie d'OpenVox qui sinon ressusciterait.
pub fn forget_in(v: &dyn Vault, address: &str) {
    let key = key_of(address);
    v.delete(SERVICE, &key);
    v.delete(LEGACY_SERVICE, &key);
}

pub fn save(address: &str, password: &str) -> Result<(), String> {
    save_in(&SystemVault, address, password)
}

pub fn load(address: &str) -> Result<Option<String>, String> {
    load_in(&SystemVault, address)
}

pub fn forget(address: &str) {
    forget_in(&SystemVault, address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Mem {
        data: RefCell<HashMap<(String, String), String>>,
        /// Coffre qui accepte tout sans rien garder.
        forgetful: bool,
        /// Coffre illisible.
        broken_read: bool,
    }
    impl Vault for Mem {
        fn set(&self, s: &str, k: &str, p: &str) -> Result<(), String> {
            if !self.forgetful {
                self.data.borrow_mut().insert((s.into(), k.into()), p.into());
            }
            Ok(())
        }
        fn get(&self, s: &str, k: &str) -> Result<Option<String>, String> {
            if self.broken_read {
                return Err("accès refusé".into());
            }
            Ok(self.data.borrow().get(&(s.to_string(), k.to_string())).cloned())
        }
        fn delete(&self, s: &str, k: &str) {
            self.data.borrow_mut().remove(&(s.to_string(), k.to_string()));
        }
    }

    #[test]
    fn saved_password_is_found_again_whatever_the_case_or_spaces_of_the_address() {
        let v = Mem::default();
        save_in(&v, " Ffsca.Example.org:9999 ", "s3cret é").unwrap();
        assert_eq!(load_in(&v, "ffsca.example.org:9999").unwrap().as_deref(), Some("s3cret é"));
        assert_eq!(load_in(&v, "autre:9999").unwrap(), None, "pas d'entrée : Ok(None), pas une erreur");
    }

    #[test]
    fn a_vault_that_keeps_nothing_is_reported_instead_of_failing_silently() {
        let v = Mem { forgetful: true, ..Mem::default() };
        let e = save_in(&v, "a:1", "x").unwrap_err();
        assert!(e.contains("pas conservé"), "{e}");
    }

    #[test]
    fn an_unreadable_vault_is_an_error_not_an_empty_password() {
        let v = Mem { broken_read: true, ..Mem::default() };
        assert!(load_in(&v, "a:1").unwrap_err().contains("accès refusé"));
        assert!(save_in(&v, "a:1", "x").unwrap_err().contains("relire"));
    }

    #[test]
    fn an_openvox_password_is_moved_then_forgetting_removes_every_copy() {
        let v = Mem::default();
        v.set(LEGACY_SERVICE, "a:1", "vieux").unwrap();
        assert_eq!(load_in(&v, "a:1").unwrap().as_deref(), Some("vieux"));
        assert_eq!(v.get(LEGACY_SERVICE, "a:1").unwrap(), None, "retiré de l'ancien nom");
        assert_eq!(v.get(SERVICE, "a:1").unwrap().as_deref(), Some("vieux"));
        v.set(LEGACY_SERVICE, "a:1", "vieux").unwrap();
        forget_in(&v, "a:1");
        assert_eq!(load_in(&v, "a:1").unwrap(), None);
    }
}
