//! Identité d'un utilisateur : une paire de clés Ed25519 créée sur son ordinateur.
//!
//! La clé publique (32 octets) est son identité sur les serveurs : c'est à elle que sont attachés ses rôles,
//! son pseudo imposé ou son bannissement. La clé secrète ne quitte jamais l'ordinateur ; à chaque connexion,
//! le client prouve qu'il la possède en signant l'empreinte de la poignée de main de CETTE session (une
//! signature interceptée ne sert donc à rien pour une autre connexion).

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

// Libellé cryptographique hérité du nom d'origine du projet (OpenVox) : NE JAMAIS LE CHANGER, il fixe les
// identifiants des personnes et des serveurs ; le modifier invaliderait toutes les identités existantes.
const LABEL: &[u8] = b"OpenVox identity v1";

pub struct Identity {
    key: SigningKey,
}

fn message(transcript: &[u8; 32]) -> Vec<u8> {
    let mut m = Vec::with_capacity(LABEL.len() + 32);
    m.extend_from_slice(LABEL);
    m.extend_from_slice(transcript);
    m
}

impl Identity {
    pub fn generate() -> Self {
        let mut b = [0u8; 32];
        getrandom::getrandom(&mut b).expect("générateur aléatoire du système indisponible");
        Self::from_bytes(b)
    }

    pub fn from_bytes(secret: [u8; 32]) -> Self {
        Self { key: SigningKey::from_bytes(&secret) }
    }

    /// Clé secrète : à conserver dans un fichier privé, jamais à afficher.
    pub fn secret_bytes(&self) -> [u8; 32] {
        self.key.to_bytes()
    }

    pub fn public(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    pub fn sign_join(&self, transcript: &[u8; 32]) -> [u8; 64] {
        self.key.sign(&message(transcript)).to_bytes()
    }
}

/// Vérifie qu'un client possède bien la clé secrète de `public`, pour la session de ce `transcript`.
pub fn verify_join(public: &[u8; 32], transcript: &[u8; 32], signature: &[u8; 64]) -> bool {
    let Ok(vk) = VerifyingKey::from_bytes(public) else { return false };
    vk.verify_strict(&message(transcript), &Signature::from_bytes(signature)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_proves_possession_for_one_session_only() {
        let id = Identity::generate();
        let (t1, t2) = ([1u8; 32], [2u8; 32]);
        let sig = id.sign_join(&t1);
        assert!(verify_join(&id.public(), &t1, &sig));
        assert!(!verify_join(&id.public(), &t2, &sig), "signature rejouée sur une autre session");
        let other = Identity::generate();
        assert!(!verify_join(&other.public(), &t1, &sig), "mauvaise clé publique");
        let mut bad = sig;
        bad[10] ^= 1;
        assert!(!verify_join(&id.public(), &t1, &bad), "signature altérée");
        assert!(!verify_join(&[0u8; 32], &t1, &sig), "clé publique invalide");
    }

    #[test]
    fn the_same_secret_gives_the_same_identity() {
        let a = Identity::from_bytes([7; 32]);
        assert_eq!(a.public(), Identity::from_bytes(a.secret_bytes()).public());
        assert_ne!(a.public(), Identity::from_bytes([8; 32]).public());
    }
}
