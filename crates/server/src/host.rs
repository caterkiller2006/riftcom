//! Hébergement du serveur dans une application (icône de zone de notification, sans console) : réglages enregistrés, démarrage,
//! arrêt et redémarrage (changement de port ou de mot de passe), et les commandes système (pare-feu, démarrage avec Windows)
//! construites de façon testable. L'application n'a qu'à appeler ces fonctions.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

use crate::{channels, groups, identity, Config, Server};

/// Port par défaut : celui de la voix de TeamSpeak 3.
pub const DEFAULT_PORT: u16 = 9987;
pub const MIN_PORT: u16 = 1024;
/// Nom de la règle de pare-feu gérée par l'application.
pub const FIREWALL_RULE: &str = "Riftcom Server (UDP)";
/// Nom de la règle de pare-feu d'un serveur : chacun a la sienne, le premier garde celle d'avant.
pub fn firewall_rule(id: u32) -> String {
    if id == 1 { FIREWALL_RULE.into() } else { format!("Riftcom Server {id} (UDP)") }
}
/// Nom de la règle créée par OpenVox, l'ancien nom du projet : retirée quand la nouvelle est créée.
pub const LEGACY_FIREWALL_RULE: &str = "OpenVox Server (UDP)";
const SETTINGS_FILE: &str = "server_settings.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HostSettings {
    /// L'assistant du premier lancement a été terminé.
    pub setup_done: bool,
    pub port: u16,
    /// `None` : serveur ouvert, sans mot de passe (choix explicite dans l'assistant).
    pub password: Option<String>,
    /// Écrire le contenu du chat dans le journal (désactivé par défaut : vie privée).
    pub log_chat: bool,
    /// Lancer avec Windows (réduit dans la zone de notifications).
    pub autostart: bool,
    /// Dernier port pour lequel la règle de pare-feu a été créée avec succès.
    pub firewall_port: Option<u16>,
    /// Langue de l'interface : « auto » (langue du système) ou un code (« fr », « en »…).
    pub language: String,
    /// Démarrer ce serveur en même temps que l'application.
    pub start_with_app: bool,
}

impl Default for HostSettings {
    fn default() -> Self {
        Self { setup_done: false, port: DEFAULT_PORT, password: None, log_chat: false, autostart: true, firewall_port: None, language: "auto".into(), start_with_app: true }
    }
}

impl HostSettings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(SETTINGS_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        crate::store::write_atomic(&dir.join(SETTINGS_FILE), &text)
    }

    /// Vérifie un réglage saisi par l'utilisateur.
    pub fn validate(&self) -> Result<(), String> {
        validate_port(self.port)?;
        if let Some(p) = &self.password {
            if p.chars().count() < 4 {
                return Err("Le mot de passe doit faire au moins 4 caractères.".into());
            }
            if p.chars().count() > riftcom_protocol::MAX_PASSWORD || p.chars().any(char::is_control) {
                return Err("Mot de passe invalide (trop long, ou caractères spéciaux).".into());
            }
        }
        Ok(())
    }
}

/// Code de langue : « auto », ou 2 à 8 lettres minuscules, chiffres ou tirets ; sinon « auto ».
pub fn clean_language(v: &str) -> String {
    let v = v.trim().to_lowercase();
    if v == "auto" || (v.len() >= 2 && v.len() <= 8 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) { v } else { "auto".into() }
}

pub fn validate_port(port: u16) -> Result<(), String> {
    if port < MIN_PORT {
        return Err(format!("Choisis un port entre {MIN_PORT} et 65535 (les ports plus bas sont réservés par Windows)."));
    }
    Ok(())
}

