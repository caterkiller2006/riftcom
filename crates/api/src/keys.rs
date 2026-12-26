//! Clés d'API : le service ne garde que leur empreinte SHA-256 (comme les clés de privilège, une clé perdue ne se relit pas).

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PREFIX: &str = "RFA-";
/// Rôle d'une clé qui n'en précise pas (créé par défaut par le serveur).
pub const DEFAULT_ROLE: &str = "api";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    /// SHA-256 de la clé, en hexadécimal.
    sha256: String,
    /// Rôle du serveur que cette clé exerce (absent dans les anciens fichiers : « api »).
    #[serde(default)]
    role: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    keys: Vec<Entry>,
}

/// Ensemble des clés d'API autorisées.
#[derive(Debug, Default)]
pub struct KeyStore {
    entries: Vec<(String, [u8; 32], String)>,
}

/// Pseudo que la clé porte sur le serveur (son nom, tronqué à la limite des pseudos).
pub fn nick_of(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > riftcom_protocol::MAX_NICK {
            break;
        }
        out.push(c);
    }
    if out.trim().is_empty() { "api".into() } else { out.trim().to_string() }
}

/// Nom du fichier d'identité d'une clé : lisible et unique, sans caractère que Windows refuserait.
pub fn identity_file_name(name: &str) -> String {
    let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).take(24).collect();
    let h = Sha256::digest(name.as_bytes());
    format!("riftcom_api_{slug}_{}.key", to_hex(&h[..3]))
}

fn hash(key: &str) -> [u8; 32] {
    Sha256::digest(key.trim().as_bytes()).into()
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Fabrique une clé aléatoire (192 bits) : `RFA-XXXXXXXX-XXXXXXXX-…`.
pub fn generate() -> String {
    let mut b = [0u8; 24];
    getrandom::getrandom(&mut b).expect("générateur aléatoire du système");
    let hex = to_hex(&b).to_uppercase();
    let groups: Vec<&str> = (0..6).map(|i| &hex[i * 8..i * 8 + 8]).collect();
    format!("{PREFIX}{}", groups.join("-"))
}

impl KeyStore {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|(n, _, _)| n.as_str()).collect()
    }

    /// (nom, rôle) de chaque clé.
    pub fn list(&self) -> Vec<(&str, &str)> {
        self.entries.iter().map(|(n, _, r)| (n.as_str(), r.as_str())).collect()
    }

    pub fn load(path: &Path) -> io::Result<KeyStore> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(KeyStore::default()),
            Err(e) => return Err(e),
        };
        let file: File = serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{} : {e}", path.display())))?;
        let mut entries = Vec::new();
        for k in file.keys {
            let h = from_hex(&k.sha256).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("{} : empreinte invalide pour « {} »", path.display(), k.name)))?;
            let role = if k.role.trim().is_empty() { DEFAULT_ROLE.to_string() } else { k.role.trim().to_string() };
            entries.push((k.name, h, role));
        }
        Ok(KeyStore { entries })
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let file = File { keys: self.entries.iter().map(|(n, h, r)| Entry { name: n.clone(), sha256: to_hex(h), role: r.clone() }).collect() };
        let text = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    /// Ajoute une clé pour `name` (nom unique) qui exercera `role` ; refuse un nom déjà pris.
    pub fn add(&mut self, name: &str, key: &str, role: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.len() > 40 || name.chars().any(|c| c.is_control()) {
            return Err("nom invalide (1 à 40 caractères)".into());
        }
        let role = role.trim();
        let role = if role.is_empty() { DEFAULT_ROLE } else { role };
        if role.len() > riftcom_protocol::MAX_GROUP_NAME || role.chars().any(|c| c.is_control()) {
            return Err("rôle invalide".into());
        }
        if self.entries.iter().any(|(n, _, _)| n == name) {
            return Err(format!("une clé nommée « {name} » existe déjà"));
        }
        self.entries.push((name.to_string(), hash(key), role.to_string()));
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(n, _, _)| n != name);
        self.entries.len() != before
    }

    /// Nom de la clé si `candidate` est valide. Parcourt toutes les entrées, sans s'arrêter à la première.
    pub fn verify(&self, candidate: &str) -> Option<&str> {
        let h = hash(candidate);
        let mut found = None;
        for (name, stored, _) in &self.entries {
            let diff = stored.iter().zip(h.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b));
            if diff == 0 {
                found = Some(name.as_str());
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_random_hashed_on_disk_and_verified() {
        let (a, b) = (generate(), generate());
        assert_ne!(a, b);
        assert!(a.starts_with("RFA-") && a.len() == 4 + 6 * 8 + 5, "{a}");
        let mut ks = KeyStore::default();
        ks.add("automate", &a, "").unwrap();
        assert!(ks.add("automate", &b, "").is_err(), "nom déjà pris");
        assert!(ks.add("", &b, "").is_err());
        assert_eq!(ks.list(), vec![("automate", "api")], "rôle par défaut");
        ks.add("sms", &b, "api_sms").unwrap();
        assert_eq!(ks.verify(&b), Some("sms"));
        assert!(ks.remove("sms"));
        assert_eq!(ks.verify(&a), Some("automate"));
        assert_eq!(ks.verify(&format!("  {a}\n")), Some("automate"), "espaces ignorés");
        assert_eq!(ks.verify(&b), None);
        assert_eq!(ks.verify(""), None);
        let dir = std::env::temp_dir().join(format!("riftcom-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("keys.json");
        ks.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(&a) && text.contains("automate"), "jamais la clé en clair");
        let back = KeyStore::load(&path).unwrap();
        assert_eq!(back.verify(&a), Some("automate"));
        // ancien fichier sans rôle : « api »
        std::fs::write(&path, format!("{{\"keys\":[{{\"name\":\"vieux\",\"sha256\":\"{}\"}}]}}", to_hex(&hash(&a)))).unwrap();
        assert_eq!(KeyStore::load(&path).unwrap().list(), vec![("vieux", "api")]);
        assert!(KeyStore::load(&dir.join("absent.json")).unwrap().is_empty());
        std::fs::write(&path, "{pas du json").unwrap();
        assert!(KeyStore::load(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nick_and_identity_file_follow_the_key_name() {
        assert_eq!(nick_of("api_sms"), "api_sms");
        assert!(nick_of(&"é".repeat(40)).len() <= riftcom_protocol::MAX_NICK);
        let f = identity_file_name("SMS / prod ?");
        assert!(f.starts_with("riftcom_api_sms___prod___") && f.ends_with(".key") && !f.contains('/'), "{f}");
        assert_ne!(identity_file_name("a b"), identity_file_name("a_b"), "deux noms proches ne partagent pas une identité");
    }
}
