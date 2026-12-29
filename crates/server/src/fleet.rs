//! Plusieurs serveurs dans la même application. Chacun a son dossier, donc son identité, son port, son mot de passe, ses salons, ses
//! rôles, ses bannis et son journal. Le premier garde le dossier d'origine ; les suivants sont dans `servers/2`, `servers/3`…

use std::path::{Path, PathBuf};

use riftcom_protocol::sanitize_server_name;
use serde::Deserialize;

use crate::branding::{Branding, PROFILE_FILE};
use crate::host::{validate_port, Change, Controller, HostSettings, Status};

/// Nombre de serveurs au plus (garde-fou).
pub const MAX_SERVERS: usize = 16;

/// Ce que demande la fenêtre « Nouveau serveur ».
#[derive(Debug, Clone, Deserialize)]
pub struct NewServer {
    pub name: String,
    pub port: u16,
    /// Vide : serveur ouvert, sans mot de passe.
    pub password: String,
    /// Serveur dont on copie les salons et les rôles (pas les personnes, ni les clés).
    #[serde(default)]
    pub copy_from: Option<u32>,
}

pub struct Fleet {
    base: PathBuf,
    servers: Vec<Controller>,
}

fn servers_dir(base: &Path) -> PathBuf {
    base.join("servers")
}

impl Fleet {
    pub fn new(base: PathBuf) -> Self {
        let mut ids: Vec<u32> = std::fs::read_dir(servers_dir(&base))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter(|id| *id >= 2 && servers_dir(&base).join(id.to_string()).is_dir())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mut servers = vec![Controller::new(base.clone())];
        for id in ids {
            let c = Controller::with_id(id, servers_dir(&base).join(id.to_string()));
            if c.settings.setup_done {
                servers.push(c); // un dossier sans réglages n'est pas un serveur
            }
        }
        Self { base, servers }
    }

    pub fn ids(&self) -> Vec<u32> {
        self.servers.iter().map(|c| c.id).collect()
    }

    pub fn get(&self, id: u32) -> Result<&Controller, String> {
        self.servers.iter().find(|c| c.id == id).ok_or_else(|| "Ce serveur n'existe plus.".to_string())
    }

    pub fn get_mut(&mut self, id: u32) -> Result<&mut Controller, String> {
        self.servers.iter_mut().find(|c| c.id == id).ok_or_else(|| "Ce serveur n'existe plus.".to_string())
    }

    /// Celui qui porte les réglages de l'application (langue, démarrage avec Windows).
    pub fn first(&mut self) -> &mut Controller {
        &mut self.servers[0]
    }

    pub fn status(&self) -> Vec<Status> {
        self.servers.iter().map(Controller::status).collect()
    }

    pub async fn boot(&mut self) {
        for c in &mut self.servers {
            c.boot().await;
        }
    }

    pub async fn shutdown(&mut self) {
        for c in &mut self.servers {
            c.shutdown().await;
        }
    }

    /// Deux serveurs ne peuvent pas partager un port, même si l'un des deux est arrêté.
    fn check_port(&self, id: Option<u32>, port: u16) -> Result<(), String> {
        match self.servers.iter().find(|c| Some(c.id) != id && c.settings.setup_done && c.settings.port == port) {
            Some(_) => Err(format!("Le port {port} est déjà celui d'un autre de tes serveurs.")),
            None => Ok(()),
        }
    }

    pub async fn apply(&mut self, id: u32, change: Change, firewall: impl Fn(u32, u16) -> Result<(), String>, autostart: impl Fn(bool) -> Result<(), String>) -> Result<String, String> {
        self.check_port(Some(id), change.port)?;
        self.get_mut(id)?.apply(change, |port| firewall(id, port), autostart).await
    }