/// Dossier des fichiers du premier serveur (les suivants sont dans son sous-dossier `servers`) : `%APPDATA%\Riftcom Server` sous Windows, `~/.config/riftcom-server` ailleurs.
pub fn default_data_dir() -> PathBuf {
    if let Some(a) = std::env::var_os("APPDATA") {
        return PathBuf::from(a).join("Riftcom Server");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(".config").join("riftcom-server")
}

/// Fichiers de données du serveur.
pub const DATA_FILES: [&str; 5] = ["riftcom_server.key", "riftcom_channels.json", "riftcom_groups.json", "riftcom_identities.json", "riftcom_tokens.json"];

/// Les mêmes, sous leur nom d'avant le changement de nom du projet (OpenVox), dans le même ordre.
pub const LEGACY_DATA_FILES: [&str; 5] = ["openvox_server.key", "openvox_channels.json", "openvox_groups.json", "openvox_identities.json", "openvox_tokens.json"];

/// Anciens dossiers de données à reprendre (le premier qui contient une identité de serveur est utilisé) :
/// celui d'OpenVox Server, puis celui de l'installation par script (`install-server.ps1`).
pub fn legacy_dirs() -> Vec<PathBuf> {
    if cfg!(test) {
        return Vec::new(); // les tests ne doivent jamais lire (ni recopier) l'installation réelle de ce PC
    }
    if let Some(a) = std::env::var_os("APPDATA") {
        return vec![PathBuf::from(a).join("OpenVox Server"), PathBuf::from(r"C:\OpenVox\data")];
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    vec![home.join(".config").join("openvox-server")]
}

/// Première utilisation : reprend (par copie, rien n'est déplacé ni effacé) les données d'une ancienne installation
/// (OpenVox), sans jamais écraser un fichier déjà présent. Les fichiers prennent leur nouveau nom. Les réglages de
/// l'application (port, mot de passe, langue…) sont repris aussi, avec une règle de pare-feu à refaire (elle porte l'ancien
/// nom). Renvoie le nombre de fichiers de données repris.
pub fn import_legacy(dir: &Path, legacy: &Path) -> usize {
    if dir.join(DATA_FILES[0]).exists() || !legacy.join(LEGACY_DATA_FILES[0]).exists() {
        return 0; // déjà une identité ici, ou rien à reprendre
    }
    if std::fs::create_dir_all(dir).is_err() {
        return 0;
    }
    let n = DATA_FILES
        .iter()
        .zip(LEGACY_DATA_FILES.iter())
        .filter(|(new, old)| legacy.join(old).is_file() && !dir.join(new).exists() && std::fs::copy(legacy.join(old), dir.join(new)).is_ok())
        .count();
    let (from, to) = (legacy.join(SETTINGS_FILE), dir.join(SETTINGS_FILE));
    if from.is_file() && !to.exists() {
        if let Some(mut st) = std::fs::read_to_string(&from).ok().and_then(|t| serde_json::from_str::<HostSettings>(&t).ok()) {
            st.firewall_port = None; // la règle d'OpenVox porte l'ancien nom : à recréer au nom de Riftcom
            let _ = st.save(dir);
        }
    }
    n
}

/// Reprend les données du premier ancien dossier qui en contient.
pub fn import_legacy_any(dir: &Path) -> usize {
    legacy_dirs().iter().map(|l| import_legacy(dir, l)).find(|n| *n > 0).unwrap_or(0)
}

/// Un serveur en marche.
pub struct Running {
    pub addr: SocketAddr,
    pub fingerprint: String,
    /// Clé de privilège administrateur, uniquement au tout premier démarrage.
    pub admin_token: Option<String>,
    pub started_at: u64,
    connected: Arc<AtomicUsize>,
    task: JoinHandle<io::Result<()>>,
}

impl Running {
    /// Le serveur s'est arrêté de lui-même (erreur fatale d'E/S).
    pub fn has_stopped(&self) -> bool {
        self.task.is_finished()
    }

    /// Nombre de clients connectés (à la seconde près), connexions de l'API comprises.
    pub fn connected(&self) -> usize {
        if self.has_stopped() { 0 } else { self.connected.load(Ordering::Relaxed) }
    }

    /// Arrête le serveur et libère le port avant de rendre la main.
    pub async fn stop(self) {
        self.task.abort();
        let _ = self.task.await;
    }
}

/// Démarre le serveur avec les fichiers de `dir` (créés au besoin) et ces réglages.
pub async fn start(dir: &Path, s: &HostSettings) -> io::Result<Running> {
    s.validate().map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    std::fs::create_dir_all(dir)?;
    let bad = |what: &str, e: io::Error| io::Error::new(e.kind(), format!("{what} : {e}"));
    let groups_path = dir.join("riftcom_groups.json");
    let channels_path = dir.join("riftcom_channels.json");
    let groups_cfg = groups::load_or_create(&groups_path).map_err(|e| bad("Fichier des rôles", e))?;
    let (id, _) = identity::load_or_create(&dir.join("riftcom_server.key")).map_err(|e| bad("Clé d'identité", e))?;
    let chans = channels::load_or_create(&channels_path).map_err(|e| bad("Fichier des salons", e))?;
    chans.validate_groups(&groups_cfg.names()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("Fichier des salons : {e}")))?;
    let cfg = Config {
        password: s.password.clone(),
        channels: chans.channels,
        default_channel: Some(chans.default_channel),
        log_chat: s.log_chat,
        groups: groups_cfg,
        identities_path: Some(dir.join("riftcom_identities.json")),
        tokens_path: Some(dir.join("riftcom_tokens.json")),
        channels_path: Some(channels_path),
        groups_path: Some(groups_path),
        welcome_path: Some(dir.join("riftcom_welcome.json")),
        profile_path: Some(dir.join(crate::branding::PROFILE_FILE)),
        next_channel_id: Some(chans.next_id),
        ..Config::default()
    };
    let mut server = Server::bind(("0.0.0.0", s.port), id, cfg).await.map_err(|e| {
        if e.kind() == io::ErrorKind::AddrInUse || e.kind() == io::ErrorKind::PermissionDenied {
            io::Error::new(e.kind(), format!("Le port {} est déjà utilisé (ou interdit) sur cet ordinateur.", s.port))
        } else {
            e
        }
    })?;
    let addr = server.local_addr()?;
    let fingerprint = server.fingerprint();
    let admin_token = server.bootstrap_admin_token()?;
    let connected = server.connected_counter();
    crate::log_line(&format!("Riftcom {} (protocole {}) écoute sur {addr}", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION));
    crate::log_line(&format!("Empreinte du serveur : {fingerprint}"));
    let task = tokio::spawn(crate::logging_as(crate::log_server(), async move {
        let r = server.run().await;
        if let Err(e) = &r {
            crate::log_line(&format!("ERREUR : le serveur s'est arrêté : {e}"));
        }
        r
    }));
    Ok(Running { addr, fingerprint, admin_token, started_at: crate::unix_now(), connected, task })
}

/// Crée une clé de privilège à usage unique pour ce rôle (le serveur en marche la prend en compte tout de suite).
pub fn create_token(dir: &Path, group: &str) -> io::Result<String> {
    let groups_cfg = groups::load_or_create(&dir.join("riftcom_groups.json"))?;
    if groups_cfg.get(group).is_none() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("Le rôle « {group} » n'existe pas.")));
    }
    crate::store::TokenStore::load(&dir.join("riftcom_tokens.json"))?.create(group)
}

