//! Volumes choisis pour chaque personne, retenus par serveur (empreinte) et par identifiant : ni un nouveau pseudo ni une
//! reconnexion ne les font perdre. Fichier à part de `settings.json`, que l'interface réécrit en entier.

use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

use crate::settings::{fingerprint_is_valid, uid_from_hex, uid_to_hex};

const FILE: &str = "volumes.json";
pub const DEFAULT_PERCENT: u32 = 100;
pub const MAX_PERCENT: u32 = 200;
/// Bornes d'un fichier modifié à la main.
const MAX_SERVERS: usize = 200;
const MAX_PEOPLE: usize = 5000;

/// Empreinte du serveur -> identifiant de la personne -> volume en %. Les personnes à 100 % n'y figurent pas.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Volumes(BTreeMap<String, BTreeMap<String, u32>>);

impl Volumes {
    /// Un fichier absent ou illisible : aucun volume retenu.
    pub fn load(dir: &Path) -> Self {
        let raw: BTreeMap<String, BTreeMap<String, u32>> =
            fs::read_to_string(dir.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let servers = raw
            .into_iter()
            .filter(|(fp, _)| fingerprint_is_valid(fp))
            .take(MAX_SERVERS)
            .map(|(fp, people)| {
                let people = people
                    .into_iter()
                    .filter_map(|(uid, v)| Some((uid_to_hex(uid_from_hex(&uid)?), v.min(MAX_PERCENT))))
                    .filter(|(_, v)| *v != DEFAULT_PERCENT)
                    .take(MAX_PEOPLE)
                    .collect();
                (fp, people)
            })
            .filter(|(_, p): &(String, BTreeMap<String, u32>)| !p.is_empty())
            .collect();
        Volumes(servers)
    }

    pub fn get(&self, fingerprint: &str, uid: u64) -> Option<u32> {
        self.0.get(fingerprint)?.get(&uid_to_hex(uid)).copied()
    }

    /// Retient un volume (100 % : on l'oublie). Renvoie `true` si quelque chose a changé.
    pub fn set(&mut self, fingerprint: &str, uid: u64, percent: u32) -> bool {
        let percent = percent.min(MAX_PERCENT);
        if self.get(fingerprint, uid).unwrap_or(DEFAULT_PERCENT) == percent {
            return false;
        }
        let people = self.0.entry(fingerprint.to_string()).or_default();
        if percent == DEFAULT_PERCENT {
            people.remove(&uid_to_hex(uid));
        } else {
            people.insert(uid_to_hex(uid), percent);
        }
        if people.is_empty() {
            self.0.remove(fingerprint);
        }
        true
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        fs::write(&tmp, serde_json::to_string_pretty(&self.0).expect("sérialisation") + "\n")?;
        fs::rename(&tmp, dir.join(FILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_are_kept_per_server_and_person_and_bad_files_are_harmless() {
        let dir = std::env::temp_dir().join(format!("riftcom-volumes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut v = Volumes::load(&dir);
        assert!(v.set("AAAA-BBBB", 7, 0));
        assert!(v.set("AAAA-BBBB", 8, 999));
        assert!(!v.set("CCCC", 7, 100), "100 % : rien à retenir");
        assert!(!v.set("AAAA-BBBB", 7, 0), "inchangé");
        v.save(&dir).unwrap();
        let mut back = Volumes::load(&dir);
        assert_eq!(back, v);
        assert_eq!((back.get("AAAA-BBBB", 7), back.get("AAAA-BBBB", 8), back.get("CCCC", 7)), (Some(0), Some(200), None));
        assert!(back.set("AAAA-BBBB", 7, 100) && back.set("AAAA-BBBB", 8, 100));
        assert_eq!(back, Volumes::default(), "revenir à 100 % oublie la personne");

        fs::write(dir.join(FILE), r#"{"AAAA":{"pas un identifiant":50,"0000000000000007":100,"0000000000000008":900},"../x":{"0000000000000007":10}}"#).unwrap();
        let v = Volumes::load(&dir);
        assert_eq!((v.0.len(), v.get("AAAA", 7), v.get("AAAA", 8)), (1, None, Some(200)));
        fs::write(dir.join(FILE), "n'importe quoi").unwrap();
        assert_eq!(Volumes::load(&dir), Volumes::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
