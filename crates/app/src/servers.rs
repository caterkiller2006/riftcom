//! Présentation des serveurs déjà visités : leur nom et leurs images, gardés dans le dossier `server_images` de la configuration.
//!
//! `known.json` dit, pour chaque adresse, quel nom et quelles images le serveur a annoncés la dernière fois : le Server Hub les montre
//! donc aussi hors connexion. Quand un serveur change d'image, la nouvelle est demandée et l'ancienne supprimée.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use riftcom_protocol::{AvatarHash, ServerProfile, NO_AVATAR};
use serde::{Deserialize, Serialize};

use crate::avatars::{hash_to_hex, hex_to_hash};

/// Nombre de serveurs retenus ; le plus anciennement visité est oublié au-delà.
const KNOWN_LIMIT: usize = 64;

/// Plusieurs onglets écrivent dans le même dossier.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnownServer {
    pub name: String,
    /// Empreintes en hexadécimal, ou vide.
    pub icon: String,
    pub banner: String,
    /// Dernière connexion (secondes Unix).
    pub seen: u64,
}

pub type Known = BTreeMap<String, KnownServer>;

fn dir(config: &Path) -> PathBuf {
    config.join("server_images")
}

fn hex(h: &AvatarHash) -> String {
    if *h == NO_AVATAR { String::new() } else { hash_to_hex(h) }
}

fn read(config: &Path) -> Known {
    fs::read_to_string(dir(config).join("known.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Serveurs déjà visités, par adresse en minuscules.
pub fn known(config: &Path) -> Known {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read(config)
}

/// Retient ce que le serveur annonce et supprime les images qui ne servent plus. Renvoie celles qu'il faut lui demander.
pub fn remember(config: &Path, address: &str, p: &ServerProfile, now: u64) -> Vec<AvatarHash> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read(config);
    all.insert(address.to_lowercase(), KnownServer { name: p.name.clone(), icon: hex(&p.icon), banner: hex(&p.banner), seen: now });
    while all.len() > KNOWN_LIMIT {
        let Some(oldest) = all.iter().min_by_key(|(_, k)| k.seen).map(|(a, _)| a.clone()) else { break };
        all.remove(&oldest);
    }
    let d = dir(config);
    if fs::create_dir_all(&d).is_ok() {
        if let Ok(text) = serde_json::to_string_pretty(&all) {
            let _ = fs::write(d.join("known.json"), text); // facultatif : au pire, l'image sera redemandée
        }
    }
    for f in fs::read_dir(&d).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        // Seulement les fichiers que l'on a créés (une empreinte pour nom).
        if hex_to_hash(&name).is_some() && !all.values().any(|k| k.icon == name || k.banner == name) {
            let _ = fs::remove_file(f.path());
        }
    }
    [p.icon, p.banner].into_iter().filter(|h| *h != NO_AVATAR && !d.join(hash_to_hex(h)).is_file()).collect()
}

pub fn store(config: &Path, hash: &AvatarHash, data: &[u8]) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = dir(config);
    let _ = fs::create_dir_all(&d).and_then(|_| fs::write(d.join(hash_to_hex(hash)), data));
}

pub fn load(config: &Path, hash: &AvatarHash) -> Option<Vec<u8>> {
    fs::read(dir(config).join(hash_to_hex(hash))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_icon_replaces_the_old_one_unless_another_server_uses_it() {
        let c = std::env::temp_dir().join(format!("riftcom-known-{}", std::process::id()));
        let _ = fs::remove_dir_all(&c);
        let p = |icon: u8| ServerProfile { name: "Sprint".into(), icon: [icon; 16], ..Default::default() };
        assert_eq!(remember(&c, "Vox.exemple.org:9987", &p(1), 1), vec![[1; 16]]);
        store(&c, &[1; 16], b"un");
        assert!(remember(&c, "vox.exemple.org:9988", &p(1), 2).is_empty(), "déjà là : pas redemandée");
        assert_eq!(remember(&c, "vox.exemple.org:9987", &p(2), 3), vec![[2; 16]]);
        assert!(load(&c, &[1; 16]).is_some(), "l'autre serveur s'en sert encore");
        remember(&c, "vox.exemple.org:9988", &p(2), 4);
        assert!(load(&c, &[1; 16]).is_none(), "plus personne : supprimée");
        let k = known(&c);
        assert_eq!((k.len(), k["vox.exemple.org:9987"].name.as_str()), (2, "Sprint"));
        for i in 0..80 {
            remember(&c, &format!("s{i}"), &p(3), 100 + i);
        }
        assert_eq!(known(&c).len(), KNOWN_LIMIT);
        let _ = fs::remove_dir_all(&c);
    }
}