/// Rôles disponibles (nom interne, nom affiché), pour proposer une clé de privilège.
pub fn role_names(dir: &Path) -> Vec<(String, String)> {
    groups::load_or_create(&dir.join("riftcom_groups.json")).map(|g| g.groups.iter().map(|g| (g.name.clone(), g.display.clone())).collect()).unwrap_or_default()
}

// ------------------------------------------------------------------ commandes système (Windows)

/// Arguments de `netsh` pour créer la règle de pare-feu (entrée UDP sur ce port), ou la déplacer si elle existe déjà.
/// Aucune commande intermédiaire (ni PowerShell, ni script encodé) : un seul programme de Windows, avec des arguments lisibles.
pub fn firewall_netsh_args(rule: &str, port: u16, rule_exists: bool) -> Vec<String> {
    let mut a: Vec<String> = vec!["advfirewall".into(), "firewall".into()];
    if rule_exists {
        a.extend(["set".into(), "rule".into(), format!("name={rule}"), "new".into(), format!("localport={port}"), "protocol=UDP".into(), "enable=yes".into()]);
    } else {
        a.extend(["add".into(), "rule".into(), format!("name={rule}"), "dir=in".into(), "action=allow".into(), "protocol=UDP".into(), format!("localport={port}"), "profile=any".into()]);
    }
    a
}

/// Arguments de `netsh` pour retirer la règle.
pub fn firewall_remove_args() -> Vec<String> {
    vec!["advfirewall".into(), "firewall".into(), "delete".into(), "rule".into(), format!("name={FIREWALL_RULE}")]
}

/// Arguments de `netsh` pour retirer la règle de l'ancien nom (OpenVox).
pub fn legacy_firewall_remove_args() -> Vec<String> {
    vec!["advfirewall".into(), "firewall".into(), "delete".into(), "rule".into(), format!("name={LEGACY_FIREWALL_RULE}")]
}

/// Programme et paramètres de l'unique commande élevée qui crée la règle et, s'il en reste une, retire celle d'OpenVox
/// (une seule demande d'autorisation à l'utilisateur).
pub fn firewall_elevated_command(rule: &str, port: u16, rule_exists: bool, legacy_present: bool) -> (&'static str, String) {
    let add = format!("netsh {}", command_line(&firewall_netsh_args(rule, port, rule_exists)));
    if legacy_present {
        ("cmd", format!("/c {add} & netsh {}", command_line(&legacy_firewall_remove_args())))
    } else {
        ("netsh", command_line(&firewall_netsh_args(rule, port, rule_exists)))
    }
}