    /// Ajoute un serveur et le démarre. Renvoie son numéro et une remarque éventuelle (pare-feu). En cas d'échec, rien n'est gardé.
    pub async fn create(&mut self, new: NewServer, firewall: impl Fn(u32, u16) -> Result<(), String>) -> Result<(u32, String), String> {
        let name = sanitize_server_name(&new.name).filter(|n| !n.is_empty()).ok_or("Donne un nom à ce serveur (40 caractères au plus).")?;
        validate_port(new.port)?;
        self.check_port(None, new.port)?;
        HostSettings { password: Some(new.password.clone()).filter(|p| !p.is_empty()), ..HostSettings::default() }.validate()?;
        if self.servers.len() >= MAX_SERVERS {
            return Err("Il y a déjà trop de serveurs dans cette application.".into());
        }
        let source = new.copy_from.map(|id| self.get(id).map(|c| c.dir.clone())).transpose()?;
        let dirs = servers_dir(&self.base);
        // Jamais un dossier existant : il contient peut-être les données de quelqu'un.
        let id = (2..).find(|i| !dirs.join(i.to_string()).exists()).expect("numéro libre");
        let dir = dirs.join(id.to_string());
        let prepare = || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            Branding::create_named(&dir.join(PROFILE_FILE), &name)?;
            for f in ["riftcom_channels.json", "riftcom_groups.json"] {
                if let Some(from) = source.as_ref().map(|s| s.join(f)).filter(|p| p.is_file()) {
                    std::fs::copy(from, dir.join(f))?;
                }
            }
            Ok(())
        };
        let mut c = Controller::with_id(id, dir.clone());
        let change = Change { port: new.port, password: Some(new.password), log_chat: false, autostart: None, start_with_app: Some(true) };
        let done = match prepare() {
            Ok(()) => c.apply(change, |port| firewall(id, port), |_| Ok(())).await,
            Err(e) => Err(format!("Impossible de préparer le dossier du serveur : {e}")),
        };
        match done {
            Ok(note) => {
                self.servers.push(c);
                self.servers.sort_by_key(|c| c.id);
                Ok((id, note))
            }
            Err(e) => {
                c.shutdown().await;
                let _ = std::fs::remove_dir_all(&dir); // créé à l'instant, ne contient que des copies
                Err(e)
            }
        }
    }

    /// Retire un serveur de l'application. Son dossier est gardé, sous un autre nom : rien n'est effacé. Renvoie ce dossier.
    pub async fn remove(&mut self, id: u32) -> Result<PathBuf, String> {
        if id == 1 {
            return Err("Le premier serveur ne peut pas être retiré : il porte les réglages de l'application. Tu peux l'arrêter.".into());
        }
        let c = self.get_mut(id)?;
        c.shutdown().await;
        let from = c.dir.clone();
        let to = servers_dir(&self.base).join(format!("removed-{id}-{}", crate::unix_now()));
        std::fs::rename(&from, &to).map_err(|e| format!("Impossible de ranger le dossier du serveur, qui reste arrêté : {e}"))?;
        self.servers.retain(|c| c.id != id);
        Ok(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn two_servers_live_side_by_side_with_their_own_identity_and_port() {
        let base = std::env::temp_dir().join(format!("riftcom-fleet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut f = Fleet::new(base.clone());
        let asked = std::sync::Mutex::new(Vec::new());
        let fw = |id: u32, port: u16| {
            asked.lock().unwrap().push((id, port));
            Ok(())
        };
        let change = |port| Change { port, password: Some("secret1".into()), log_chat: false, autostart: Some(true), start_with_app: None };
        f.apply(1, change(40_310), fw, |_| Ok(())).await.unwrap();
        // Un salon et un rôle reconnaissables, à copier.
        let groups = std::fs::read_to_string(base.join("riftcom_groups.json")).unwrap();
        let new = |name: &str, port, copy_from| NewServer { name: name.into(), port, password: "secret2".into(), copy_from };
        assert!(f.create(new("Endurance", 40_310, None), fw).await.unwrap_err().contains("40310"), "port de l'autre serveur");
        assert!(f.create(new("  ", 40_311, None), fw).await.is_err());
        let busy = tokio::net::UdpSocket::bind("0.0.0.0:40312").await.unwrap();
        assert!(f.create(new("Endurance", 40_312, None), fw).await.is_err());
        assert!(!base.join("servers").join("2").exists(), "un échec ne laisse rien");
        drop(busy);
        let (id, note) = f.create(new("Endurance", 40_311, Some(1)), fw).await.unwrap();
        assert_eq!((id, note.as_str()), (2, ""));
        assert_eq!(asked.lock().unwrap().last(), Some(&(2, 40_311)));
        let dir2 = base.join("servers").join("2");
        assert_eq!(std::fs::read_to_string(dir2.join("riftcom_groups.json")).unwrap(), groups);
        let st = f.status();
        assert_eq!(st.len(), 2);
        assert!(st.iter().all(|s| s.running && s.has_password));
        assert_ne!(st[0].fingerprint, st[1].fingerprint, "chacun son identité");
        assert!(st[1].admin_token.is_some() && st[1].admin_token != st[0].admin_token);
        assert_eq!((st[1].name.as_str(), st[1].slots), ("Endurance", 512));
        assert!(f.apply(2, change(40_310), fw, |_| Ok(())).await.is_err(), "un port déjà pris par l'autre");
        // Arrêt de l'un : l'autre continue. L'arrêt ne vaut que jusqu'au prochain lancement, sauf réglage contraire.
        f.get_mut(1).unwrap().shutdown().await;
        assert!(!f.status()[0].running && f.status()[1].running);
        f.get_mut(1).unwrap().start_now().await.unwrap();
        f.get_mut(2).unwrap().set_start_with_app(false);
        f.shutdown().await;
        let mut f = Fleet::new(base.clone());
        f.boot().await;
        assert_eq!(f.status().iter().map(|s| s.running).collect::<Vec<_>>(), [true, false]);
        // Retrait : le dossier est gardé de côté, le premier est intouchable.
        assert!(f.remove(1).await.is_err());
        let kept = f.remove(2).await.unwrap();
        assert!(kept.join("riftcom_server.key").is_file());
        assert_eq!(Fleet::new(base.clone()).ids(), [1]);
        f.shutdown().await;
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn log_lines_know_their_server() {
        assert_eq!(crate::log_server(), 1);
        assert_eq!(crate::logging_as(3, async { crate::log_server() }).await, 3);
        assert_eq!(crate::logging_as_sync(4, crate::log_server), 4);
    }
}
