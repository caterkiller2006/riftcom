//! Salons du serveur, lus dans un fichier JSON créé avec des valeurs par défaut au premier lancement.
//!
//! ```json
//! {
//!   "version": 1,
//!   "default_channel": 1,
//!   "channels": [
//!     { "id": 1, "name": "Lobby" },
//!     { "id": 3, "name": "Jeux", "bitrate_kbps": 96, "children": [
//!         { "id": 4, "name": "Équipe A", "max_users": 5 }
//!     ]},
//!     { "id": 7, "name": "Staff", "access": { "password": "secret" } },
//!     { "id": 8, "name": "Direction de course", "access": { "groups": ["directeur", "commissaire"] } }
//!   ]
//! }
//! ```
//!
//! - les sous-salons sont imbriqués dans `children` ;
//! - `max_users` : 0 ou absent = illimité ; `bitrate_kbps` : 64 par défaut ;
//! - `default_channel` : salon d'arrivée (le premier salon du fichier si absent) ; il ne peut pas être protégé ;
//! - `access` regroupe les protections du salon : `password` (mot de passe) et/ou `groups` (liste de rôles autorisés,
//!   définis dans `riftcom_groups.json`). Un rôle qui a la permission `bypass_channel_access` entre partout.
//!   Tout champ inconnu est refusé, pour signaler les fautes de frappe.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use riftcom_protocol::{ChannelInfo, Secret, MAX_CHANNEL_NAME, MAX_GROUP_NAME, MAX_PASSWORD, NO_PARENT};
use serde::{Deserialize, Serialize};

const FORMAT_VERSION: u32 = 1;
pub const MAX_DEPTH: usize = 8;
pub const DEFAULT_BITRATE: u16 = 64;
pub const BITRATE_RANGE: std::ops::RangeInclusive<u16> = 8..=512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSpec {
    pub id: u32,
    pub parent: Option<u32>,
    pub max_users: u16,
    pub bitrate_kbps: u16,
    pub name: String,
    /// Mot de passe d'accès au salon (jamais affiché dans les journaux ni envoyé aux clients).
    pub password: Option<Secret>,
    /// Si non vide : réservé aux membres d'au moins un de ces groupes.
    pub allowed_groups: Vec<String>,
}

impl ChannelSpec {
    pub fn info(&self) -> ChannelInfo {
        ChannelInfo {
            id: self.id,
            parent: self.parent.unwrap_or(NO_PARENT),
            name: self.name.clone(),
            max_users: self.max_users,
            bitrate_kbps: self.bitrate_kbps,
            has_password: self.password.is_some(),
            restricted: !self.allowed_groups.is_empty(),
            position: 0, is_default: false, // le serveur le renseigne d'après l'ordre de ses salons
        }
    }
}

/// Contenu complet du fichier des salons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelsConfig {
    /// À plat, parents avant enfants, dans l'ordre du fichier.
    pub channels: Vec<ChannelSpec>,
    pub default_channel: u32,
    /// Prochain numéro attribué à un salon créé. Ne revient jamais en arrière, même après une suppression : un numéro
    /// retiré n'est pas réutilisé (les profils de chuchotement retiennent les salons par numéro).
    pub next_id: u32,
}