/// Met les arguments bout à bout pour la ligne de commande de Windows (guillemets autour de ce qui contient une espace).
pub fn command_line(args: &[String]) -> String {
    args.iter()
        .map(|a| match a.split_once('=') {
            Some((k, v)) if a.contains(' ') => format!("{k}=\"{v}\""), // name="Règle avec espaces" : la forme que netsh attend
            _ if a.contains(' ') => format!("\"{a}\""),
            _ => a.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// La sortie de `netsh advfirewall firewall show rule` correspond-elle à une règle UDP sur ce port ?
/// On ne se fie pas aux libellés (traduits selon la langue de Windows, avec des espaces ou des accents variables) :
/// on cherche une valeur « UDP » et une valeur égale au port, hors lignes « distant / remote ».
pub fn firewall_rule_matches(show_output: &str, port: u16) -> bool {
    let (mut udp, mut port_ok) = (false, false);
    let port = port.to_string();
    for line in show_output.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.to_lowercase(), v.trim());
        if k.contains("distant") || k.contains("remote") {
            continue;
        }
        if v.eq_ignore_ascii_case("udp") {
            udp = true;
        } else if v == port {
            port_ok = true;
        }
    }
    udp && port_ok
}

/// Nom de la valeur du registre pour le démarrage avec Windows.
pub const AUTOSTART_NAME: &str = "RiftcomServer";
/// Valeur de démarrage laissée par OpenVox Server : retirée dès que Riftcom Server règle son propre démarrage.
pub const LEGACY_AUTOSTART_NAME: &str = "OpenVoxServer";
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Valeur de la clé « Run » du registre pour un démarrage réduit avec Windows.
pub fn autostart_value(exe: &Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

/// Appels directs à Windows (pas de processus intermédiaire : ni PowerShell, ni `reg.exe`).
#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(hwnd: *mut c_void, operation: *const u16, file: *const u16, parameters: *const u16, directory: *const u16, show: i32) -> isize;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegSetKeyValueW(hkey: isize, subkey: *const u16, value: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
        fn RegDeleteKeyValueW(hkey: isize, subkey: *const u16, value: *const u16) -> i32;
    }

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const REG_SZ: u32 = 1;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Lance un programme en administrateur (Windows affiche sa demande d'autorisation), sans fenêtre, sans attendre la fin.
    pub fn run_elevated(program: &str, parameters: &str) -> Result<(), String> {
        let (op, file, params) = (wide("runas"), wide(program), wide(parameters));
        // SAFETY : chaînes terminées par zéro, valides pendant l'appel ; aucun pointeur conservé.
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), 0) };
        if r > 32 { Ok(()) } else { Err(format!("autorisation refusée ou impossible (code {r})")) }
    }

    pub fn registry_set(subkey: &str, name: &str, value: &str) -> Result<(), String> {
        let (k, n, v) = (wide(subkey), wide(name), wide(value));
        // SAFETY : `v` est une chaîne UTF-16 terminée par zéro, sa taille en octets est passée telle quelle.
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32) };
        if r == 0 { Ok(()) } else { Err(format!("code {r}")) }
    }

    pub fn registry_delete(subkey: &str, name: &str) -> Result<(), String> {
        let (k, n) = (wide(subkey), wide(name));
        // SAFETY : chaînes terminées par zéro valides pendant l'appel.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) };
        if r == 0 || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("code {r}")) }
    }
}

fn firewall_show_rule(rule: &str) -> (bool, String) {
    let mut cmd = std::process::Command::new("netsh");
    cmd.args(["advfirewall", "firewall", "show", "rule"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Forme que netsh attend : name="…" (et non "name=…" entre guillemets, que Rust produirait pour un argument à espaces).
        cmd.raw_arg(format!("name=\"{rule}\""));
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    cmd.arg(format!("name={rule}"));
    match cmd.output() {
        Ok(o) => (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
        Err(e) => (false, e.to_string()),
    }
}

/// Le pare-feu laisse-t-il déjà entrer l'UDP sur ce port ? (lecture seule : ne demande aucun droit)
pub fn firewall_is_open(id: u32, port: u16) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let (ok, out) = firewall_show_rule(&firewall_rule(id));
    let open = firewall_rule_matches(&out, port);
    if !open {
        // Une seule fois par lancement : de quoi comprendre dans le journal ce que netsh a répondu.
        static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let head: String = out.lines().map(str::trim).filter(|l| !l.is_empty()).take(14).collect::<Vec<_>>().join(" | ");
            crate::log_line(&format!("Pare-feu : règle non reconnue pour le port UDP {port} (netsh : {}) — {head}", if ok { "ok" } else { "échec" }));
        }
    }
    open
}

/// Crée (ou déplace) la règle de pare-feu : Windows demande une fois l'autorisation d'administrateur.
pub fn open_firewall(id: u32, port: u16) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (id, port);
        Err("Le pare-feu Windows n'est géré que sous Windows.".into())
    }
    #[cfg(windows)]
    {
        let rule = firewall_rule(id);
        let exists = firewall_show_rule(&rule).0;
        let legacy = firewall_show_rule(LEGACY_FIREWALL_RULE).0; // règle d'OpenVox : retirée au passage
        let (program, params) = firewall_elevated_command(&rule, port, exists, legacy);
        win::run_elevated(program, &params)
            .map_err(|e| format!("La règle de pare-feu n'a pas pu être créée ({e}). Ouvre à la main le port UDP {port} dans le pare-feu Windows."))?;
        // L'élévation passe par un autre processus : on relit la règle (le temps que l'utilisateur réponde à Windows).
        for _ in 0..60 {
            if firewall_is_open(id, port) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        Err(format!("La règle de pare-feu n'a pas pu être créée. Ouvre à la main le port UDP {port} dans le pare-feu Windows."))
    }
}

/// Retire la règle de pare-feu (administrateur demandé).
pub fn close_firewall() -> Result<(), String> {
    #[cfg(not(windows))]
    {
        Err("Le pare-feu Windows n'est géré que sous Windows.".into())
    }
    #[cfg(windows)]
    {
        win::run_elevated("netsh", &command_line(&firewall_remove_args()))
    }
}

