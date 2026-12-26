//! Registre persistant des identités (rôles, pseudo imposé, bannissement) et des clés de privilège.
//!
//! Tout est écrit de façon atomique (fichier temporaire puis renommage). Sans chemin, le registre reste en
//! mémoire (tests).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

// ====================================================================== identités

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BanRecord {
    pub reason: String,
    /// Pseudo de celui qui a banni.
    pub by: String,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct IdentityRecord {
    /// Dernier pseudo demandé par l'utilisateur lui-même.
    #[serde(default)]
    pub nick: String,
    /// Pseudo imposé par un administrateur (prioritaire).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forced_nick: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ban: Option<BanRecord>,
    #[serde(default)]
    pub first_seen: u64,
    #[serde(default)]
    pub last_seen: u64,
}

impl IdentityRecord {
    /// Pseudo à utiliser : celui imposé, sinon celui que l'utilisateur demande.
    pub fn effective_nick(&self) -> &str {
        self.forced_nick.as_deref().unwrap_or(&self.nick)
    }
}

#[derive(Serialize, Deserialize)]
struct IdentitiesFile {
    version: u32,
    identities: BTreeMap<String, IdentityRecord>,
}

pub struct IdentityStore {
    path: Option<PathBuf>,
    map: BTreeMap<String, IdentityRecord>,
    /// Date et taille du fichier tel qu'on l'a lu ou écrit en dernier : tout autre état est une modification faite à la main.
    stamp: Option<(SystemTime, u64)>,
}

fn file_stamp(path: &Path) -> Option<(SystemTime, u64)> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())))
}

fn parse_identities(path: &Path, text: &str) -> io::Result<BTreeMap<String, IdentityRecord>> {
    serde_json::from_str::<IdentitiesFile>(text)
        .map(|f| f.identities)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{} : JSON invalide : {e}", path.display())))
}

