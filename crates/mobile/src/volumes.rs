//! Volume choisi pour chaque personne, retenu par serveur (empreinte) et par identifiant stable.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const MAX: u32 = 200;

pub struct Volumes {
    path: PathBuf,
    all: BTreeMap<String, BTreeMap<String, u32>>,
}

impl Volumes {
    /// Un fichier absent ou illisible : aucun volume retenu.
    pub fn load(path: PathBuf) -> Self {
        let all = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { path, all }
    }

    pub fn get(&self, server: &str, uid: u64) -> u32 {
        self.all.get(server).and_then(|p| p.get(&format!("{uid:016x}"))).map_or(100, |v| (*v).min(MAX))
    }

    /// 100 % est la valeur d'origine : on l'oublie.
    pub fn set(&mut self, server: &str, uid: u64, percent: u32) {
        let people = self.all.entry(server.into()).or_default();
        let key = format!("{uid:016x}");
        if percent == 100 {
            people.remove(&key);
        } else {
            people.insert(key, percent.min(MAX));
        }
        if let Ok(t) = serde_json::to_string(&self.all) {
            let _ = fs::write(&self.path, t);
        }
    }
}