/// Active ou coupe le démarrage avec Windows (clé du registre de l'utilisateur : aucun droit spécial).
pub fn set_autostart(exe: &Path, on: bool) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (exe, on);
        Err("Le démarrage automatique n'est géré que sous Windows.".into())
    }
    #[cfg(windows)]
    {
        let _ = win::registry_delete(RUN_SUBKEY, LEGACY_AUTOSTART_NAME);
        let r = if on { win::registry_set(RUN_SUBKEY, AUTOSTART_NAME, &autostart_value(exe)) } else { win::registry_delete(RUN_SUBKEY, AUTOSTART_NAME) };
        r.map_err(|e| format!("Impossible de modifier le démarrage avec Windows : {e}"))
    }
}

// ------------------------------------------------------------------ contrôleur (utilisé par l'application)

/// Ce que l'application affiche.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// 1 : le premier serveur ; les suivants ont été ajoutés dans l'application.
    pub id: u32,
    /// Nom donné dans l'Admin Node (peut être vide).
    pub name: String,
    /// Empreinte de l'icône, ou vide : l'interface ne la redemande que si elle change.
    pub icon: String,
    pub slots: u16,
    pub start_with_app: bool,
    pub setup_done: bool,
    pub running: bool,
    pub port: u16,
    pub has_password: bool,
    pub log_chat: bool,
    pub autostart: bool,
    pub fingerprint: Option<String>,
    pub admin_token: Option<String>,
    pub error: Option<String>,
    pub imported: usize,
    pub language: String,
    pub firewall_open: bool,
    pub started_at: Option<u64>,
    /// Clients connectés (connexions de l'API comprises).
    pub connected: usize,
    pub data_dir: String,
}

/// Nouveau réglage demandé par l'utilisateur ; `password` : `None` = garder l'actuel, `Some("")` = serveur ouvert.
#[derive(Debug, Clone, Deserialize)]
pub struct Change {
    pub port: u16,
    pub password: Option<String>,
    pub log_chat: bool,
    /// Lancer l'application avec Windows ; absent : ne pas y toucher.
    #[serde(default)]
    pub autostart: Option<bool>,
    #[serde(default)]
    pub start_with_app: Option<bool>,
}

pub struct Controller {
    pub id: u32,
    pub dir: PathBuf,
    pub settings: HostSettings,
    running: Option<Running>,
    admin_token: Option<String>,
    error: Option<String>,
    imported: usize,
}

impl Controller {
    pub fn new(dir: PathBuf) -> Self {
        let imported = import_legacy_any(&dir);
        Self { imported, ..Self::with_id(1, dir) }
    }

    /// Un serveur ajouté dans l'application : rien d'ancien à reprendre.
    pub fn with_id(id: u32, dir: PathBuf) -> Self {
        let settings = HostSettings::load(&dir);
        Self { id, dir, settings, running: None, admin_token: None, error: None, imported: 0 }
    }

    /// Démarre le serveur si l'assistant a déjà été terminé (sinon il attend l'assistant).
    pub async fn boot(&mut self) {
        if self.settings.setup_done && self.settings.start_with_app {
            self.restart_current().await;
        }
    }

    /// Bouton « Démarrer ».
    pub async fn start_now(&mut self) -> Result<(), String> {
        self.restart_current().await;
        self.error.clone().map_or(Ok(()), Err)
    }