impl IdentityStore {
    pub fn in_memory() -> Self {
        Self { path: None, map: BTreeMap::new(), stamp: None }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let map = match fs::read_to_string(path) {
            Ok(t) => parse_identities(path, &t)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e),
        };
        Ok(Self { path: Some(path.to_path_buf()), map, stamp: file_stamp(path) })
    }

    /// Le fichier a-t-il été modifié à la main depuis la dernière lecture ou écriture ? Si oui, il est relu : c'est lui qui fait foi
    /// (un rôle retiré ou ajouté dans le JSON est pris en compte sans relancer le serveur). Renvoie `Ok(true)` quand le contenu a été
    /// relu. Un fichier illisible (JSON en cours d'édition) laisse la mémoire intacte et renvoie l'erreur, une seule fois par état du fichier.
    pub fn refresh(&mut self) -> io::Result<bool> {
        let Some(path) = self.path.clone() else { return Ok(false) };
        let now = file_stamp(&path);
        if now == self.stamp {
            return Ok(false);
        }
        self.stamp = now; // même en cas d'erreur : on ne se plaint qu'une fois, et on réessaie dès que le fichier change encore
        let map = match fs::read_to_string(&path) {
            Ok(t) => parse_identities(&path, &t)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e),
        };
        let changed = map != self.map;
        self.map = map;
        Ok(changed)
    }

    pub fn get(&self, public: &[u8; 32]) -> Option<&IdentityRecord> {
        self.map.get(&hex(public))
    }

    /// Enregistrement de cette identité, créé au besoin.
    pub fn entry(&mut self, public: &[u8; 32]) -> &mut IdentityRecord {
        self.map.entry(hex(public)).or_insert_with(|| IdentityRecord { first_seen: unix_now(), ..IdentityRecord::default() })
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Identités bannies (clé publique, enregistrement).
    pub fn banned(&self) -> Vec<([u8; 32], &IdentityRecord)> {
        self.map
            .iter()
            .filter(|(_, r)| r.ban.is_some())
            .filter_map(|(k, r)| {
                let mut key = [0u8; 32];
                if k.len() != 64 {
                    return None;
                }
                for (i, b) in key.iter_mut().enumerate() {
                    *b = u8::from_str_radix(&k[2 * i..2 * i + 2], 16).ok()?;
                }
                Some((key, r))
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Une identité appartient-elle à ce groupe ?
    pub fn any_in_group(&self, group: &str) -> bool {
        self.map.values().any(|r| r.groups.iter().any(|g| g == group))
    }

    /// Retire un rôle supprimé de toutes les identités ; renvoie le nombre d'identités modifiées.
    pub fn remove_group(&mut self, group: &str) -> usize {
        let mut n = 0;
        for r in self.map.values_mut() {
            let before = r.groups.len();
            r.groups.retain(|g| g != group);
            n += usize::from(r.groups.len() != before);
        }
        n
    }

    pub fn touch(&mut self, public: &[u8; 32]) {
        self.entry(public).last_seen = unix_now();
    }

    /// Enregistre, puis retient l'état du fichier pour ne pas prendre notre propre écriture pour une modification manuelle.
    pub fn save(&mut self) -> io::Result<()> {
        let Some(path) = self.path.clone() else { return Ok(()) };
        let f = IdentitiesFile { version: 1, identities: self.map.clone() };
        write_atomic(&path, &(serde_json::to_string_pretty(&f).expect("sérialisation") + "\n"))?;
        self.stamp = file_stamp(&path);
        Ok(())
    }
}

pub fn now() -> u64 {
    unix_now()
}

// ====================================================================== clés de privilège

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct TokenEntry {
    /// SHA-256 de la clé (la clé elle-même n'est jamais stockée).
    hash: String,
    group: String,
    created: u64,
}

#[derive(Serialize, Deserialize)]
struct TokensFile {
    version: u32,
    tokens: Vec<TokenEntry>,
}

pub struct TokenStore {
    path: Option<PathBuf>,
    entries: Vec<TokenEntry>,
}

const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Majuscules, sans espaces ni tirets superflus : « ovx-abcd… » et « OVXABCD… » désignent la même clé.
fn normalize(token: &str) -> String {
    token.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase()
}

fn hash_token(token: &str) -> String {
    hex(&Sha256::digest(normalize(token).as_bytes()))
}

impl TokenStore {
    pub fn in_memory() -> Self {
        Self { path: None, entries: Vec::new() }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut s = Self { path: Some(path.to_path_buf()), entries: Vec::new() };
        s.reload()?;
        Ok(s)
    }

    /// Relit le fichier : une clé créée par `riftcom-server token …` pendant que le serveur tourne est ainsi prise en compte.
    pub fn reload(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        self.entries = match fs::read_to_string(path) {
            Ok(t) => serde_json::from_str::<TokensFile>(&t)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{} : JSON invalide : {e}", path.display())))?
                .tokens,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        Ok(())
    }

    fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let f = TokensFile { version: 1, tokens: self.entries.clone() };
        write_atomic(path, &(serde_json::to_string_pretty(&f).expect("sérialisation") + "\n"))
    }

    /// Crée une clé à usage unique donnant `group` ; renvoie la clé en clair (à transmettre à la personne).
    pub fn create(&mut self, group: &str) -> io::Result<String> {
        let _ = self.reload();
        let mut raw = [0u8; 20];
        getrandom::getrandom(&mut raw).map_err(|e| io::Error::other(e.to_string()))?;
        let chars: Vec<char> = raw.iter().map(|b| ALPHABET[(*b & 31) as usize] as char).collect();
        let token = format!(
            "RFC-{}-{}-{}-{}",
            chars[0..4].iter().collect::<String>(),
            chars[4..8].iter().collect::<String>(),
            chars[8..12].iter().collect::<String>(),
            chars[12..16].iter().collect::<String>()
        );
        // 16 caractères de 5 bits = 80 bits : hors de portée d'une attaque par essais.
        self.entries.push(TokenEntry { hash: hash_token(&token), group: group.to_string(), created: unix_now() });
        self.save()?;
        Ok(token)
    }

    /// Consomme la clé : renvoie le groupe qu'elle donne, et la rend inutilisable.
    pub fn redeem(&mut self, token: &str) -> Option<String> {
        let _ = self.reload();
        let wanted = hash_token(token);
        let pos = self.entries.iter().position(|e| e.hash.as_bytes().ct_eq(wanted.as_bytes()).into())?;
        let entry = self.entries.remove(pos);
        let _ = self.save();
        Some(entry.group)
    }

    pub fn has_unused_for(&mut self, group: &str) -> bool {
        let _ = self.reload();
        self.entries.iter().any(|e| e.group == group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("riftcom-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_hand_edit_of_the_identities_file_is_picked_up_but_not_our_own_writes() {
        let dir = temp("refresh");
        let path = dir.join("ids.json");
        let key = [7u8; 32];
        let mut st = IdentityStore::load(&path).unwrap();
        st.entry(&key).groups = vec!["admin".into()];
        st.save().unwrap();
        assert!(!st.refresh().unwrap(), "notre propre écriture n'est pas une modification manuelle");
        // Retirer le rôle dans le fichier : relu, et le contenu fait foi.
        let text = fs::read_to_string(&path).unwrap().replace("\"admin\"", "\"commissaire\"");
        fs::write(&path, text).unwrap();
        assert!(st.refresh().unwrap());
        assert_eq!(st.get(&key).unwrap().groups, vec!["commissaire".to_string()]);
        assert!(!st.refresh().unwrap(), "rien de neuf la seconde fois");
        // JSON cassé (en cours d'édition) : la mémoire reste intacte, l'erreur n'est signalée qu'une fois.
        fs::write(&path, "{ pas du json").unwrap();
        assert!(st.refresh().is_err());
        assert!(!st.refresh().unwrap());
        assert_eq!(st.get(&key).unwrap().groups, vec!["commissaire".to_string()]);
        // Fichier corrigé : relu.
        fs::write(&path, "{\"version\":1,\"identities\":{}}").unwrap();
        assert!(st.refresh().unwrap() && st.get(&key).is_none());
    }

    #[test]
    fn identities_persist_roundtrip() {
        let dir = temp("ident");
        let path = dir.join("identities.json");
        let key = [7u8; 32];
        let mut s = IdentityStore::load(&path).unwrap();
        assert!(s.is_empty() && s.get(&key).is_none());
        {
            let r = s.entry(&key);
            r.nick = "Zoé".into();
            r.groups = vec!["admin".into()];
            r.forced_nick = Some("Pilote 7".into());
            r.ban = Some(BanRecord { reason: "test".into(), by: "root".into(), at: 5 });
        }
        s.save().unwrap();
        let again = IdentityStore::load(&path).unwrap();
        let r = again.get(&key).unwrap();
        assert_eq!((r.nick.as_str(), r.effective_nick(), r.groups.clone()), ("Zoé", "Pilote 7", vec!["admin".to_string()]));
        assert_eq!(r.ban.as_ref().unwrap().reason, "test");
        assert!(r.first_seen > 0);
        assert!(again.any_in_group("admin") && !again.any_in_group("commissaire"));
        // Fichier corrompu : erreur claire (le serveur ne démarre pas plutôt que d'oublier les bans).
        fs::write(&path, "{ pas du json").unwrap();
        assert!(IdentityStore::load(&path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_are_single_use_and_never_stored_in_clear() {
        let dir = temp("tok");
        let path = dir.join("tokens.json");
        let mut t = TokenStore::load(&path).unwrap();
        let token = t.create("admin").unwrap();
        assert!(token.starts_with("RFC-") && token.len() == 4 + 16 + 3);
        assert!(!fs::read_to_string(&path).unwrap().contains(&token[4..]), "jamais en clair dans le fichier");
        assert!(t.has_unused_for("admin") && !t.has_unused_for("commissaire"));
        assert_eq!(t.redeem("RFC-FAUX-FAUX-FAUX-FAUX"), None);
        // Casse et séparateurs sans importance.
        let sloppy = token.to_lowercase().replace('-', " ");
        assert_eq!(t.redeem(&sloppy), Some("admin".to_string()));
        assert_eq!(t.redeem(&token), None, "usage unique");
        assert!(!t.has_unused_for("admin"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_token_created_by_another_process_is_picked_up() {
        let dir = temp("tok2");
        let path = dir.join("tokens.json");
        let mut server = TokenStore::load(&path).unwrap();
        let mut cli = TokenStore::load(&path).unwrap();
        let token = cli.create("commissaire").unwrap(); // « riftcom-server token commissaire » pendant que le serveur tourne
        assert_eq!(server.redeem(&token), Some("commissaire".to_string()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_are_distinct() {
        let mut t = TokenStore::in_memory();
        let a = t.create("admin").unwrap();
        let b = t.create("admin").unwrap();
        assert_ne!(a, b);
    }
}
