//! L'API REST hébergée dans l'application serveur : même processus, mêmes fichiers de données, aucune ligne de commande.
//!
//! Le service se connecte au serveur Riftcom **de ce même ordinateur** (127.0.0.1). **Chaque clé d'API a sa propre connexion** : une identité à elle,
//! le nom de la clé pour pseudo et le rôle choisi à la création (« api » par défaut) pour droits, qu'elle se donne toute seule au premier
//! démarrage (clé de privilège créée dans les fichiers du serveur). Le journal du serveur dit ainsi quelle clé fait quoi. Il n'accepte que
//! l'empreinte du serveur qui tourne dans l'application : rien à copier-coller. Les clés d'API (`RFA-…`) se gèrent depuis la fenêtre ; elles sont stockées hachées.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{keys, router, tls, AppState, Gateway, Gateways};

pub const DEFAULT_API_PORT: u16 = 8443;
const SETTINGS_FILE: &str = "riftcom_api_settings.json";
const CERT_FILE: &str = "riftcom_api_cert.pem";
const CERT_KEY_FILE: &str = "riftcom_api_key.pem";
const KEYS_FILE: &str = "riftcom_api_keys.json";
/// Rôle d'une clé qui n'en précise pas (créé par défaut par le serveur : gestion des salons et rien d'autre).
pub const API_ROLE: &str = keys::DEFAULT_ROLE;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ApiSettings {
    pub enabled: bool,
    /// Port TCP de l'API (HTTPS).
    pub port: u16,
    /// `false` : l'API n'écoute que sur cet ordinateur (127.0.0.1) ; `true` : sur tout le réseau.
    pub expose_network: bool,
}

impl Default for ApiSettings {
    fn default() -> Self {
        Self { enabled: false, port: DEFAULT_API_PORT, expose_network: false }
    }
}

impl ApiSettings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(SETTINGS_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        riftcom_server::store::write_atomic(&dir.join(SETTINGS_FILE), &text)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.port < 1024 {
            return Err("Le port de l'API doit être au moins 1024.".into());
        }
        Ok(())
    }

    fn listen(&self) -> SocketAddr {
        let ip: std::net::IpAddr = if self.expose_network { [0, 0, 0, 0].into() } else { [127, 0, 0, 1].into() };
        SocketAddr::new(ip, self.port)
    }
}

/// Ce que l'application affiche.
#[derive(Debug, Clone, Serialize)]
pub struct ApiStatus {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub expose_network: bool,
    /// Empreinte SHA-256 du certificat HTTPS (à vérifier côté client).
    pub cert_fingerprint: Option<String>,
    pub url: Option<String>,
    pub keys: Vec<ApiKeyInfo>,
    pub error: Option<String>,
}

/// Une clé d'API telle que l'application l'affiche.
#[derive(Debug, Clone, Serialize)]
pub struct ApiKeyInfo {
    pub name: String,
    pub role: String,
    /// La connexion de cette clé au serveur fonctionne.
    pub connected: bool,
    /// Pourquoi elle ne fonctionne pas (rôle supprimé, connexion perdue…).
    pub error: Option<String>,
}

struct Live {
    handle: axum_server::Handle,
    thread: Option<std::thread::JoinHandle<()>>,
    gateways: Arc<Gateways>,
    fingerprint: String,
    url: String,
}

impl Live {
    fn shutdown_sessions(&self) {
        for gw in self.gateways.values().flatten() {
            gw.session().shutdown();
        }
    }
}

pub struct ApiHost {
    dir: PathBuf,
    pub settings: ApiSettings,
    live: Option<Live>,
    error: Option<String>,
}

impl ApiHost {
    pub fn new(dir: PathBuf) -> Self {
        let settings = ApiSettings::load(&dir);
        Self { dir, settings, live: None, error: None }
    }

    fn keys_path(&self) -> PathBuf {
        self.dir.join(KEYS_FILE)
    }