    async fn restart_current(&mut self) {
        if let Some(r) = self.running.take() {
            r.stop().await;
        }
        match crate::logging_as(self.id, start(&self.dir, &self.settings)).await {
            Ok(r) => {
                if r.admin_token.is_some() {
                    self.admin_token = r.admin_token.clone();
                }
                self.running = Some(r);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Applique de nouveaux réglages (assistant du premier lancement ou changement de port) :
    /// pare-feu d'abord (c'est ce qui demande l'autorisation de Windows), puis redémarrage. Si le nouveau port ne
    /// démarre pas, les anciens réglages sont remis en place et le serveur reprend sur l'ancien port.
    /// `firewall` : crée la règle pour ce port (injectée pour les tests).
    pub async fn apply(&mut self, change: Change, firewall: impl Fn(u16) -> Result<(), String>, autostart: impl Fn(bool) -> Result<(), String>) -> Result<String, String> {
        let old = self.settings.clone();
        let was_running = self.running.is_some();
        let mut new = old.clone();
        new.port = change.port;
        new.log_chat = change.log_chat;
        new.autostart = change.autostart.unwrap_or(old.autostart);
        new.start_with_app = change.start_with_app.unwrap_or(old.start_with_app);
        match change.password {
            None => {}
            Some(p) if p.is_empty() => new.password = None,
            Some(p) => new.password = Some(p),
        }
        new.validate()?;
        new.setup_done = true;
        let mut notes: Vec<String> = Vec::new();
        // Pare-feu : seulement si le port change, ou si la règle manque.
        let needs_rule = new.firewall_port != Some(new.port) || old.port != new.port;
        if needs_rule {
            match firewall(new.port) {
                Ok(()) => new.firewall_port = Some(new.port),
                Err(e) => {
                    new.firewall_port = None;
                    notes.push(e);
                }
            }
        }
        self.settings = new;
        self.restart_current().await;
        if let Some(err) = self.error.clone() {
            // Retour en arrière : l'ancien réglage (s'il y en avait un) reprend la main.
            self.settings = old;
            if self.settings.setup_done && was_running {
                self.restart_current().await;
                self.error = Some(format!("{err} L'ancien réglage a été conservé."));
            }
            return Err(self.error.clone().unwrap_or(err));
        }
        if let Some(Err(e)) = change.autostart.map(autostart) {
            notes.push(e);
        }
        self.settings.save(&self.dir).map_err(|e| format!("Réglages non enregistrés : {e}"))?;
        Ok(notes.join(" "))
    }

    /// Enregistre la langue choisie dans l'interface.
    pub fn set_language(&mut self, pref: &str) {
        self.settings.language = clean_language(pref);
        let _ = self.settings.save(&self.dir);
    }

    /// Remémorise le résultat d'une création de règle de pare-feu faite à part (bouton « Réessayer »).
    pub fn firewall_done(&mut self, port: u16) {
        self.settings.firewall_port = Some(port);
        let _ = self.settings.save(&self.dir);
    }

    pub fn set_autostart_pref(&mut self, on: bool) {
        self.settings.autostart = on;
        let _ = self.settings.save(&self.dir);
    }

    /// Démarrer (ou non) ce serveur avec l'application : pris en compte sans redémarrage.
    pub fn set_start_with_app(&mut self, on: bool) {
        self.settings.start_with_app = on;
        let _ = self.settings.save(&self.dir);
    }

    pub fn status(&self) -> Status {
        let look = crate::branding::Branding::load(&self.dir.join(crate::branding::PROFILE_FILE));
        Status {
            id: self.id,
            icon: look.icon.as_deref().map(|d| riftcom_protocol::avatar_hash(d).iter().map(|b| format!("{b:02x}")).collect()).unwrap_or_default(),
            name: look.file.name,
            slots: look.file.slots,
            start_with_app: self.settings.start_with_app,
            setup_done: self.settings.setup_done,
            running: self.running.as_ref().is_some_and(|r| !r.has_stopped()),
            port: self.settings.port,
            has_password: self.settings.password.is_some(),
            log_chat: self.settings.log_chat,
            autostart: self.settings.autostart,
            fingerprint: self.running.as_ref().map(|r| r.fingerprint.clone()),
            admin_token: self.admin_token.clone(),
            error: self.error.clone(),
            imported: self.imported,
            language: self.settings.language.clone(),
            firewall_open: false,
            started_at: self.running.as_ref().map(|r| r.started_at),
            connected: self.running.as_ref().map_or(0, |r| r.connected()),
            data_dir: self.dir.display().to_string(),
        }
    }

    pub async fn shutdown(&mut self) {
        if let Some(r) = self.running.take() {
            r.stop().await;
        }
        self.error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("riftcom-host-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn settings_roundtrip_and_validation() {
        let d = temp("settings");
        assert_eq!(HostSettings::load(&d), HostSettings::default(), "pas de fichier : valeurs par défaut");
        assert_eq!(HostSettings::default().language, "auto");
        assert_eq!((clean_language(" FR "), clean_language("../x")), ("fr".to_string(), "auto".to_string()));
        let s = HostSettings { setup_done: true, port: 9999, password: Some("secret1".into()), ..HostSettings::default() };
        s.save(&d).unwrap();
        assert_eq!(HostSettings::load(&d), s);
        std::fs::write(d.join(SETTINGS_FILE), "{ pas du json").unwrap();
        assert_eq!(HostSettings::load(&d), HostSettings::default(), "fichier abîmé : on repart des valeurs par défaut");
        assert!(HostSettings { port: 80, ..HostSettings::default() }.validate().is_err());
        assert!(HostSettings { password: Some("abc".into()), ..HostSettings::default() }.validate().is_err());
        assert!(HostSettings { password: Some("a\nbcd".into()), ..HostSettings::default() }.validate().is_err());
        assert!(HostSettings { password: Some("x".repeat(500)), ..HostSettings::default() }.validate().is_err());
        assert!(HostSettings { password: None, port: 9987, ..HostSettings::default() }.validate().is_ok());
    }

    #[test]
    fn system_commands_are_plain_netsh_arguments() {
        let add = command_line(&firewall_netsh_args(FIREWALL_RULE, 9999, false));
        assert!(add.starts_with("advfirewall firewall add rule") && add.contains("localport=9999") && add.contains("protocol=UDP") && add.contains("dir=in"), "{add}");
        assert!(add.contains(&format!("name=\"{FIREWALL_RULE}\"")), "le nom de la règle contient une espace : valeur entre guillemets ({add})");
        let mv = command_line(&firewall_netsh_args(FIREWALL_RULE, 9988, true));
        assert!(mv.contains(" set rule ") && mv.contains("new localport=9988"), "{mv}");
        assert!(command_line(&firewall_remove_args()).contains("delete rule"));
        for c in [&add, &mv] {
            assert!(!c.to_lowercase().contains("powershell") && !c.contains("-Encoded"), "rien d'opaque dans les commandes");
        }
        assert_eq!(autostart_value(Path::new(r"C:\Program Files\Riftcom Server\riftcom-server.exe")), r#""C:\Program Files\Riftcom Server\riftcom-server.exe" --hidden"#);
    }

    #[test]
    fn the_elevated_firewall_command_also_removes_the_old_openvox_rule_in_one_prompt() {
        let (prog, params) = firewall_elevated_command(FIREWALL_RULE, 9999, false, false);
        assert_eq!(prog, "netsh");
        assert!(params.starts_with("advfirewall firewall add rule") && !params.contains("OpenVox"));
        let (prog, params) = firewall_elevated_command(FIREWALL_RULE, 9999, true, true);
        assert_eq!(prog, "cmd");
        assert!(params.starts_with("/c netsh advfirewall firewall set rule name=\"Riftcom Server (UDP)\""), "{params}");
        assert!(params.ends_with("& netsh advfirewall firewall delete rule name=\"OpenVox Server (UDP)\""), "{params}");
    }

    #[test]
    fn the_firewall_rule_is_recognised_in_english_and_french_output() {
        let en = "Rule Name:  Riftcom Server (UDP)\nEnabled: Yes\nProtocol: UDP\nLocalPort: 9999\nAction: Allow\n";
        let fr = "Nom de la règle : Riftcom Server (UDP)\nProtocole : UDP\nPort local : 9987\nPort distant : Tout\n";
        let nbsp = "Protocole\u{a0}:                           UDP\r\nPort local\u{a0}:                          9999\r\nPort distant :                        9999\r\n";
        assert!(firewall_rule_matches(nbsp, 9999) && !firewall_rule_matches(nbsp, 9998), "espace insécable, fins de ligne Windows, port distant ignoré");
        assert!(firewall_rule_matches(en, 9999) && !firewall_rule_matches(en, 9987));
        assert!(firewall_rule_matches(fr, 9987) && !firewall_rule_matches(fr, 9999));
        assert!(!firewall_rule_matches("Protocol: TCP\nLocalPort: 9999\n", 9999), "TCP ne compte pas");
        assert!(!firewall_rule_matches("Aucune règle ne correspond aux critères spécifiés.", 9999));
    }

    #[tokio::test]
    async fn the_server_starts_restarts_on_another_port_and_reports_a_busy_port() {
        let d = temp("run");
        let s1 = HostSettings { port: 40_123, password: Some("secret1".into()), ..HostSettings::default() };
        let r1 = start(&d, &s1).await.unwrap();
        assert_eq!(r1.addr.port(), 40_123);
        let token = r1.admin_token.clone().expect("clé administrateur au tout premier démarrage");
        assert!(token.starts_with("RFC-"));
        assert!(!r1.fingerprint.is_empty() && !r1.has_stopped());
        // Le port est pris : message clair, et le premier serveur n'est pas touché.
        let busy = start(&d, &s1).await.err().expect("port occupé").to_string();
        assert!(busy.contains("40123"), "{busy}");
        // Changement de port : arrêt, puis nouveau départ sur l'autre port, même identité, plus de clé de bootstrap.
        let fp = r1.fingerprint.clone();
        r1.stop().await;
        let r2 = start(&d, &HostSettings { port: 40_124, ..s1.clone() }).await.unwrap();
        assert_eq!((r2.addr.port(), r2.fingerprint.as_str()), (40_124, fp.as_str()));
        assert!(r2.admin_token.is_none(), "la clé d'administrateur n'est donnée qu'une fois (tant qu'elle n'est pas utilisée, elle reste valable)");
        // Le premier port est de nouveau libre.
        let r3 = start(&d, &HostSettings { port: 40_123, ..s1.clone() }).await.unwrap();
        r3.stop().await;
        r2.stop().await;
        // Clés de privilège et rôles.
        assert!(role_names(&d).iter().any(|(n, _)| n == "admin"));
        assert!(create_token(&d, "admin").unwrap().starts_with("RFC-"));
        assert!(create_token(&d, "fantome").is_err());
    }

    #[test]
    fn an_old_installation_is_imported_by_copy_and_never_overwrites() {
        let (new, old) = (temp("imp-new"), temp("imp-old"));
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(import_legacy(&new, &old), 0, "rien à reprendre");
        std::fs::write(old.join("openvox_server.key"), "K").unwrap();
        std::fs::write(old.join("openvox_identities.json"), "{}").unwrap();
        std::fs::write(old.join("journal.txt"), "pas une donnée").unwrap();
        let st = HostSettings { setup_done: true, port: 9999, password: Some("secret".into()), firewall_port: Some(9999), ..HostSettings::default() };
        st.save(&old).unwrap();
        assert_eq!(import_legacy(&new, &old), 2);
        let moved = HostSettings::load(&new);
        assert!(moved.setup_done && moved.port == 9999 && moved.password.as_deref() == Some("secret"), "réglages repris : pas d'assistant à refaire");
        assert_eq!(moved.firewall_port, None, "la règle de pare-feu est à refaire sous le nouveau nom");
        assert_eq!(std::fs::read_to_string(new.join("riftcom_server.key")).unwrap(), "K");
        assert!(old.join("openvox_server.key").exists(), "copie, pas déplacement");
        assert!(!new.join("journal.txt").exists());
        std::fs::write(new.join("riftcom_server.key"), "AUTRE").unwrap();
        assert_eq!(import_legacy(&new, &old), 0);
        assert_eq!(std::fs::read_to_string(new.join("riftcom_server.key")).unwrap(), "AUTRE", "une identité existante n'est jamais écrasée");
    }

    #[tokio::test]
    async fn the_controller_changes_port_asks_for_the_firewall_and_rolls_back_on_failure() {
        use std::sync::atomic::{AtomicU16, Ordering};
        let d = temp("controller");
        let mut c = Controller::new(d.clone());
        c.boot().await;
        assert!(!c.status().setup_done && !c.status().running, "avant l'assistant : rien ne démarre");
        let asked = AtomicU16::new(0);
        let fw = |p: u16| {
            asked.store(p, Ordering::SeqCst);
            Ok(())
        };
        let ok_auto = |_: bool| Ok(());
        // Assistant : port + mot de passe ; mot de passe trop court refusé.
        let bad = Change { port: 40_200, password: Some("ab".into()), log_chat: false, autostart: Some(true), start_with_app: None };
        assert!(c.apply(bad, fw, ok_auto).await.is_err());
        assert!(!c.status().setup_done, "un assistant refusé ne change rien");
        let first = Change { port: 40_200, password: Some("secret1".into()), log_chat: false, autostart: Some(true), start_with_app: None };
        c.apply(first, fw, ok_auto).await.unwrap();
        let st = c.status();
        assert!(st.setup_done && st.running && st.port == 40_200 && st.has_password && st.admin_token.is_some());
        assert_eq!(asked.load(Ordering::SeqCst), 40_200, "le pare-feu est demandé au premier lancement");
        assert_eq!(HostSettings::load(&d).port, 40_200);
        // Changement de port : redémarrage sur le nouveau, pare-feu redemandé, mot de passe conservé.
        let r = Change { port: 40_201, password: None, log_chat: false, autostart: Some(true), start_with_app: None };
        c.apply(r, fw, ok_auto).await.unwrap();
        assert!(c.status().running && c.status().port == 40_201 && c.status().has_password);
        assert_eq!(asked.load(Ordering::SeqCst), 40_201);
        // Pare-feu refusé : le serveur démarre quand même, l'utilisateur est prévenu.
        let denied = |_: u16| Err("refusé".to_string());
        let note = c.apply(Change { port: 40_202, password: None, log_chat: false, autostart: Some(true), start_with_app: None }, denied, ok_auto).await.unwrap();
        assert!(note.contains("refusé") && c.status().running && c.settings.firewall_port.is_none());
        // Port déjà pris : retour en arrière, l'ancien serveur tourne toujours.
        let blocker = tokio::net::UdpSocket::bind("0.0.0.0:40203").await.unwrap();
        let err = c.apply(Change { port: 40_203, password: None, log_chat: false, autostart: Some(true), start_with_app: None }, fw, ok_auto).await.unwrap_err();
        assert!(err.contains("40203") && err.contains("conservé"), "{err}");
        assert!(c.status().running && c.status().port == 40_202, "retour sur l'ancien port");
        drop(blocker);
        // Serveur ouvert (mot de passe vide) ; port bas refusé.
        c.apply(Change { port: 40_202, password: Some(String::new()), log_chat: true, autostart: Some(false), start_with_app: None }, fw, ok_auto).await.unwrap();
        assert!(!c.status().has_password && c.status().log_chat);
        assert!(c.apply(Change { port: 80, password: None, log_chat: false, autostart: Some(true), start_with_app: None }, fw, ok_auto).await.is_err());
        c.shutdown().await;
        // Au prochain lancement, le serveur redémarre tout seul avec ces réglages.
        let mut c2 = Controller::new(d);
        c2.set_language("EN");
        assert_eq!(c2.status().language, "en");
        c2.boot().await;
        assert!(c2.status().running && c2.status().port == 40_202);
        c2.shutdown().await;
    }
}