// ------------------------------------------------------------------ format du fichier

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRoot {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_channel: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_id: Option<u32>,
    channels: Vec<FileChannel>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileChannel {
    id: u32,
    name: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    max_users: u16,
    #[serde(default = "default_bitrate", skip_serializing_if = "is_default_bitrate")]
    bitrate_kbps: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    access: Option<FileAccess>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<FileChannel>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileAccess {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<String>,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}
fn default_bitrate() -> u16 {
    DEFAULT_BITRATE
}
fn is_default_bitrate(v: &u16) -> bool {
    *v == DEFAULT_BITRATE
}

// ------------------------------------------------------------------ lecture

pub fn parse(text: &str) -> Result<ChannelsConfig, String> {
    let root: FileRoot = serde_json::from_str(text).map_err(|e| format!("JSON invalide : {e}"))?;
    if root.version != FORMAT_VERSION {
        return Err(format!("version {} non gérée (version attendue : {FORMAT_VERSION})", root.version));
    }
    if root.channels.is_empty() {
        return Err("il faut au moins un salon".into());
    }
    let mut flat = Vec::new();
    let mut seen = HashSet::new();
    for ch in &root.channels {
        flatten(ch, None, 1, &mut flat, &mut seen)?;
    }
    let default_channel = root.default_channel.unwrap_or(flat[0].id);
    match flat.iter().find(|c| c.id == default_channel) {
        None => return Err(format!("default_channel : le salon {default_channel} n'existe pas")),
        Some(c) if c.password.is_some() => {
            return Err(format!("default_channel : le salon {default_channel} (« {} ») ne peut pas être protégé", c.name));
        }
        Some(_) => {}
    }
    let floor = flat.iter().map(|c| c.id).max().unwrap_or(0).saturating_add(1);
    let next_id = root.next_id.unwrap_or(0).max(floor);
    Ok(ChannelsConfig { channels: flat, default_channel, next_id })
}

fn flatten(ch: &FileChannel, parent: Option<u32>, depth: usize, out: &mut Vec<ChannelSpec>, seen: &mut HashSet<u32>) -> Result<(), String> {
    let at = |m: &str| format!("salon {} (« {} ») : {m}", ch.id, ch.name);
    if depth > MAX_DEPTH {
        return Err(at(&format!("imbrication trop profonde (maximum {MAX_DEPTH} niveaux)")));
    }
    if !seen.insert(ch.id) {
        return Err(at("id déjà utilisé"));
    }
    let name = ch.name.trim();
    if name.is_empty() || name.len() > MAX_CHANNEL_NAME || name.chars().any(char::is_control) {
        return Err(at(&format!("nom invalide (vide, plus de {MAX_CHANNEL_NAME} octets ou caractères de contrôle)")));
    }
    if !BITRATE_RANGE.contains(&ch.bitrate_kbps) {
        return Err(at(&format!("bitrate_kbps doit être entre {} et {}", BITRATE_RANGE.start(), BITRATE_RANGE.end())));
    }
    let allowed_groups = ch.access.as_ref().map(|a| a.groups.clone()).unwrap_or_default();
    if let Some(bad) = allowed_groups.iter().find(|g| g.is_empty() || g.len() > MAX_GROUP_NAME) {
        return Err(at(&format!("nom de groupe invalide « {bad} »")));
    }
    let password = match ch.access.as_ref().and_then(|a| a.password.as_ref()) {
        None => None,
        Some(p) if p.is_empty() || p.len() > MAX_PASSWORD => {
            return Err(at(&format!("mot de passe invalide (1 à {MAX_PASSWORD} octets ; retire le champ pour ne pas protéger le salon)")));
        }
        Some(p) => Some(Secret(p.clone())),
    };
    out.push(ChannelSpec { id: ch.id, parent, max_users: ch.max_users, bitrate_kbps: ch.bitrate_kbps, name: name.to_string(), password, allowed_groups });
    for child in &ch.children {
        flatten(child, Some(ch.id), depth + 1, out, seen)?;
    }
    Ok(())
}

impl ChannelsConfig {
    /// Les groupes cités dans `access.groups` doivent exister dans `riftcom_groups.json`.
    pub fn validate_groups(&self, known: &HashSet<String>) -> Result<(), String> {
        for ch in &self.channels {
            if let Some(g) = ch.allowed_groups.iter().find(|g| !known.contains(*g)) {
                return Err(format!("salon {} (« {} ») : le groupe « {g} » n'existe pas dans riftcom_groups.json", ch.id, ch.name));
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ écriture

/// Sérialise la configuration en JSON lisible, sous-salons imbriqués.
pub fn to_json(cfg: &ChannelsConfig) -> String {
    let mut children_of: HashMap<Option<u32>, Vec<&ChannelSpec>> = HashMap::new();
    for c in &cfg.channels {
        children_of.entry(c.parent).or_default().push(c);
    }
    fn build(spec: &ChannelSpec, children_of: &HashMap<Option<u32>, Vec<&ChannelSpec>>) -> FileChannel {
        FileChannel {
            id: spec.id,
            name: spec.name.clone(),
            max_users: spec.max_users,
            bitrate_kbps: spec.bitrate_kbps,
            access: (spec.password.is_some() || !spec.allowed_groups.is_empty())
                .then(|| FileAccess { password: spec.password.as_ref().map(|p| p.0.clone()), groups: spec.allowed_groups.clone() }),
            children: children_of.get(&Some(spec.id)).map(|v| v.iter().map(|c| build(c, children_of)).collect()).unwrap_or_default(),
        }
    }
    let roots = children_of.get(&None).map(|v| v.iter().map(|c| build(c, &children_of)).collect()).unwrap_or_default();
    let root = FileRoot {
        version: FORMAT_VERSION,
        // Écrit seulement s'il diffère du comportement par défaut (premier salon).
        default_channel: (cfg.channels.first().map(|c| c.id) != Some(cfg.default_channel)).then_some(cfg.default_channel),
        // Écrit seulement s'il est plus grand que « dernier numéro + 1 » (c'est-à-dire après une suppression).
        next_id: (cfg.next_id > cfg.channels.iter().map(|c| c.id).max().unwrap_or(0).saturating_add(1)).then_some(cfg.next_id),
        channels: roots,
    };
    serde_json::to_string_pretty(&root).expect("la sérialisation ne peut pas échouer") + "\n"
}

// ------------------------------------------------------------------ import (API / Admin Node)

/// Un salon décrit dans un fichier d'import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportChannel {
    /// Numéro écrit dans le fichier (export d'un serveur) : sert seulement à désigner le salon d'arrivée.
    pub file_id: Option<u32>,
    pub name: String,
    pub max_users: u16,
    pub bitrate_kbps: u16,
    /// Mot de passe à définir (en clair ou déjà haché). `None` : on ne touche pas au mot de passe actuel.
    pub password: Option<Secret>,
    pub groups: Vec<String>,
    /// Ce salon est le salon d'arrivée.
    pub default: bool,
    pub children: Vec<ImportChannel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFile {
    /// Numéro (dans le fichier) du salon d'arrivée, s'il est indiqué.
    pub default_file_id: Option<u32>,
    pub roots: Vec<ImportChannel>,
}

impl ImportFile {
    pub fn count(&self) -> usize {
        fn n(v: &[ImportChannel]) -> usize {
            v.iter().map(|c| 1 + n(&c.children)).sum()
        }
        n(&self.roots)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImpRoot {
    version: u32,
    #[serde(default)]
    default_channel: Option<u32>,
    #[serde(default)]
    #[allow(dead_code)]
    next_id: Option<u32>,
    channels: Vec<ImpChannel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImpChannel {
    #[serde(default)]
    id: Option<u32>,
    name: String,
    #[serde(default)]
    max_users: u16,
    #[serde(default = "default_bitrate")]
    bitrate_kbps: u16,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    access: Option<FileAccess>,
    #[serde(default)]
    children: Vec<ImpChannel>,
}

/// Lit une liste de salons à importer. Même format que `riftcom_channels.json`, avec ces différences : `id` est facultatif
/// (les salons sont reconnus à leur nom, en suivant le chemin Parent → Enfant), `"default": true` désigne le salon
/// d'arrivée, et un salon sans `access.password` garde son mot de passe actuel.
pub fn parse_import(text: &str) -> Result<ImportFile, String> {
    let root: ImpRoot = serde_json::from_str(text).map_err(|e| format!("JSON invalide : {e}"))?;
    if root.version != FORMAT_VERSION {
        return Err(format!("version {} non gérée (version attendue : {FORMAT_VERSION})", root.version));
    }
    if root.channels.is_empty() {
        return Err("il faut au moins un salon".into());
    }
    let mut ids = HashSet::new();
    let mut count = 0usize;
    fn conv(c: &ImpChannel, path: &str, depth: usize, ids: &mut HashSet<u32>, count: &mut usize) -> Result<ImportChannel, String> {
        let name = c.name.trim();
        let here = if path.is_empty() { name.to_string() } else { format!("{path} › {name}") };
        let at = |m: &str| format!("salon « {here} » : {m}");
        if depth > MAX_DEPTH {
            return Err(at(&format!("imbrication trop profonde (maximum {MAX_DEPTH} niveaux)")));
        }
        *count += 1;
        if *count > riftcom_protocol::MAX_CHANNELS {
            return Err(format!("trop de salons (maximum {})", riftcom_protocol::MAX_CHANNELS));
        }
        if let Some(id) = c.id {
            if !ids.insert(id) {
                return Err(at("id déjà utilisé"));
            }
        }
        if name.is_empty() || name.len() > MAX_CHANNEL_NAME || name.chars().any(char::is_control) {
            return Err(at(&format!("nom invalide (vide, plus de {MAX_CHANNEL_NAME} octets ou caractères de contrôle)")));
        }
        if !BITRATE_RANGE.contains(&c.bitrate_kbps) {
            return Err(at(&format!("bitrate_kbps doit être entre {} et {}", BITRATE_RANGE.start(), BITRATE_RANGE.end())));
        }
        let groups = c.access.as_ref().map(|a| a.groups.clone()).unwrap_or_default();
        if let Some(bad) = groups.iter().find(|g| g.is_empty() || g.len() > MAX_GROUP_NAME) {
            return Err(at(&format!("nom de groupe invalide « {bad} »")));
        }
        let password = match c.access.as_ref().and_then(|a| a.password.as_ref()) {
            None => None,
            Some(p) if is_hashed(&Secret(p.clone())) => Some(Secret(p.clone())),
            Some(p) if p.is_empty() || p.len() > MAX_PASSWORD || p.chars().any(char::is_control) => {
                return Err(at(&format!("mot de passe invalide (1 à {MAX_PASSWORD} caractères ; retire le champ pour garder l'actuel)")));
            }
            Some(p) => Some(Secret(p.clone())),
        };
        let children = c.children.iter().map(|k| conv(k, &here, depth + 1, ids, count)).collect::<Result<Vec<_>, _>>()?;
        Ok(ImportChannel { file_id: c.id, name: name.to_string(), max_users: c.max_users, bitrate_kbps: c.bitrate_kbps, password, groups, default: c.default, children })
    }
    let roots = root.channels.iter().map(|c| conv(c, "", 1, &mut ids, &mut count)).collect::<Result<Vec<_>, _>>()?;
    let file = ImportFile { default_file_id: root.default_channel, roots };
    if let Some(d) = file.default_file_id {
        if !ids.contains(&d) {
            return Err(format!("default_channel : aucun salon n'a l'id {d} dans ce fichier"));
        }
    }
    fn defaults(v: &[ImportChannel]) -> usize {
        v.iter().map(|c| c.default as usize + defaults(&c.children)).sum()
    }
    if defaults(&file.roots) + file.default_file_id.is_some() as usize > 1 {
        return Err("un seul salon d'arrivée possible (\"default\": true ou default_channel, pas les deux ni plusieurs)".into());
    }
    Ok(file)
}

/// Liste des salons au format de `riftcom_channels.json`, avec ou sans les mots de passe (hachés).
pub fn to_json_export(cfg: &ChannelsConfig, with_passwords: bool) -> String {
    if with_passwords {
        return to_json(cfg);
    }
    let mut c = cfg.clone();
    for ch in &mut c.channels {
        ch.password = None;
    }
    to_json(&c)
}

// ------------------------------------------------------------------ mots de passe de salon

/// Mot de passe d'un salon tel qu'il est conservé : soit en clair (fichier écrit à la main : toujours accepté), soit haché
/// (`pbkdf2-sha256$itérations$sel$empreinte`), ce que le serveur écrit dès qu'un administrateur modifie les salons.
const PBKDF2_ITERATIONS: u32 = 20_000;
const HASH_PREFIX: &str = "pbkdf2-sha256$";

fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let prf = |data: &[u8]| -> [u8; 32] {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(password).expect("HMAC accepte toute longueur de clé");
        mac.update(data);
        mac.finalize().into_bytes().into()
    };
    let mut first = salt.to_vec();
    first.extend_from_slice(&1u32.to_be_bytes());
    let mut u = prf(&first);
    let mut t = u;
    for _ in 1..iterations {
        u = prf(&u);
        for (a, b) in t.iter_mut().zip(u.iter()) {
            *a ^= b;
        }
    }
    t
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect::<Option<Vec<u8>>>()).flatten()
}

/// Haché salé d'un mot de passe, au format conservé dans `riftcom_channels.json`.
pub fn hash_password(plain: &str) -> Secret {
    let mut salt = [0u8; 16];
    getrandom::getrandom(&mut salt).expect("source d'aléa du système");
    let h = pbkdf2_sha256(plain.as_bytes(), &salt, PBKDF2_ITERATIONS);
    Secret(format!("{HASH_PREFIX}{PBKDF2_ITERATIONS}${}${}", crate::store::hex(&salt), crate::store::hex(&h)))
}

fn parse_hash(stored: &str) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    let rest = stored.strip_prefix(HASH_PREFIX)?;
    let mut it = rest.split('$');
    let iterations: u32 = it.next()?.parse().ok().filter(|n| (1..=1_000_000).contains(n))?;
    let salt = unhex(it.next()?).filter(|s| !s.is_empty())?;
    let hash = unhex(it.next()?).filter(|h| h.len() == 32)?;
    it.next().is_none().then_some((iterations, salt, hash))
}

/// Ce mot de passe est-il déjà sous forme hachée ?
pub fn is_hashed(stored: &Secret) -> bool {
    parse_hash(&stored.0).is_some()
}

/// Compare ce que l'utilisateur a saisi au mot de passe conservé (haché ou en clair), à temps constant.
pub fn verify_password(stored: &Secret, given: &str) -> bool {
    use sha2::{Digest, Sha256};
    use subtle::ConstantTimeEq;
    match parse_hash(&stored.0) {
        Some((iterations, salt, expected)) => pbkdf2_sha256(given.as_bytes(), &salt, iterations).ct_eq(&expected[..]).into(),
        None => Sha256::digest(stored.0.as_bytes()).ct_eq(&Sha256::digest(given.as_bytes())).into(),
    }
}

// ------------------------------------------------------------------ valeurs par défaut et fichier

pub fn default_config() -> ChannelsConfig {
    let ch = |id, parent, max_users, bitrate_kbps, name: &str| ChannelSpec { id, parent, max_users, bitrate_kbps, name: name.into(), password: None, allowed_groups: vec![] };
    ChannelsConfig {
        channels: vec![
            ch(1, None, 0, 64, "Lobby"),
            ch(2, None, 0, 64, "Général"),
            ch(3, None, 0, 96, "Jeux"),
            ch(4, Some(3), 5, 96, "Équipe A"),
            ch(5, Some(3), 5, 96, "Équipe B"),
            ch(6, None, 0, 32, "AFK"),
        ],
        default_channel: 1,
        next_id: 7,
    }
}

pub fn default_channels() -> Vec<ChannelSpec> {
    default_config().channels
}

/// Charge le fichier, ou le crée avec les salons par défaut.
pub fn load_or_create(path: &Path) -> io::Result<ChannelsConfig> {
    match fs::read_to_string(path) {
        Ok(text) => parse(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{} : {e}", path.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let cfg = default_config();
            fs::write(path, to_json(&cfg))?;
            Ok(cfg)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hashed_passwords_verify_and_differ_each_time() {
        let a = hash_password("secret");
        let b = hash_password("secret");
        assert!(is_hashed(&a) && a != b, "sel aléatoire");
        assert!(!a.0.contains("secret"));
        assert!(verify_password(&a, "secret") && verify_password(&b, "secret"));
        assert!(!verify_password(&a, "Secret") && !verify_password(&a, ""));
    }

    #[test]
    fn plain_and_malformed_stored_passwords_are_handled() {
        assert!(verify_password(&Secret("en-clair".into()), "en-clair"));
        assert!(!verify_password(&Secret("en-clair".into()), "autre"));
        assert!(!is_hashed(&Secret("en-clair".into())));
        // Un condensat tronqué ou falsifié ne valide rien.
        let bad = Secret("pbkdf2-sha256$20000$zz$zz".into());
        assert!(!verify_password(&bad, "zz") && !verify_password(&bad, ""));
    }

    use super::*;

    #[test]
    fn defaults_roundtrip_through_json() {
        let cfg = default_config();
        let json = to_json(&cfg);
        assert!(json.contains("\"children\""), "les sous-salons sont imbriqués");
        assert!(!json.contains("default_channel"), "valeur par défaut non écrite");
        assert_eq!(parse(&json).unwrap(), cfg);
    }

    #[test]
    fn nested_tree_and_defaults_are_read() {
        let cfg = parse(
            r#"{ "version": 1, "channels": [
                 { "id": 1, "name": "Lobby" },
                 { "id": 3, "name": "Jeux", "bitrate_kbps": 96, "children": [
                     { "id": 4, "name": "Équipe A", "max_users": 5 } ] } ] }"#,
        )
        .unwrap();
        assert_eq!(cfg.default_channel, 1);
        let lobby = &cfg.channels[0];
        assert_eq!((lobby.max_users, lobby.bitrate_kbps, lobby.parent), (0, 64, None));
        let team = cfg.channels.iter().find(|c| c.id == 4).unwrap();
        assert_eq!((team.parent, team.max_users, team.bitrate_kbps), (Some(3), 5, 64));
        assert_eq!(team.info().parent, 3);
        assert_eq!(lobby.info().parent, NO_PARENT);
    }

    #[test]
    fn password_protection_is_read_written_and_announced_without_the_secret() {
        let json = r#"{ "version": 1, "channels": [
             { "id": 1, "name": "Lobby" },
             { "id": 7, "name": "Staff", "access": { "password": "s3cret" } } ] }"#;
        let cfg = parse(json).unwrap();
        let staff = cfg.channels.iter().find(|c| c.id == 7).unwrap();
        assert_eq!(staff.password, Some(Secret("s3cret".into())));
        assert!(staff.info().has_password);
        assert!(!format!("{staff:?}").contains("s3cret"), "le mot de passe n'apparaît pas dans les Debug");
        assert_eq!(parse(&to_json(&cfg)).unwrap(), cfg, "le mot de passe survit à l'écriture");
    }

    #[test]
    fn role_restricted_channels_are_read_written_validated_and_announced() {
        let json = r#"{ "version": 1, "channels": [
             { "id": 1, "name": "Lobby" },
             { "id": 8, "name": "Direction", "access": { "groups": ["directeur", "commissaire"] } },
             { "id": 9, "name": "Les deux", "access": { "password": "x", "groups": ["admin"] } } ] }"#;
        let cfg = parse(json).unwrap();
        let dir = cfg.channels.iter().find(|c| c.id == 8).unwrap();
        assert_eq!(dir.allowed_groups, vec!["directeur".to_string(), "commissaire".to_string()]);
        assert!(dir.info().restricted && !dir.info().has_password);
        let both = cfg.channels.iter().find(|c| c.id == 9).unwrap().info();
        assert!(both.restricted && both.has_password);
        assert!(!cfg.channels[0].info().restricted);
        assert_eq!(parse(&to_json(&cfg)).unwrap(), cfg);
        // Les groupes cités doivent exister.
        let known: HashSet<String> = ["directeur", "commissaire", "admin"].iter().map(|s| s.to_string()).collect();
        assert!(cfg.validate_groups(&known).is_ok());
        let only_admin: HashSet<String> = ["admin".to_string()].into();
        assert!(cfg.validate_groups(&only_admin).unwrap_err().contains("directeur"));
    }

    #[test]
    fn default_channel_can_be_chosen_but_not_protected() {
        let ok = parse(r#"{ "version": 1, "default_channel": 2, "channels": [ {"id":1,"name":"A"}, {"id":2,"name":"B"} ] }"#).unwrap();
        assert_eq!(ok.default_channel, 2);
        assert_eq!(parse(&to_json(&ok)).unwrap(), ok);
        let e = parse(r#"{ "version": 1, "default_channel": 9, "channels": [ {"id":1,"name":"A"} ] }"#).unwrap_err();
        assert!(e.contains("n'existe pas"), "{e}");
        let e = parse(r#"{ "version": 1, "default_channel": 1, "channels": [ {"id":1,"name":"A","access":{"password":"x"}} ] }"#).unwrap_err();
        assert!(e.contains("protégé"), "{e}");
    }

    #[test]
    fn rejects_bad_files_with_a_useful_message() {
        let bad = |s: &str| parse(s).unwrap_err();
        assert!(bad("").contains("JSON invalide"));
        assert!(bad("{ \"version\": 1, \"channels\": [ { \"id\": 1, \"name\": \"A\", } ] }").contains("line"), "position de l'erreur indiquée");
        assert!(bad(r#"{ "version": 2, "channels": [ {"id":1,"name":"A"} ] }"#).contains("version 2"));
        assert!(bad(r#"{ "version": 1, "channels": [] }"#).contains("au moins un salon"));
        assert!(bad(r#"{ "version": 1, "channels": [ {"id":1,"name":"A"}, {"id":1,"name":"B"} ] }"#).contains("déjà utilisé"));
        assert!(bad(r#"{ "version": 1, "channels": [ {"id":1,"name":" "} ] }"#).contains("nom invalide"));
        assert!(bad(r#"{ "version": 1, "channels": [ {"id":1,"name":"A","bitrate_kbps":1} ] }"#).contains("bitrate_kbps"));
        assert!(bad(r#"{ "version": 1, "channels": [ {"id":1,"name":"A","access":{"password":""}} ] }"#).contains("mot de passe invalide"));
        // Champs inconnus refusés : fautes de frappe.
        assert!(bad(r#"{ "version": 1, "channels": [ {"id":1,"name":"A","max_user":5} ] }"#).contains("max_user"));
        assert!(bad(r#"{ "version": 1, "channels": [ {"id":1,"name":"A","access":{"role":["admin"]}} ] }"#).contains("role"));
    }

    #[test]
    fn nesting_depth_is_limited() {
        let mut json = String::from(r#"{ "id": 99, "name": "feuille" }"#);
        for id in (1..=MAX_DEPTH as u32).rev() {
            json = format!(r#"{{ "id": {id}, "name": "n{id}", "children": [ {json} ] }}"#);
        }
        let e = parse(&format!(r#"{{ "version": 1, "channels": [ {json} ] }}"#)).unwrap_err();
        assert!(e.contains("trop profonde"), "{e}");
    }

    #[test]
    fn name_with_semicolons_and_accents_is_fine() {
        let cfg = parse(r#"{ "version": 1, "channels": [ {"id":1,"name":"Café; “détente”"} ] }"#).unwrap();
        assert_eq!(cfg.channels[0].name, "Café; “détente”");
    }

    #[test]
    fn file_is_created_then_reloaded() {
        let dir = std::env::temp_dir().join(format!("riftcom-chan-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("channels.json");
        let _ = fs::remove_file(&path);
        assert_eq!(load_or_create(&path).unwrap(), default_config());
        assert!(path.exists());
        fs::write(&path, r#"{ "version": 1, "channels": [ {"id":9,"name":"Seul"} ] }"#).unwrap();
        assert_eq!(load_or_create(&path).unwrap().channels[0].id, 9);
        fs::write(&path, "{ pas du json").unwrap();
        assert!(load_or_create(&path).unwrap_err().to_string().contains("channels.json"));
        let _ = fs::remove_dir_all(&dir);
    }
}