    pub fn is_running(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.thread.as_ref().is_some_and(|t| !t.is_finished()))
    }

    pub fn stop(&mut self) {
        if let Some(mut l) = self.live.take() {
            l.handle.shutdown();
            if let Some(t) = l.thread.take() {
                let _ = t.join();
            }
            l.shutdown_sessions();
        }
    }

    /// (Re)démarre le service si l'option est activée, sinon l'arrête. `server_*` : le serveur qui tourne dans l'application.
    /// Bloquant (connexion au serveur, quelques centaines de millisecondes) : à appeler hors du fil de l'interface.
    pub fn sync(&mut self, server: Option<(u16, Option<String>, String)>) {
        self.stop();
        self.error = None;
        if !self.settings.enabled {
            return;
        }
        let Some((server_port, password, server_fp)) = server else {
            self.error = Some("Le serveur Riftcom n'est pas démarré : l'API démarrera avec lui.".into());
            return;
        };
        match self.start(server_port, password.as_deref().unwrap_or(""), &server_fp) {
            Ok(l) => self.live = Some(l),
            Err(e) => self.error = Some(e),
        }
    }

    fn start(&self, server_port: u16, password: &str, server_fp: &str) -> Result<Live, String> {
        self.settings.validate()?;
        let store = keys::KeyStore::load(&self.keys_path()).map_err(|e| format!("Clés d'API illisibles : {e}"))?;
        let mut names: Vec<String> = Vec::new();
        if let Ok(h) = std::env::var("COMPUTERNAME") {
            names.push(h);
        }
        let material = tls::prepare(&self.dir.join(CERT_FILE), &self.dir.join(CERT_KEY_FILE), true, &names).map_err(|e| format!("Certificat HTTPS : {e}"))?;

        // Une connexion par clé (identité, pseudo et rôle propres). Un échec n'arrête pas les autres : la clé concernée répond 503 avec la raison.
        let mut gateways: Gateways = Gateways::new();
        for (name, role) in store.list() {
            let gw = self.connect(server_port, password, server_fp, name, role).map(|s| Arc::new(Gateway::new(s)));
            if let Err(e) = &gw {
                riftcom_server::log_line(&format!("API : la clé « {name} » (rôle « {role} ») n'a pas pu se connecter au serveur : {e}"));
            }
            gateways.insert(name.to_string(), gw);
        }
        let gateways = Arc::new(gateways);
        let app = router(AppState { gateways: gateways.clone(), keys: Arc::new(store) });
        let listen = self.settings.listen();
        let (cert, key) = (self.dir.join(CERT_FILE), self.dir.join(CERT_KEY_FILE));
        let handle = axum_server::Handle::new();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let thread = {
            let handle = handle.clone();
            std::thread::spawn(move || {
                let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
                    Ok(rt) => rt,
                    Err(e) => return drop(ready_tx.send(Err(e.to_string()))),
                };
                rt.block_on(async move {
                    #[allow(deprecated)]
                    let _ = rustls::crypto::ring::default_provider().install_default();
                    let cfg = match axum_server::tls_rustls::RustlsConfig::from_pem_file(&cert, &key).await {
                        Ok(c) => c,
                        Err(e) => return drop(ready_tx.send(Err(format!("Certificat HTTPS : {e}")))),
                    };
                    // Le port est pris avant de répondre « prêt » : une erreur d'occupation est ainsi rapportée à l'utilisateur.
                    let std_listener = match std::net::TcpListener::bind(listen) {
                        Ok(l) => l,
                        Err(e) => return drop(ready_tx.send(Err(format!("Le port TCP {} est déjà utilisé (ou interdit) : {e}", listen.port())))),
                    };
                    let _ = std_listener.set_nonblocking(true);
                    let _ = ready_tx.send(Ok(()));
                    let _ = axum_server::from_tcp_rustls(std_listener, cfg).handle(handle).serve(app.into_make_service()).await;
                });
            })
        };
        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                let _ = thread.join();
                gateways.values().flatten().for_each(|g| g.session().shutdown());
                return Err(e);
            }
            Err(_) => {
                handle.shutdown();
                gateways.values().flatten().for_each(|g| g.session().shutdown());
                return Err("Le service HTTPS n'a pas démarré à temps.".into());
            }
        }
        let host = if self.settings.expose_network { "<adresse-du-serveur>".to_string() } else { "127.0.0.1".to_string() };
        riftcom_server::log_line(&format!("API REST (HTTPS) sur le port TCP {} — empreinte du certificat : {}", listen.port(), material.fingerprint));
        Ok(Live { handle, thread: Some(thread), gateways, fingerprint: material.fingerprint, url: format!("https://{host}:{}", listen.port()) })
    }

    /// Connexion au serveur de l'application pour une clé d'API : identité propre (fichier à son nom), pseudo = nom de la clé,
    /// rôle choisi à la création, attribué au premier démarrage.
    fn connect(&self, server_port: u16, password: &str, server_fp: &str, key_name: &str, role: &str) -> Result<riftcom_client::session::Session, String> {
        use riftcom_client::{identity_store, net, session::Session};
        let identity = identity_store::load_or_create(&self.dir.join(keys::identity_file_name(key_name))).map_err(|e| format!("Identité de la clé : {e}"))?;
        let nick = keys::nick_of(key_name);
        let addr = format!("127.0.0.1:{server_port}");
        let attempt = |token: &str| -> Result<Session, String> {
            // Seule l'empreinte du serveur de l'application est acceptée (jamais mémorisée, jamais une autre).
            let mut trust = |_: &str, key: &[u8; 32]| riftcom_protocol::fingerprint(key) == server_fp;
            let conn = net::connect(&addr, &nick, 0, password, &identity, token, &mut trust).map_err(|e| format!("connexion au serveur impossible : {e}"))?;
            let s = Session::start(conn, false).map_err(|e| e.to_string())?;
            if !s.wait_synced(Duration::from_secs(10)) {
                return Err("le serveur n'a pas envoyé son état".into());
            }
            std::thread::sleep(Duration::from_millis(400)); // les droits arrivent juste après l'état initial
            Ok(s)
        };
        let s = attempt("")?;
        if s.snapshot().my_groups.iter().any(|g| g == role) {
            return Ok(s);
        }
        // Premier démarrage (ou rôle retiré) : clé de privilège à usage unique pour ce rôle, créée dans les fichiers du serveur.
        s.shutdown();
        drop(s);
        let token = riftcom_server::host::create_token(&self.dir, role).map_err(|e| format!("impossible de donner le rôle « {role} » : {e}"))?;
        std::thread::sleep(Duration::from_millis(1200)); // le serveur libère la session précédente
        let s = attempt(&token)?;
        if s.snapshot().my_groups.iter().any(|g| g == role) {
            Ok(s)
        } else {
            Err(format!("le rôle « {role} » n'a pas été obtenu"))
        }
    }

    /// Nouveaux réglages (activer, port, réseau). Enregistrés si le service démarre, sinon les anciens reviennent.
    pub fn apply(&mut self, new: ApiSettings, server: Option<(u16, Option<String>, String)>) -> Result<(), String> {
        new.validate()?;
        let old = std::mem::replace(&mut self.settings, new);
        self.sync(server.clone());
        if let (true, Some(e)) = (self.settings.enabled, self.error.clone()) {
            if server.is_some() {
                // Échec de démarrage : retour aux anciens réglages (et à l'ancien service s'il tournait).
                self.settings = old;
                self.sync(server);
                self.error = Some(format!("{e} L'ancien réglage a été conservé."));
                return Err(self.error.clone().unwrap_or(e));
            }
        }
        self.settings.save(&self.dir).map_err(|e| format!("Réglages de l'API non enregistrés : {e}"))
    }

    /// Crée une clé d'API : renvoyée une seule fois, seule son empreinte est conservée. Prise en compte au prochain démarrage du service,
    /// donc on le relance (la connexion au serveur est gardée si possible).
    pub fn key_new(&mut self, name: &str, role: &str, server: Option<(u16, Option<String>, String)>) -> Result<String, String> {
        let role = if role.trim().is_empty() { API_ROLE } else { role.trim() };
        if !riftcom_server::host::role_names(&self.dir).iter().any(|(n, _)| n == role) {
            return Err(format!("Le rôle « {role} » n'existe pas : crée-le d'abord dans l'Admin Node (onglet Rôles et permissions)."));
        }
        let mut store = keys::KeyStore::load(&self.keys_path()).map_err(|e| e.to_string())?;
        let key = keys::generate();
        store.add(name.trim(), &key, role)?;
        store.save(&self.keys_path()).map_err(|e| format!("Clés d'API non enregistrées : {e}"))?;
        self.reload(server);
        Ok(key)
    }

    pub fn key_remove(&mut self, name: &str, server: Option<(u16, Option<String>, String)>) -> Result<(), String> {
        let mut store = keys::KeyStore::load(&self.keys_path()).map_err(|e| e.to_string())?;
        if !store.remove(name) {
            return Err(format!("Aucune clé nommée « {name} »."));
        }
        store.save(&self.keys_path()).map_err(|e| format!("Clés d'API non enregistrées : {e}"))?;
        // Son identité n'a plus d'usage : une clé recréée sous le même nom repart d'une identité neuve (pas de droits hérités).
        let _ = std::fs::remove_file(self.dir.join(keys::identity_file_name(name)));
        self.reload(server);
        Ok(())
    }

    /// Rôles du serveur (nom interne, nom affiché) que l'on peut confier à une clé.
    pub fn roles(&self) -> Vec<(String, String)> {
        riftcom_server::host::role_names(&self.dir)
    }

    fn reload(&mut self, server: Option<(u16, Option<String>, String)>) {
        if self.live.is_some() {
            self.sync(server);
        }
    }

    pub fn status(&self) -> ApiStatus {
        let store = keys::KeyStore::load(&self.keys_path()).unwrap_or_default();
        let running = self.is_running();
        let keys = store
            .list()
            .into_iter()
            .map(|(name, role)| {
                let gw = self.live.as_ref().filter(|_| running).and_then(|l| l.gateways.get(name));
                let (connected, error) = match gw {
                    Some(Ok(g)) if !g.is_lost() => (true, None),
                    Some(Ok(_)) => (false, Some("connexion au serveur perdue".to_string())),
                    Some(Err(e)) => (false, Some(e.clone())),
                    None => (false, None),
                };
                ApiKeyInfo { name: name.to_string(), role: role.to_string(), connected, error }
            })
            .collect();
        ApiStatus {
            enabled: self.settings.enabled,
            running,
            port: self.settings.port,
            expose_network: self.settings.expose_network,
            cert_fingerprint: self.live.as_ref().filter(|_| running).map(|l| l.fingerprint.clone()),
            url: self.live.as_ref().filter(|_| running).map(|l| l.url.clone()),
            keys,
            error: self.error.clone().or_else(|| (self.live.is_some() && !running).then(|| "Le service API s'est arrêté.".to_string())),
        }
    }
}

impl Drop for ApiHost {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    /// L'application la manipule depuis des fils de travail : elle doit être transmissible entre fils.
    #[test]
    fn the_host_can_move_between_threads() {
        fn send<T: Send>() {}
        send::<super::ApiHost>();
    }
}
