//! Le moteur : plusieurs onglets, un par connexion. Chaque onglet a son thread « superviseur », qui possède sa session
//! et ses flux audio (les flux `cpal` ne peuvent pas changer de thread) : un serveur qui ne répond pas ne fige pas l'autre. Les commandes simples (chat, muet…) agissent
//! directement sur la `Session` ; la connexion, la déconnexion et les changements de périphériques
//! passent par le superviseur.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cpal::traits::{DeviceTrait, HostTrait};
use riftcom_client::echo::Speakers;
use riftcom_client::net::{self, ConnectError, TxControls};
use riftcom_client::session::Session;
use riftcom_client::state::Event;
use riftcom_client::trust::{KnownServers, Trust};
use riftcom_client::audio;
use riftcom_client::identity_store;
use riftcom_protocol::{fingerprint, perm, DenyReason, PasswordChange, Secret, SilenceTarget, WhisperTarget, NO_PARENT};
use serde::Deserialize;

use crate::dto::*;
use crate::mic_test::MicTest;
use crate::ptt::{self, KeySource, PttWatcher, SystemKeys};
use crate::volumes::Volumes;
use crate::settings::Settings;
use crate::soundboard::{self, Board, DEST_NONE};
use crate::sounds::{self, Gate, SoundKind, SoundSettings};

type Emit = Arc<dyn Fn(UiEvent) + Send + Sync>;

/// Nombre d'onglets au plus (connexions simultanées) ; l'interface a la même limite (`MAX_TABS`).
pub const TABS: usize = 8;

/// Connexions au plus à un même serveur : il n'en garde pas davantage par personne.
const PER_SERVER: usize = 2;

/// Délai laissé à l'utilisateur pour répondre à une question d'empreinte.
const TRUST_TIMEOUT: Duration = Duration::from_secs(120);
const STATE_THROTTLE: Duration = Duration::from_millis(50);
const MIC_PERIOD: Duration = Duration::from_millis(100);
const PERIODIC_REFRESH: Duration = Duration::from_secs(1);
const PTT_POLL: Duration = Duration::from_millis(10);
/// Délais entre les tentatives de reconnexion (le dernier se répète).
const RECONNECT_DELAYS_S: [u64; 7] = [2, 3, 5, 8, 13, 20, 30];

#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Dossier des réglages et des empreintes de serveurs.
    pub config_dir: PathBuf,
    /// `false` : aucun accès aux périphériques audio (tests, machines sans son).
    pub audio: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConnectRequest {
    pub address: String,
    pub nick: String,
    #[serde(default)]
    pub password: String,
    /// Clé de privilège (usage unique) : donne un rôle à ton identité sur ce serveur.
    #[serde(default)]
    pub token: String,
}

enum Cmd {
    Connect(ConnectRequest),
    Disconnect,
    ApplyAudio,
    Shutdown,
}

/// Où l'on en est entre les onglets.
struct Focus {
    /// Onglet affiché : c'est à lui que s'adressent les commandes de l'interface.
    view: usize,
    /// Onglet où parle le micro. Le raccourci le change aussitôt ; l'interface suit.
    active: usize,
    /// Onglets ouverts, dans l'ordre où l'interface les montre : le raccourci suit cet ordre.
    order: Vec<usize>,
}

/// Ce que chaque onglet doit savoir des autres.
struct Tabs {
    focus: Mutex<Focus>,
    sessions: [Mutex<Option<Arc<Session>>>; TABS],
    /// Avec quoi chaque onglet s'est connecté (en mémoire seulement), pour ouvrir une deuxième connexion au même serveur.
    requests: [Mutex<Option<ConnectRequest>>; TABS],
    /// Connecté, ou en train de se reconnecter.
    live: [AtomicBool; TABS],
    /// Cet onglet est en retrait et montre un salon déjà entendu dans un autre onglet : il se tait.
    same_place: [AtomicBool; TABS],
    /// Ce que jouent tous les onglets, pour l'anti-écho.
    speakers: Arc<Speakers>,
    /// Micro ouvert pour l'essayer dans les Réglages, hors connexion.
    mic_test: Mutex<Option<MicTest>>,
}

impl Tabs {
    fn session(&self, tab: usize) -> Option<Arc<Session>> {
        lock(&self.sessions[tab]).clone()
    }

    fn view(&self) -> usize {
        lock(&self.focus).view
    }

    fn active(&self) -> usize {
        lock(&self.focus).active
    }

    /// Applique la répartition : le micro à l'onglet actif, les autres en retrait à ce volume.
    fn apply(&self, other_volume: u32) {
        let focus = lock(&self.focus); // gardé jusqu'au bout : deux changements rapprochés ne se mélangent pas
        // Salons déjà entendus : l'onglet actif d'abord, puis les autres. Un salon ouvert dans deux onglets ne s'entend qu'une fois.
        let mut heard: Vec<(String, u32)> = Vec::new();
        for tab in std::iter::once(focus.active).chain((0..TABS).filter(|t| *t != focus.active)) {
            let Some(s) = self.session(tab) else { continue };
            let back = tab != focus.active;
            let place = s.snapshot().current_channel().map(|c| (s.server_fingerprint().to_string(), c));
            let same = back && place.as_ref().is_some_and(|p| heard.contains(p));
            if !s.is_deafened() {
                heard.extend(place);
            }
            self.same_place[tab].store(same, Ordering::Relaxed);
            s.tx_controls().set_paused(back);
            lock(&s.playout()).set_background(back.then_some(if same { 0.0 } else { other_volume as f32 / 100.0 }));
        }
    }
}

struct Shared {
    /// Numéro de cet onglet.
    tab: usize,
    tabs: Arc<Tabs>,
    emit: Emit,
    cfg: EngineConfig,
    // Commun à tous les onglets.
    settings: Arc<Mutex<Settings>>,
    /// Volume choisi pour chaque personne, par serveur.
    volumes: Arc<Mutex<Volumes>>,
    board: Arc<Mutex<Board>>,
    /// Son du soundboard en cours : (onglet, envoyé aux autres ?, fin prévue, droit « Sons longs » nécessaire ?).
    board_playing: Arc<Mutex<Option<(usize, bool, Instant, bool)>>>,
    player: Arc<sounds::Player>,
    played: Arc<sounds::Played>,
    // Propre à cet onglet.
    server_label: Mutex<String>,
    trust_reply: Mutex<Option<Sender<bool>>>,
    dirty: AtomicBool,
    /// Touche de push-to-talk en vigueur (`None` : détection de voix).
    ptt_key: Arc<Mutex<Option<String>>>,
    /// Touches des profils de chuchotement : (numéro de profil, touche).
    whisper_keys: Arc<Mutex<Vec<(u8, String)>>>,
    /// Raccourcis de bascule (micro, son).
    shortcuts: Arc<Mutex<Vec<(ptt::Shortcut, String)>>>,
    /// Dernier mot de passe de salon saisi, mémorisé s'il a permis d'entrer (pour la reconnexion).
    pending_channel_pw: Mutex<Option<(u32, String)>>,
    /// Pseudo demandé avec `set_nick`, en attente de la confirmation du serveur (avant de l'enregistrer dans les réglages).
    pending_nick: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Shared {
    fn set_session(&self, session: Option<Arc<Session>>) {
        *lock(&self.tabs.sessions[self.tab]) = session;
        self.apply_focus();
    }

    fn apply_focus(&self) {
        let volume = lock(&self.settings).other_tab_volume;
        self.tabs.apply(volume);
    }

    /// Le micro parle-t-il dans cet onglet ?
    fn is_active(&self) -> bool {
        self.tabs.active() == self.tab
    }
}

/// Touches de bascule et du soundboard, à refaire quand les réglages ou la grille changent.
fn all_shortcuts(settings: &Settings, board: &Board) -> Vec<(ptt::Shortcut, String)> {
    let mut v = settings.shortcuts();
    let mut used: Vec<String> = v.iter().map(|(_, k)| k.clone()).collect();
    used.extend(settings.effective_ptt_key());
    used.extend(settings.whisper_keys().into_iter().map(|(_, k)| k));
    v.extend(board.keys(&used).into_iter().map(|((r, c), k)| (ptt::Shortcut::Sound(r, c), k)));
    v
}

pub struct Engine {
    /// Un par onglet.
    tabs: Vec<Tab>,
    /// Le premier onglet, pour tout ce qui est commun à tous.
    shared: Arc<Shared>,
}

struct Tab {
    shared: Arc<Shared>,
    cmd: Sender<Cmd>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn data_url(image: &[u8]) -> Option<String> {
    let mime = riftcom_protocol::sniff_image(image)?;
    Some(format!("data:{mime};base64,{}", crate::b64::encode(image)))
}

impl Engine {
    /// `emit` reçoit chaque événement avec le numéro de l'onglet concerné.
    pub fn start(cfg: EngineConfig, emit: impl Fn(usize, UiEvent) + Send + Sync + 'static) -> Engine {
        // Première utilisation après le passage d'OpenVox à Riftcom : reprise de l'ancien dossier (identité, réglages…).
        if cfg.config_dir == riftcom_client::trust::config_dir() {
            riftcom_client::trust::migrate_legacy_config_default();
        }
        let settings = Settings::load(&cfg.config_dir);
        let initial_ptt = settings.effective_ptt_key();
        let initial_whisper_keys = settings.whisper_keys();
        let board = Board::load(&cfg.config_dir);
        soundboard::forget_unused(&cfg.config_dir, &board);
        let initial_shortcuts = all_shortcuts(&settings, &board);
        let volumes = Volumes::load(&cfg.config_dir);
        let emit = Arc::new(emit);
        let speakers = Arc::new(Speakers::default());
        speakers.set_enabled(settings.echo_cancel);
        let common = Arc::new(Tabs {
            focus: Mutex::new(Focus { view: 0, active: 0, order: vec![0] }),
            sessions: Default::default(),
            requests: Default::default(),
            live: Default::default(),
            same_place: Default::default(),
            speakers: speakers.clone(),
            mic_test: Mutex::new(None),
        });
        let settings = Arc::new(Mutex::new(settings));
        let volumes = Arc::new(Mutex::new(volumes));
        let board = Arc::new(Mutex::new(board));
        let (board_playing, played) = (Default::default(), Default::default());
        let player = Arc::new(sounds::Player::new(speakers));
        let ptt_key = Arc::new(Mutex::new(initial_ptt));
        let whisper_keys = Arc::new(Mutex::new(initial_whisper_keys));
        let shortcuts = Arc::new(Mutex::new(initial_shortcuts));
        let tabs: Vec<Tab> = (0..TABS)
            .map(|tab| {
                let emit = emit.clone();
                let shared = Arc::new(Shared {
                    tab,
                    tabs: common.clone(),
                    emit: Arc::new(move |e| emit(tab, e)),
                    cfg: cfg.clone(),
                    settings: settings.clone(),
                    volumes: volumes.clone(),
                    board: board.clone(),
                    board_playing: Arc::clone(&board_playing),
                    player: Arc::clone(&player),
                    played: Arc::clone(&played),
                    server_label: Mutex::new(String::new()),
                    trust_reply: Mutex::new(None),
                    dirty: AtomicBool::new(false),
                    ptt_key: ptt_key.clone(),
                    whisper_keys: whisper_keys.clone(),
                    shortcuts: shortcuts.clone(),
                    pending_channel_pw: Mutex::new(None),
                    pending_nick: Mutex::new(None),
                });
                let (tx, rx) = mpsc::channel();
                let s = shared.clone();
                let thread = thread::Builder::new().name(format!("riftcom-engine-{tab}")).spawn(move || supervisor(s, rx)).expect("thread du moteur");
                Tab { shared, cmd: tx, thread: Mutex::new(Some(thread)) }
            })
            .collect();
        Engine { shared: tabs[0].shared.clone(), tabs }
    }

    // ------------------------------------------------------------ onglets

    /// L'onglet affiché.
    fn tab(&self) -> &Tab {
        &self.tabs[self.shared.tabs.view()]
    }

    /// Les sessions ouvertes, quel que soit l'onglet.
    fn sessions(&self) -> impl Iterator<Item = Arc<Session>> + '_ {
        (0..TABS).filter_map(|t| self.shared.tabs.session(t))
    }

    fn touch_all(&self) {
        for t in &self.tabs {
            t.shared.dirty.store(true, Ordering::Relaxed);
        }
    }

    /// Affiche cet onglet : les commandes s'adressent à lui, et le micro y passe s'il est connecté (sur un onglet vide, le
    /// micro reste où il est jusqu'à la connexion).
    pub fn select_tab(&self, tab: usize) {
        if tab >= TABS {
            return;
        }
        {
            let mut focus = lock(&self.shared.tabs.focus);
            focus.view = tab;
            if !focus.order.contains(&tab) {
                focus.order.push(tab);
            }
            if self.shared.tabs.live[tab].load(Ordering::Relaxed) {
                focus.active = tab;
            }
        }
        self.shared.apply_focus();
        self.touch_all();
    }

    /// Ordre affiché des onglets, changé par la personne : le raccourci le suit. Un onglet oublié reste à la fin, un inconnu est ignoré.
    pub fn set_tab_order(&self, wanted: &[usize]) {
        let mut focus = lock(&self.shared.tabs.focus);
        let old = std::mem::take(&mut focus.order);
        for t in wanted.iter().filter(|t| old.contains(t)).chain(&old) {
            if !focus.order.contains(t) {
                focus.order.push(*t);
            }
        }
    }

    /// Passe le micro à l'onglet suivant, comme le raccourci.
    pub fn switch_mic(&self) {
        if let Some(t) = self.tabs.iter().find(|t| self.shared.tabs.session(t.shared.tab).is_some()) {
            switch_tab(&t.shared);
        }
    }

    /// Onglet où parle le micro.
    pub fn active_tab(&self) -> usize {
        self.shared.tabs.active()
    }

    /// Volume des salons des onglets en retrait (0 à 100) ; mémorisé.
    pub fn set_other_tab_volume(&self, percent: u32) {
        {
            let mut s = lock(&self.shared.settings);
            s.other_tab_volume = percent.min(100);
            let _ = s.save(&self.shared.cfg.config_dir);
        }
        self.shared.apply_focus();
    }

    /// Connecte l'onglet affiché au même serveur que l'onglet `source`, sans redemander le mot de passe.
    pub fn connect_twin(&self, source: usize) -> Result<(), String> {
        let tabs = &self.shared.tabs;
        let req = (source < TABS && source != tabs.view() && tabs.session(source).is_some()).then(|| lock(&tabs.requests[source]).clone()).flatten();
        self.connect(req.ok_or("Cet onglet n'est plus connecté à un serveur.")?);
        Ok(())
    }

    /// Ferme la connexion d'un onglet, affiché ou non.
    pub fn disconnect_tab(&self, tab: usize) {
        if let Some(t) = self.tabs.get(tab) {
            lock(&self.shared.tabs.focus).order.retain(|t| *t != tab);
            let _ = t.cmd.send(Cmd::Disconnect);
        }
    }

    /// Réponse à la question d'empreinte posée par cet onglet.
    pub fn trust_decision_for(&self, tab: usize, accept: bool) {
        if let Some(tx) = self.tabs.get(tab).and_then(|t| lock(&t.shared.trust_reply).take()) {
            let _ = tx.send(accept);
        }
    }

    // ------------------------------------------------------------ connexion

    pub fn connect(&self, req: ConnectRequest) {
        let _ = self.tab().cmd.send(Cmd::Connect(req));
    }

    pub fn disconnect(&self) {
        let _ = self.tab().cmd.send(Cmd::Disconnect);
    }

    /// Réponse de l'utilisateur à une question d'empreinte (`UiEvent::Trust`).
    pub fn trust_decision(&self, accept: bool) {
        self.trust_decision_for(self.shared.tabs.view(), accept);
    }

    fn session(&self) -> Result<Arc<Session>, String> {
        self.shared.tabs.session(self.shared.tabs.view()).ok_or_else(|| "Pas connecté à un serveur.".to_string())
    }

    // ------------------------------------------------------------ commandes en cours de session

    pub fn say(&self, text: &str) -> Result<(), String> {
        self.session()?.say(text);
        Ok(())
    }

    /// Message privé à une personne, désignée par son identifiant (`UserDto::uid`) : on retrouve sa session actuelle au
    /// moment de l'envoi, ce qui marche même si elle s'est reconnectée ou a changé de pseudo.
    pub fn send_private(&self, uid: &str, text: &str) -> Result<(), String> {
        let session = self.session()?;
        let uid = crate::settings::uid_from_hex(uid).ok_or("Destinataire inconnu.")?;
        let text = text.trim();
        if text.is_empty() {
            return Err("Message vide.".into());
        }
        let target = session.snapshot().session_of_uid(uid).ok_or("Cet utilisateur n'est plus connecté : message non envoyé.")?;
        session.send_private(target, text);
        Ok(())
    }

    pub fn join_channel(&self, channel: u32, password: &str) -> Result<(), String> {
        let session = self.session()?;
        *lock(&self.tab().shared.pending_channel_pw) = (!password.is_empty()).then(|| (channel, password.to_string()));
        session.join_channel_with_password(channel, password);
        Ok(())
    }

    /// Exclut un utilisateur (selon tes permissions et ton rôle). Le serveur répond par une notice.
    pub fn kick(&self, session: u32, reason: &str) -> Result<(), String> {
        self.session()?.kick(session, reason);
        Ok(())
    }

    pub fn ban(&self, session: u32, reason: &str) -> Result<(), String> {
        self.session()?.ban(session, reason);
        Ok(())
    }

    /// Impose un pseudo ; vide : lève l'imposition.
    pub fn rename_user(&self, session: u32, nick: &str) -> Result<(), String> {
        self.session()?.rename_user(session, nick);
        Ok(())
    }

    pub fn set_group(&self, session: u32, group: &str, member: bool) -> Result<(), String> {
        self.session()?.set_group(session, group, member);
        Ok(())
    }

    // ------------------------------------------------------------ administration (le serveur vérifie les droits)

    /// Crée (`id` = 0) ou modifie un salon. `password` : `None` = inchangé, `Some("")` = retirer, sinon nouveau mot de passe.
    #[allow(clippy::too_many_arguments)]
    pub fn save_channel(&self, id: u32, parent: Option<u32>, name: &str, max_users: u16, bitrate_kbps: u16, password: Option<&str>, groups: Vec<String>) -> Result<(), String> {
        let change = match password {
            None => PasswordChange::Keep,
            Some("") => PasswordChange::Clear,
            Some(p) => PasswordChange::Set(Secret(p.to_string())),
        };
        self.session()?.save_channel(id, parent.unwrap_or(NO_PARENT), name.trim(), max_users, bitrate_kbps, change, groups);
        Ok(())
    }

    pub fn move_channel(&self, id: u32, parent: Option<u32>, index: u16) -> Result<(), String> {
        self.session()?.move_channel(id, parent.unwrap_or(NO_PARENT), index);
        Ok(())
    }

    pub fn delete_channel(&self, id: u32) -> Result<(), String> {
        self.session()?.delete_channel(id);
        Ok(())
    }

    pub fn set_default_channel(&self, id: u32) -> Result<(), String> {
        self.session()?.set_default_channel(id);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_group(&self, is_new: bool, name: &str, display: &str, color: &str, priority: u16, permissions: Vec<String>) -> Result<(), String> {
        self.session()?.save_group(is_new, name.trim(), display.trim(), color.trim(), priority, permissions);
        Ok(())
    }

    /// Déplace ces utilisateurs (par session) dans un salon, même fermé. Le serveur vérifie droits et priorités.
    pub fn move_users(&self, sessions: Vec<u32>, channel: u32) -> Result<(), String> {
        if sessions.is_empty() {
            return Err("Aucun utilisateur sélectionné.".into());
        }
        self.session()?.move_users(sessions, channel);
        Ok(())
    }

    /// Demande au serveur la liste des bannis (permission « ban ») ; elle arrive ensuite dans `StateDto::bans`.
    pub fn request_bans(&self) -> Result<(), String> {
        self.session()?.request_bans();
        Ok(())
    }

    /// Change le message d'arrivée du serveur (vide : le retire). Le serveur vérifie la permission.
    pub fn set_welcome(&self, popup: bool, text: &str) -> Result<(), String> {
        let text = riftcom_protocol::sanitize_welcome(text).ok_or("Ce message est trop long ou contient des caractères non autorisés.")?;
        self.session()?.set_welcome(popup, &text);
        Ok(())
    }

    /// Change le nom, le lien de la bannière et les places du serveur. Le serveur vérifie la permission.
    pub fn set_server_profile(&self, name: &str, link: &str, slots: u16, reserved: u16) -> Result<(), String> {
        let name = riftcom_protocol::sanitize_server_name(name).ok_or("Ce nom est trop long ou contient des caractères non autorisés.")?;
        let link = riftcom_protocol::sanitize_server_link(link).ok_or("Ce lien n'est pas une adresse de page web (https://…).")?;
        if !(riftcom_protocol::MIN_SLOTS..=riftcom_protocol::MAX_SLOTS).contains(&slots) {
            return Err("Le nombre de places doit être compris entre 2 et 512.".into());
        }
        if reserved >= slots {
            return Err("Il doit y avoir moins de places réservées que de places.".into());
        }
        self.session()?.set_server_profile(&name, &link, slots, reserved);
        Ok(())
    }

    /// Change l'icône (`kind` = « icon ») ou la bannière (« banner ») du serveur ; image déjà réduite par l'interface, en base64.
    /// Vide : la retire.
    pub fn set_server_image(&self, kind: &str, data_b64: &str) -> Result<(), String> {
        let (kind, max) = match kind {
            "icon" => (riftcom_protocol::IMAGE_ICON, riftcom_protocol::MAX_AVATAR),
            "banner" => (riftcom_protocol::IMAGE_BANNER, riftcom_protocol::MAX_BANNER),
            _ => return Err("Image inconnue.".into()),
        };
        let data = crate::b64::decode(data_b64).ok_or("Image illisible.")?;
        if !data.is_empty() {
            if data.len() > max {
                return Err(format!("L'image est trop lourde ({} Ko au maximum).", max / 1024));
            }
            if riftcom_protocol::sniff_image(&data).is_none() {
                return Err("Format d'image non pris en charge (PNG, JPEG ou WebP).".into());
            }
        }
        self.session()?.set_server_image(kind, &data);
        Ok(())
    }

    /// Lien de la bannière du serveur affiché, vérifié ; vide s'il n'y en a pas.
    pub fn server_link(&self) -> String {
        self.session().ok().and_then(|s| s.snapshot().server_profile).map(|p| p.link).unwrap_or_default()
    }

    /// Nom et icône des serveurs déjà visités, par adresse en minuscules (Server Hub).
    pub fn known_servers(&self) -> crate::servers::Known {
        crate::servers::known(&self.shared.cfg.config_dir)
    }

    /// Bouton « Écouter » des réglages : joue le son tel qu'il serait avec ces réglages, même non enregistrés.
    /// `custom` : son personnel pas encore enregistré (48 kHz mono 16 bits, en base64).
    pub fn preview_sound(&self, kind: &str, sounds: SoundSettings, device: Option<String>, custom: Option<&str>) -> Result<(), String> {
        let kind = SoundKind::parse(kind).ok_or("Son inconnu.")?;
        let sounds = sounds.sanitized();
        let samples = match custom {
            Some(b) => sounds::at_volume(sounds::pcm_from_bytes(&crate::b64::decode(b).ok_or("Ce fichier ne contient pas de son lisible.")?)?, sounds.volume),
            None => sounds::samples_for(&self.shared.cfg.config_dir, &sounds, kind),
        };
        if self.shared.cfg.audio {
            self.shared.player.play(samples, device);
        }
        Ok(())
    }

    /// Enregistre le son personnel de cet événement (48 kHz mono 16 bits, en base64).
    pub fn set_sound_file(&self, kind: &str, data: &str) -> Result<(), String> {
        let kind = SoundKind::parse(kind).ok_or("Son inconnu.")?;
        sounds::save_custom(&self.shared.cfg.config_dir, kind, &crate::b64::decode(data).ok_or("Ce fichier ne contient pas de son lisible.")?)
    }

    // ------------------------------------------------------------ soundboard

    pub fn board(&self) -> Board {
        lock(&self.shared.board).clone()
    }

    /// Enregistre la grille et la renvoie telle qu'elle a été retenue.
    pub fn save_board(&self, board: Board) -> Result<Board, String> {
        let board = board.sanitized();
        board.save(&self.shared.cfg.config_dir)?;
        *lock(&self.shared.board) = board.clone();
        self.refresh_shortcuts();
        Ok(board)
    }

    fn refresh_shortcuts(&self) {
        let all = all_shortcuts(&lock(&self.shared.settings).clone(), &lock(&self.shared.board).clone());
        *lock(&self.shared.shortcuts) = all;
    }

    /// Enregistre un son (48 kHz mono 16 bits, en base64) et renvoie son identifiant, à mettre dans une case.
    pub fn add_board_sound(&self, data: &str) -> Result<String, String> {
        soundboard::add_sound(&self.shared.cfg.config_dir, &crate::b64::decode(data).ok_or("Ce fichier ne contient pas de son lisible.")?)
    }

    pub fn export_board(&self) -> Result<String, String> {
        soundboard::export(&self.shared.cfg.config_dir, &self.board(), &self.settings().whisper_profiles)
    }

    /// Remplace la grille par celle d'un fichier partagé.
    pub fn import_board(&self, text: &str) -> Result<Board, String> {
        let board = soundboard::import(&self.shared.cfg.config_dir, text, &self.settings().whisper_profiles)?;
        self.save_board(board)
    }

    /// Joue une case ; `solo` : pour moi seul. Le son en cours, s'il y en a un, est remplacé.
    pub fn play_pad(&self, row: u8, col: u8, solo: bool) -> Result<(), String> {
        play_pad(&self.tab().shared, &*self.session()?, row, col, solo)
    }

    pub fn stop_sound(&self) {
        stop_board(&self.shared, None);
    }

    /// Combien de fois chaque son a été joué (pour les essais automatiques).
    #[doc(hidden)]
    pub fn sounds_played(&self, kind: SoundKind) -> u32 {
        lock(&self.shared.played).get(&kind).copied().unwrap_or(0)
    }

    /// Demande une clé de privilège à usage unique pour ce rôle (le serveur vérifie droits et priorité) ; elle arrive par
    /// `UiEvent::TokenCreated`.
    pub fn create_token(&self, group: &str) -> Result<(), String> {
        self.session()?.create_token(group.trim());
        Ok(())
    }

    /// Demande la liste des salons en JSON (`UiEvent::ChannelsExported`), avec ou sans mots de passe hachés.
    pub fn export_channels(&self, passwords: bool) -> Result<(), String> {
        self.session()?.request_channels_export(passwords);
        Ok(())
    }

    /// Envoie une liste de salons en JSON ; `replace` supprime les salons absents du fichier. Résultat : `UiEvent::ChannelsImported`.
    pub fn import_channels(&self, json: &str, replace: bool) -> Result<(), String> {
        if json.trim().is_empty() {
            return Err("Le fichier est vide.".into());
        }
        if !self.session()?.import_channels(json, replace) {
            return Err(format!("Fichier trop gros (maximum {} Ko).", riftcom_protocol::MAX_DOC / 1024));
        }
        Ok(())
    }

    /// Lève le bannissement d'une personne (identifiant en hexadécimal, comme dans `BanDto::uid`).
    pub fn unban(&self, uid: &str) -> Result<(), String> {
        let uid = crate::settings::uid_from_hex(uid).ok_or("Identifiant invalide.")?;
        self.session()?.unban(uid);
        Ok(())
    }

    /// Déplace tous les membres connectés d'un rôle (nom interne) dans un salon, même fermé.
    pub fn move_group(&self, group: &str, channel: u32) -> Result<(), String> {
        self.session()?.move_group(group, channel);
        Ok(())
    }

    /// Change mon pseudo. Le serveur peut refuser (pseudo imposé, trop de changements) : il répond alors par une notice.
    /// Une fois accepté, le pseudo est aussi mémorisé dans les réglages : c'est celui de l'écran de connexion.
    pub fn set_nick(&self, nick: &str) -> Result<(), String> {
        let nick = nick.trim();
        if !riftcom_protocol::validate_nick(nick) {
            return Err("Pseudo invalide (1 à 32 caractères, sans caractère spécial).".into());
        }
        let session = self.session()?;
        *lock(&self.tab().shared.pending_nick) = Some(nick.to_string());
        session.set_nick(nick);
        Ok(())
    }

    /// Choisit mon avatar (image PNG, JPEG ou WebP déjà réduite par l'interface, 48 Ko au plus), en base64.
    /// Il est gardé sur cet ordinateur et renvoyé automatiquement à chaque connexion.
    pub fn set_avatar(&self, data_b64: &str) -> Result<(), String> {
        let data = crate::b64::decode(data_b64).ok_or("Image illisible.")?;
        let hash = crate::avatars::validate(&data)?;
        crate::avatars::save_own(&self.shared.cfg.config_dir, &data)?;
        crate::avatars::store_cached(&self.shared.cfg.config_dir, &hash, &data);
        for session in self.sessions() {
            session.set_avatar(&data);
        }
        Ok(())
    }

    /// Retire mon avatar.
    pub fn clear_avatar(&self) {
        crate::avatars::remove_own(&self.shared.cfg.config_dir);
        for session in self.sessions() {
            session.set_avatar(&[]);
        }
    }

    /// Retire l'avatar d'un autre utilisateur (modération).
    pub fn remove_avatar(&self, session: u32) -> Result<(), String> {
        self.session()?.remove_avatar(session);
        Ok(())
    }

    /// Image d'un avatar (empreinte en hexadécimal) sous forme d'URL « data: », si elle est déjà en cache.
    pub fn avatar_data(&self, hash_hex: &str) -> Option<String> {
        let hash = crate::avatars::hex_to_hash(hash_hex)?;
        let dir = &self.shared.cfg.config_dir;
        let data = crate::avatars::load_cached(dir, &hash).or_else(|| crate::servers::load(dir, &hash))?;
        data_url(&data)
    }

    /// Mon avatar, tel qu'il est gardé sur cet ordinateur : visible même sans être connecté.
    pub fn own_avatar(&self) -> Option<String> {
        data_url(&crate::avatars::load_own(&self.shared.cfg.config_dir)?)
    }

    /// Réduit au silence ou rétablit : `kind` = « user » (session), « channel » (numéro) ou « group » (nom interne).
    pub fn silence(&self, kind: &str, id: &str, on: bool) -> Result<(), String> {
        let target = match kind {
            "user" => SilenceTarget::User(id.parse().map_err(|_| "Utilisateur invalide.".to_string())?),
            "channel" => SilenceTarget::Channel(id.parse().map_err(|_| "Salon invalide.".to_string())?),
            "group" => SilenceTarget::Group(id.to_string()),
            _ => return Err("Cible inconnue.".into()),
        };
        self.session()?.silence(target, on);
        Ok(())
    }

    pub fn delete_group(&self, name: &str) -> Result<(), String> {
        self.session()?.delete_group(name);
        Ok(())
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), String> {
        self.session()?.set_muted(muted);
        self.touch_all();
        Ok(())
    }

    pub fn set_deafened(&self, deafened: bool) -> Result<(), String> {
        self.session()?.set_deafened(deafened);
        self.touch_all();
        Ok(())
    }

    /// Volume d'une personne (0 à 200 %), retenu pour ses prochaines venues sur ce serveur.
    pub fn set_user_volume(&self, session: u32, percent: u32) -> Result<(), String> {
        let current = self.session()?;
        current.set_user_volume(session, percent);
        let st = current.snapshot();
        if let Some(uid) = st.users.get(&session).map(|u| u.uid) {
            for other in st.users.values().filter(|u| u.uid == uid && u.session != session) {
                current.set_user_volume(other.session, percent); // la deuxième connexion de cette personne
            }
            let mut volumes = lock(&self.shared.volumes);
            if volumes.set(current.server_fingerprint(), uid, percent) {
                let _ = volumes.save(&self.shared.cfg.config_dir); // échec d'écriture : le volume vaut pour cette connexion
            }
        }
        self.touch_all();
        Ok(())
    }

    pub fn set_user_muted(&self, session: u32, muted: bool) -> Result<(), String> {
        let current = self.session()?;
        let st = current.snapshot();
        let uid = st.users.get(&session).map(|u| u.uid);
        current.set_user_muted_locally(session, muted);
        for other in st.users.values().filter(|u| Some(u.uid) == uid && u.session != session) {
            current.set_user_muted_locally(other.session, muted); // la deuxième connexion de cette personne
        }
        self.touch_all();
        Ok(())
    }

    /// Ouvre ce micro pour montrer son niveau dans les Réglages, sans rien envoyer. Sans effet si une connexion s'en sert déjà.
    pub fn start_mic_test(&self, device: Option<String>, gain: u32, noise_suppression: bool) -> Result<(), String> {
        let mut test = lock(&self.shared.tabs.mic_test);
        if !self.shared.cfg.audio || self.sessions().next().is_some() || test.as_ref().is_some_and(|t| t.device == device) {
            return Ok(());
        }
        *test = None; // ferme l'ancien micro avant d'ouvrir le nouveau
        let controls = TxControls::new(self.settings().vad, 0);
        controls.set_gain_percent(gain);
        controls.set_noise_suppression(noise_suppression);
        let emit = self.tab().shared.clone();
        *test = Some(MicTest::start(device, controls, MIC_PERIOD, move |m| (emit.emit)(UiEvent::Mic(m))).map_err(|e| format!("Micro indisponible : {e}"))?);
        Ok(())
    }

    pub fn stop_mic_test(&self) {
        *lock(&self.shared.tabs.mic_test) = None;
    }

    /// Essai du niveau du micro pendant qu'on règle (non enregistré : `save_settings` le fait, et « Annuler » rétablit l'ancien).
    pub fn preview_mic_gain(&self, percent: u32) {
        for session in self.sessions() {
            session.tx_controls().set_gain_percent(percent);
        }
        if let Some(t) = &*lock(&self.shared.tabs.mic_test) {
            t.controls.set_gain_percent(percent);
        }
    }

    /// Essai de la réduction de bruit pendant qu'on règle (même principe que le niveau du micro).
    pub fn preview_noise_suppression(&self, on: bool) {
        for session in self.sessions() {
            session.tx_controls().set_noise_suppression(on);
        }
        if let Some(t) = &*lock(&self.shared.tabs.mic_test) {
            t.controls.set_noise_suppression(on);
        }
    }

    /// Essai de l'anti-écho pendant qu'on règle (même principe).
    pub fn preview_echo_cancel(&self, on: bool) {
        self.shared.tabs.speakers.set_enabled(on);
    }

    /// Volume général (0 à 100) ; mémorisé dans les réglages.
    pub fn set_master_volume(&self, percent: u32) {
        let percent = percent.min(100);
        {
            let mut s = lock(&self.shared.settings);
            s.master_volume = percent;
            let _ = s.save(&self.shared.cfg.config_dir);
        }
        for session in self.sessions() {
            session.set_master_volume(percent);
        }
        self.touch_all();
    }

    // ------------------------------------------------------------ réglages

    pub fn settings(&self) -> Settings {
        lock(&self.shared.settings).clone()
    }

    pub fn update_settings(&self, new: Settings) -> Result<(), String> {
        let new = new.sanitized();
        let old_profiles;
        let devices_changed = {
            let mut cur = lock(&self.shared.settings);
            old_profiles = cur.whisper_profiles.clone();
            let changed = cur.input_device != new.input_device || cur.output_device != new.output_device;
            *cur = new.clone();
            changed
        };
        new.save(&self.shared.cfg.config_dir).map_err(|e| format!("Impossible d'enregistrer les réglages : {e}"))?;
        for session in self.sessions() {
            session.tx_controls().set_vad(new.vad);
            session.tx_controls().set_gain_percent(new.mic_gain);
            session.tx_controls().set_noise_suppression(new.noise_suppression);
            session.set_master_volume(new.master_volume);
        }
        self.shared.tabs.speakers.set_enabled(new.echo_cancel);
        *lock(&self.shared.ptt_key) = new.effective_ptt_key();
        *lock(&self.shared.whisper_keys) = new.whisper_keys();
        let moved = {
            let mut board = lock(&self.shared.board);
            board.follow_profiles(&old_profiles, &new.whisper_profiles).then(|| board.clone())
        };
        if let Some(board) = moved {
            board.save(&self.shared.cfg.config_dir)?;
        }
        self.refresh_shortcuts();
        self.shared.apply_focus();
        self.touch_all(); // profils de chuchotement à ré-enregistrer
        if devices_changed {
            for t in &self.tabs {
                let _ = t.cmd.send(Cmd::ApplyAudio);
            }
        }
        Ok(())
    }

    /// Attend (10 s au plus) que l'utilisateur appuie sur une touche, un bouton de souris ou une combinaison, puis la
    /// relâche, et la signale par `UiEvent::KeyCaptured` (« V », « LControl+V »…). Échap annule.
    pub fn capture_key(&self) {
        let emit = self.shared.emit.clone();
        let _ = thread::Builder::new().name("riftcom-capture".into()).spawn(move || {
            let result = match SystemKeys::new() {
                None => KeyCaptureDto { key: None, message: Some("Impossible de lire le clavier sur ce système.".into()) },
                Some(mut src) => {
                    let key = ptt::capture_combo(&mut src, Duration::from_secs(10), Duration::from_millis(15), &AtomicBool::new(false));
                    let message = key.is_none().then(|| "Aucune touche choisie.".to_string());
                    KeyCaptureDto { key, message }
                }
            };
            emit(UiEvent::KeyCaptured(result));
        });
    }

    pub fn list_devices(&self) -> DevicesDto {
        let host = cpal::default_host();
        let names = |it: Result<Vec<cpal::Device>, _>| -> Vec<String> {
            it.map(|v: Vec<cpal::Device>| v.iter().filter_map(|d| d.name().ok()).filter(|n| audio::is_useful(n)).collect()).unwrap_or_default()
        };
        DevicesDto {
            inputs: names(host.input_devices().map(|i| i.collect())),
            outputs: names(host.output_devices().map(|i| i.collect())),
            default_input: host.default_input_device().and_then(|d| d.name().ok()),
            default_output: host.default_output_device().and_then(|d| d.name().ok()),
        }
    }

    /// État actuel (pour initialiser l'interface).
    pub fn state(&self) -> StateDto {
        match self.session() {
            Ok(s) => build_state(&self.tab().shared, &s),
            Err(_) => StateDto { master_volume: lock(&self.shared.settings).master_volume, ..StateDto::default() },
        }
    }

    pub fn shutdown(&self) {
        self.stop_mic_test();
        // Une question d'empreinte sans réponse bloquerait le superviseur : on la refuse pour pouvoir quitter tout de suite.
        for (i, t) in self.tabs.iter().enumerate() {
            self.trust_decision_for(i, false);
            let _ = t.cmd.send(Cmd::Shutdown);
        }
        for t in &self.tabs {
            if let Some(h) = lock(&t.thread).take() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ====================================================================== superviseur

/// Flux audio (leurs `Drop` arrêtent capture et lecture).
struct AudioRig {
    _input: Option<cpal::Stream>,
    _output: Option<cpal::Stream>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for AudioRig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

fn start_audio(session: &Arc<Session>, settings: &Settings, tabs: &Tabs) -> (AudioRig, Vec<String>) {
    *lock(&tabs.mic_test) = None; // le micro sert à la connexion
    let speakers = &tabs.speakers;
    let mut warnings = Vec::new();
    let stop = Arc::new(AtomicBool::new(false));
    let mut rig = AudioRig { _input: None, _output: None, stop: stop.clone(), worker: None };

    lock(&session.playout()).set_speakers(speakers.clone());
    match audio::pick_output(settings.output_device.as_deref()).and_then(|d| {
        let cfg = audio::output_config(&d)?;
        audio::start_playback(&d, &cfg, session.playout())
    }) {
        Ok(stream) => rig._output = Some(stream),
        Err(e) => warnings.push(format!("Sortie audio indisponible, tu ne pourras pas entendre : {e}")),
    }

    let input = audio::pick_input(settings.input_device.as_deref()).and_then(|d| {
        let cfg = audio::input_config(&d)?;
        let (ptx, prx) = mpsc::channel::<Vec<f32>>();
        let stream = audio::start_capture(&d, &cfg, ptx)?;
        let tx = session.transmitter(cfg.sample_rate().0, settings.vad, false)?;
        Ok((stream, prx, tx))
    });
    match input {
        Ok((stream, prx, mut tx)) => {
            tx.set_speakers(speakers.clone());
            rig._input = Some(stream);
            let stop = stop.clone();
            rig.worker = thread::Builder::new()
                .name("riftcom-mic".into())
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        if let Ok(chunk) = prx.recv_timeout(Duration::from_millis(200)) {
                            tx.feed(&chunk);
                        }
                    }
                })
                .ok();
        }
        Err(e) => {
            warnings.push(format!("Micro indisponible, tu es en écoute seule : {e}"));
            rig.worker = without_mic(session, stop);
        }
    }
    (rig, warnings)
}

/// Sans micro, personne ne donne la cadence à l'émetteur : on lui fournit du silence, seulement pendant un son du soundboard.
fn without_mic(session: &Arc<Session>, stop: Arc<AtomicBool>) -> Option<JoinHandle<()>> {
    let controls = session.tx_controls();
    let mut tx = session.transmitter(riftcom_client::codec::SAMPLE_RATE, controls.vad(), false).ok()?;
    tx.set_no_mic();
    let silence = [0f32; riftcom_client::codec::FRAME];
    let body = move || {
        let mut next = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            if controls.sound_active() || tx.is_speaking() {
                tx.feed(&silence);
                next += Duration::from_millis(20);
                thread::sleep(next.saturating_duration_since(Instant::now()));
            } else {
                thread::sleep(Duration::from_millis(20));
                next = Instant::now();
            }
        }
    };
    thread::Builder::new().name("riftcom-sans-micro".into()).spawn(body).ok()
}

/// Ce qu'on rétablit après une reconnexion automatique.
struct Restore {
    channel: Option<u32>,
    passwords: HashMap<u32, String>,
    muted: bool,
    deafened: bool,
}

struct Reconnect {
    req: ConnectRequest,
    attempt: u32,
    next_try: Instant,
    restore: Restore,
}

struct Running {
    session: Arc<Session>,
    rig: Option<AudioRig>,
    _ptt: Option<PttWatcher>,
    controls: Arc<TxControls>,
    req: ConnectRequest,
    restore: Option<Restore>,
    /// Reconnexion automatique : le message d'arrivée n'est pas remontré.
    resumed: bool,
    gate: Gate,
    /// Mots de passe des salons protégés où l'on est entré.
    passwords: HashMap<u32, String>,
    prev_users: HashMap<u32, (String, u32)>,
    last_speaking: HashSet<u32>,
    last_self_speaking: bool,
    last_whisperers: Vec<(u32, bool)>,
    /// Sessions dont le volume retenu a déjà été rétabli.
    volumes_applied: HashSet<u32>,
    last_state_emit: Instant,
    last_mic_emit: Instant,
    last_periodic: Instant,
    /// Profils de chuchotement déjà enregistrés sur le serveur (index = numéro − 1).
    whisper_sent: Vec<Option<(bool, Vec<WhisperTarget>)>>,
    whisper_status: Vec<WhisperStatusDto>,
    /// Dernière annonce forcée entendue (pour le bandeau).
    announce: Option<(u32, Instant)>,
    last_announce_shown: Option<u32>,
    last_whisper_slot: u8,
}

enum Outcome {
    Connected(Box<Running>),
    /// Échec qui peut passer (réseau, serveur plein) : on réessaiera en cas de reconnexion.
    Retry(String),
    /// Échec définitif (mot de passe, identité du serveur, saisie invalide).
    Fatal(String),
}

fn empty_state(shared: &Shared) -> UiEvent {
    UiEvent::State(StateDto { master_volume: lock(&shared.settings).master_volume, ..StateDto::default() })
}

fn supervisor(shared: Arc<Shared>, rx: Receiver<Cmd>) {
    let mut running: Option<Running> = None;
    let mut reconnect: Option<Reconnect> = None;
    loop {
        shared.tabs.live[shared.tab].store(running.is_some() || reconnect.is_some(), Ordering::Relaxed);
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(Cmd::Connect(req)) => {
                reconnect = None;
                if let Some(r) = running.take() {
                    teardown(&shared, r, Some("Déconnecté."));
                }
                match do_connect(&shared, req, None) {
                    Outcome::Connected(r) => running = Some(*r),
                    Outcome::Retry(m) | Outcome::Fatal(m) => status(&shared, "disconnected", m),
                }
            }
            Ok(Cmd::Disconnect) => {
                if reconnect.take().is_some() {
                    status(&shared, "disconnected", "Déconnecté.");
                    (shared.emit)(empty_state(&shared));
                }
                if let Some(r) = running.take() {
                    play(&shared, &r, SoundKind::Disconnect);
                    teardown(&shared, r, Some("Déconnecté."));
                }
            }
            Ok(Cmd::ApplyAudio) => {
                if let Some(r) = running.as_mut() {
                    r.rig = None; // arrête l'ancien avant d'ouvrir le nouveau
                    if shared.cfg.audio {
                        let settings = lock(&shared.settings).clone();
                        let (rig, warnings) = start_audio(&r.session, &settings, &shared.tabs);
                        for w in warnings {
                            (shared.emit)(UiEvent::Notice(w));
                        }
                        r.rig = Some(rig);
                    }
                }
            }
            Ok(Cmd::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        // Session en cours : événements, état ; liaison perdue -> reconnexion automatique.
        let (lost, kicked) = match running.as_mut() {
            Some(r) => {
                let kicked = pump(&shared, r);
                watch_board(&shared, r);
                if let Some(kind) = r.gate.due(Instant::now()) {
                    play(&shared, r, kind);
                }
                (r.session.is_lost(), kicked)
            }
            None => (false, None),
        };
        // Exclu par le serveur : session terminée, et surtout pas de reconnexion automatique.
        if let Some(message) = kicked {
            if let Some(r) = running.take() {
                play(&shared, &r, SoundKind::Disconnect);
                teardown(&shared, r, Some(&message));
            }
            continue;
        }
        if lost {
            if let Some(r) = running.take() {
                play(&shared, &r, SoundKind::Disconnect);
                let restore = Restore {
                    channel: r.session.snapshot().current_channel(),
                    passwords: r.passwords.clone(),
                    muted: r.session.is_muted(),
                    deafened: r.session.is_deafened(),
                };
                let req = r.req.clone();
                teardown(&shared, r, None);
                let delay = RECONNECT_DELAYS_S[0];
                status(&shared, "reconnecting", format!("Connexion perdue. Nouvelle tentative dans {delay} s…"));
                reconnect = Some(Reconnect { req, attempt: 0, next_try: Instant::now() + Duration::from_secs(delay), restore });
            }
        }

        // Tentative de reconnexion due ?
        let due = reconnect.as_ref().is_some_and(|rc| Instant::now() >= rc.next_try);
        if due {
            let mut rc = reconnect.take().expect("reconnexion en cours");
            status(&shared, "reconnecting", "Reconnexion en cours…");
            let restore = Restore {
                channel: rc.restore.channel,
                passwords: rc.restore.passwords.clone(),
                muted: rc.restore.muted,
                deafened: rc.restore.deafened,
            };
            match do_connect(&shared, rc.req.clone(), Some(restore)) {
                Outcome::Connected(r) => running = Some(*r),
                Outcome::Retry(m) => {
                    rc.attempt += 1;
                    let delay = RECONNECT_DELAYS_S[(rc.attempt as usize).min(RECONNECT_DELAYS_S.len() - 1)];
                    rc.next_try = Instant::now() + Duration::from_secs(delay);
                    status(&shared, "reconnecting", format!("{m} Nouvelle tentative dans {delay} s… (essai {})", rc.attempt + 1));
                    reconnect = Some(rc);
                }
                Outcome::Fatal(m) => {
                    status(&shared, "disconnected", m);
                    (shared.emit)(empty_state(&shared));
                }
            }
        }
    }
    if let Some(r) = running.take() {
        teardown(&shared, r, Some("Déconnecté."));
    }
}

fn status(shared: &Shared, phase: &str, message: impl Into<String>) {
    (shared.emit)(UiEvent::Status(StatusDto { phase: phase.into(), message: message.into() }));
}

/// Établit une session. `restore` : `Some` pour une reconnexion automatique (pas de message « Connexion à… »,
/// et l'état précédent sera rétabli une fois l'état initial reçu).
fn do_connect(shared: &Arc<Shared>, req: ConnectRequest, restore: Option<Restore>) -> Outcome {
    let fresh = restore.is_none();
    let address = req.address.trim().to_string();
    let nick = req.nick.trim().to_string();
    if address.is_empty() {
        return Outcome::Fatal("Indique l'adresse du serveur.".into());
    }
    if nick.is_empty() {
        return Outcome::Fatal("Choisis un pseudo.".into());
    }
    if fresh {
        status(shared, "connecting", format!("Connexion à {address}…"));
        let mut s = lock(&shared.settings);
        s.nick = nick.clone();
        s.address = address.clone();
        let _ = s.save(&shared.cfg.config_dir);
    }

    let known = KnownServers::at(shared.cfg.config_dir.join("known_servers.txt"));
    let trust = |host: &str, key: &[u8; 32]| -> bool {
        let fp = fingerprint(key);
        let (kind, expected) = match known.check(host, &fp) {
            Trust::Known => return true,
            Trust::Unknown => ("unknown", None),
            Trust::Mismatch { expected } => ("mismatch", Some(expected)),
        };
        let (tx, rx) = mpsc::channel();
        *lock(&shared.trust_reply) = Some(tx); // posé AVANT d'avertir l'interface : pas de réponse perdue
        (shared.emit)(UiEvent::Trust(TrustPrompt { host: host.into(), fingerprint: fp.clone(), kind: kind.into(), expected }));
        let accepted = rx.recv_timeout(TRUST_TIMEOUT).unwrap_or(false);
        *lock(&shared.trust_reply) = None;
        if accepted {
            let saved = if kind == "unknown" { known.remember(host, &fp) } else { known.replace(host, &fp) };
            if let Err(e) = saved {
                (shared.emit)(UiEvent::Notice(format!("Impossible de mémoriser l'empreinte : {e}")));
            }
        }
        accepted
    };
    // Même serveur qu'un autre onglet : il faut le droit d'être connecté deux fois, et jamais plus de deux. Vérifié avant
    // d'envoyer quoi que ce soit, sinon le serveur fermerait une autre connexion.
    let others: Vec<_> = (0..TABS).filter(|t| *t != shared.tab).filter_map(|t| shared.tabs.session(t)).collect();
    let mut refused = None;
    let mut trust = |host: &str, key: &[u8; 32]| -> bool {
        let there: Vec<_> = others.iter().filter(|o| o.server_fingerprint() == fingerprint(key)).collect();
        refused = if there.len() >= PER_SERVER {
            Some("Tu as déjà deux connexions à ce serveur : c'est le maximum.")
        } else if there.iter().any(|o| !o.snapshot().can(perm::DOUBLE_CONNECTION)) {
            Some("Tu es déjà connecté à ce serveur dans un autre onglet, et ton rôle n'y autorise pas la connexion en double.")
        } else {
            None
        };
        refused.is_none() && trust(host, key)
    };

    let identity = match identity_store::load_or_create(&shared.cfg.config_dir.join("identity.key")) {
        Ok(i) => i,
        Err(e) => return Outcome::Fatal(format!("Identité illisible : {e}")),
    };
    let conn = match net::connect(&address, &nick, 0, &req.password, &identity, &req.token, &mut trust) {
        Ok(c) => c,
        Err(ConnectError::Untrusted) if refused.is_some() => return Outcome::Fatal(refused.unwrap_or_default().into()),
        Err(e) => {
            let retryable = matches!(e, ConnectError::Io(_) | ConnectError::Timeout(_) | ConnectError::Denied(DenyReason::ServerFull));
            let msg = format!("Connexion impossible : {e}");
            return if retryable && !fresh { Outcome::Retry(msg) } else { Outcome::Fatal(msg) };
        }
    };
    let session = match Session::start(conn, false) {
        Ok(s) => Arc::new(s),
        Err(e) => return Outcome::Fatal(format!("Connexion impossible : {e}")),
    };

    let settings = lock(&shared.settings).clone();
    session.tx_controls().set_vad(settings.vad);
    session.tx_controls().set_gain_percent(settings.mic_gain);
    session.tx_controls().set_noise_suppression(settings.noise_suppression);
    session.set_master_volume(settings.master_volume);
    // Avant d'ouvrir le micro : s'il parle dans un autre onglet, rien ne doit partir d'ici, même un instant.
    {
        let mut focus = lock(&shared.tabs.focus);
        shared.tabs.live[shared.tab].store(true, Ordering::Relaxed);
        if focus.view == shared.tab {
            focus.active = shared.tab;
        }
    }
    *lock(&shared.server_label) = address.clone();
    shared.set_session(Some(session.clone()));
    let (rig, ptt) = if shared.cfg.audio {
        let (rig, warnings) = start_audio(&session, &settings, &shared.tabs);
        for w in warnings {
            (shared.emit)(UiEvent::Notice(w));
        }
        let notice_emit = shared.emit.clone();
        let wants_ptt = lock(&shared.ptt_key).is_some() || !lock(&shared.shortcuts).is_empty();
        let shortcut_session = session.clone();
        let shortcut_shared = shared.clone();
        let wants_keys = wants_ptt || !lock(&shared.whisper_keys).is_empty();
        if wants_keys && ptt::keys_are_limited() && !ptt::system_shortcuts() {
            (shared.emit)(UiEvent::Notice(ptt::LIMITED_KEYS.into()));
        }
        let refused_emit = shared.emit.clone();
        let watcher = Some(PttWatcher::spawn(
            move || SystemKeys::watching(move |text| refused_emit(UiEvent::Notice(text.into()))).map(|s| Box::new(s) as Box<dyn KeySource>),
            move || {
                if wants_ptt {
                    notice_emit(UiEvent::Notice("Push-to-talk et raccourcis indisponibles : le clavier ne peut pas être lu sur ce système.".into()));
                }
            },
            shared.ptt_key.clone(),
            shared.whisper_keys.clone(),
            shared.shortcuts.clone(),
            move |sc| {
                if let ptt::Shortcut::SwitchTab = sc {
                    switch_tab(&shortcut_shared);
                    return;
                }
                if !shortcut_shared.is_active() {
                    return; // l'onglet actif s'en charge
                }
                match sc {
                    ptt::Shortcut::SwitchTab => {}
                    ptt::Shortcut::ToggleMute => shortcut_session.set_muted(!shortcut_session.is_muted()),
                    ptt::Shortcut::ToggleDeafen => shortcut_session.set_deafened(!shortcut_session.is_deafened()),
                    ptt::Shortcut::Sound(row, col) => {
                        // Sans le droit, la touche ne fait rien (elle peut servir ailleurs sur ce serveur).
                        if shortcut_session.snapshot().can(perm::SOUNDBOARD) {
                            if let Err(e) = play_pad(&shortcut_shared, &shortcut_session, row, col, false) {
                                (shortcut_shared.emit)(UiEvent::Notice(e));
                            }
                        }
                        return;
                    }
                }
                shortcut_shared.dirty.store(true, Ordering::Relaxed);
            },
            session.tx_controls(),
            PTT_POLL,
        ));
        (Some(rig), watcher)
    } else {
        let stop = Arc::new(AtomicBool::new(false));
        let worker = without_mic(&session, stop.clone());
        (Some(AudioRig { _input: None, _output: None, stop, worker }), None)
    };
    *lock(&shared.pending_channel_pw) = None;
    status(shared, "connected", format!("Connecté à {address}"));

    let now = Instant::now();
    let mut r = Running {
        controls: session.tx_controls(),
        session,
        rig,
        _ptt: ptt,
        req: ConnectRequest { address, nick, password: req.password, token: String::new() },
        restore,
        passwords: HashMap::new(),
        resumed: !fresh,
        gate: Gate::default(),
        prev_users: HashMap::new(),
        last_speaking: HashSet::new(),
        last_self_speaking: false,
        last_whisperers: Vec::new(),
        volumes_applied: HashSet::new(),
        last_state_emit: now - STATE_THROTTLE,
        last_mic_emit: now,
        last_periodic: now,
        whisper_sent: vec![None; 8],
        whisper_status: Vec::new(),
        announce: None,
        last_announce_shown: None,
        last_whisper_slot: 0,
    };
    *lock(&shared.tabs.requests[shared.tab]) = Some(r.req.clone());
    emit_state(shared, &mut r);
    Outcome::Connected(Box::new(r))
}

/// Ferme la session. `message` : `Some` pour informer l'interface (déconnexion définitive),
/// `None` pour une fermeture silencieuse (une reconnexion automatique suit).
fn teardown(shared: &Arc<Shared>, r: Running, message: Option<&str>) {
    if lock(&shared.board_playing).is_some_and(|(tab, ..)| tab == shared.tab) {
        stop_board(shared, Some(&r.session));
    }
    shared.set_session(None);
    *lock(&shared.tabs.requests[shared.tab]) = None;
    let Running { session, rig, .. } = r;
    drop(rig); // arrête audio et thread micro
    session.shutdown();
    if let Some(m) = message {
        status(shared, "disconnected", m);
        (shared.emit)(empty_state(shared));
    }
}

// ====================================================================== état et événements

fn build_state(shared: &Shared, session: &Session) -> StateDto {
    let st = session.snapshot();
    let speaking = session.speaking();
    let self_speaking = session.tx_controls().is_speaking();
    let whisperers: HashMap<u32, bool> = session.whisperers().into_iter().collect();
    let playout = session.playout();
    let playout = lock(&playout);
    let channels = st
        .channels
        .values()
        .map(|c| ChannelDto {
            id: c.id,
            parent: (c.parent != NO_PARENT).then_some(c.parent),
            name: c.name.clone(),
            max_users: c.max_users,
            bitrate_kbps: c.bitrate_kbps,
            has_password: c.has_password,
            restricted: c.restricted,
            position: c.position,
            is_default: c.is_default,
            access_groups: st.channel_access.get(&c.id).cloned().unwrap_or_default(),
        })
        .collect();
    let users = st
        .users
        .values()
        .map(|u| {
            let pref = playout.user_pref(u.session);
            UserDto {
                session: u.session,
                uid: crate::settings::uid_to_hex(u.uid),
                nick: u.nick.clone(),
                channel: u.channel,
                muted: if u.session == st.me { session.is_muted() } else { u.muted },
                deafened: if u.session == st.me { session.is_deafened() } else { u.deafened },
                speaking: if u.session == st.me { self_speaking } else { speaking.contains(&u.session) },
                whisper: whisperers.get(&u.session).map_or("", |&forced| whisper_label(forced)),
                volume: (pref.gain * 100.0).round() as u32,
                local_muted: pref.muted,
                loss_percent: playout.loss_percent(u.session),
                groups: u.groups.clone(),
                silenced: st.silenced.contains(&u.session),
                muted_you: st.muted_by.contains(&u.session),
                avatar: st.avatars.get(&u.session).map(crate::avatars::hash_to_hex).unwrap_or_default(),
            }
        })
        .collect();
    StateDto {
        connected: true,
        server: lock(&shared.server_label).clone(),
        server_fingerprint: session.server_fingerprint().to_string(),
        server_version: st.server_version.clone(),
        server_profile: st.server_profile.as_ref().map(|p| {
            let hex = |h: &riftcom_protocol::AvatarHash| if *h == riftcom_protocol::NO_AVATAR { String::new() } else { crate::avatars::hash_to_hex(h) };
            ServerProfileDto { name: p.name.clone(), icon: hex(&p.icon), banner: hex(&p.banner), link: p.link.clone(), slots: p.slots, reserved: p.reserved }
        }),
        me: st.me,
        current_channel: st.current_channel(),
        channels,
        users,
        bans: st
            .bans
            .iter()
            .map(|b| BanDto { uid: crate::settings::uid_to_hex(b.uid), nick: b.nick.clone(), reason: b.reason.clone(), by: b.by.clone(), at: b.at })
            .collect(),
        muted: session.is_muted(),
        deafened: session.is_deafened(),
        rtt_ms: session.rtt_ms(),
        avg_loss_percent: playout.average_loss_percent(),
        master_volume: (playout.master() * 100.0).round() as u32,
        groups: {
            let mut g: Vec<GroupDto> = st
                .groups
                .values()
                .map(|g| GroupDto { name: g.name.clone(), display: g.display.clone(), color: g.color.clone(), priority: g.priority, permissions: st.group_perms.get(&g.name).cloned().unwrap_or_default() })
                .collect();
            g.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.name.cmp(&b.name)));
            g
        },
        my_groups: st.my_groups.clone(),
        permissions: st.my_permissions.iter().cloned().collect(),
        my_priority: st.my_priority(),
        announcement: None,
        whispering: None,
        whispers: Vec::new(),
        welcome: st.welcome.as_ref().map(|(popup, text)| {
            let text = if st.my_permissions.contains(perm::EDIT_WELCOME) { text.clone() } else { String::new() };
            WelcomeDto { popup: *popup, text }
        }),
    }
}

/// Valeur de `UserDto::whisper`.
fn whisper_label(forced: bool) -> &'static str {
    if forced { "announce" } else { "whisper" }
}

const ANNOUNCE_LINGER: Duration = Duration::from_millis(2500);

/// Envoie au serveur les profils qui ont changé (nouveaux destinataires en ligne, droits modifiés, réglages…).
fn sync_whispers(shared: &Shared, r: &mut Running) {
    let settings = lock(&shared.settings).clone();
    let st = r.session.snapshot();
    let fingerprint = r.session.server_fingerprint().to_string();
    let (may_whisper, may_force) = (st.can(perm::WHISPER), st.can(perm::WHISPER_FORCED));
    let mut status = Vec::new();
    for i in 0..8usize {
        let wanted = settings.whisper_profiles.get(i).and_then(|p| {
            let targets = crate::targets::resolve(p, &fingerprint, &st);
            (may_whisper && !targets.is_empty()).then(|| (p.forced && may_force, targets))
        });
        if wanted != r.whisper_sent[i] {
            match &wanted {
                Some((forced, targets)) => r.session.set_whisper(i as u8 + 1, *forced, targets.clone()),
                None => r.session.set_whisper(i as u8 + 1, false, Vec::new()),
            }
            r.whisper_sent[i] = wanted;
        }
        if let Some(p) = settings.whisper_profiles.get(i) {
            status.push(WhisperStatusDto { slot: i as u8 + 1, name: p.name.clone(), forced: p.forced && may_force, key: p.key.clone(), active: r.whisper_sent[i].is_some() });
        }
    }
    r.whisper_status = status;
}

/// Reconnaît les destinataires des profils (anciens profils par nom, pseudos et noms de salons changés) et enregistre les
/// réglages si quelque chose a bougé. Ne fait rien tant que l'état initial du serveur n'est pas complet.
fn refresh_whisper_targets(shared: &Shared, r: &Running) {
    let st = r.session.snapshot();
    if !st.synced {
        return;
    }
    let fingerprint = r.session.server_fingerprint().to_string();
    let snapshot = {
        let mut settings = lock(&shared.settings);
        crate::targets::refresh(&mut settings, &fingerprint, &st).then(|| settings.clone())
    };
    if let Some(settings) = snapshot {
        let _ = settings.save(&shared.cfg.config_dir); // échec d'écriture : sans gravité, ce sera refait
        (shared.emit)(UiEvent::SettingsChanged);
    }
}

/// Rétablit le volume retenu de chaque personne qui vient d'apparaître (à notre connexion ou à son retour).
fn restore_volumes(shared: &Shared, r: &mut Running) {
    let st = r.session.snapshot();
    r.volumes_applied.retain(|s| st.users.contains_key(s));
    let volumes = lock(&shared.volumes);
    for u in st.users.values() {
        if u.session != st.me && r.volumes_applied.insert(u.session) {
            if let Some(percent) = volumes.get(r.session.server_fingerprint(), u.uid) {
                r.session.set_user_volume(u.session, percent);
            }
        }
    }
}

fn current_announcement(r: &Running, state: &StateDto) -> Option<AnnouncementDto> {
    let (session, at) = r.announce?;
    if at.elapsed() >= ANNOUNCE_LINGER {
        return None;
    }
    let user = state.users.iter().find(|u| u.session == session);
    let role = user.and_then(|u| state.groups.iter().find(|g| u.groups.contains(&g.name)).cloned());
    Some(AnnouncementDto { session, nick: user.map_or_else(|| "?".to_string(), |u| u.nick.clone()), role })
}

impl Running {
    /// Profil de chuchotement en cours : sa touche est tenue, ou un son du soundboard part vers lui.
    fn whisper_slot(&self) -> u8 {
        let held = if self.controls.is_paused() { 0 } else { self.controls.whisper_slot() };
        if held != 0 { held } else { self.controls.sending_slot() }
    }

    /// Nom de ce profil.
    fn controls_slot_name(&self, shared: &Shared) -> Option<String> {
        let slot = self.whisper_slot() as usize;
        (slot != 0).then(|| lock(&shared.settings).whisper_profiles.get(slot - 1).map(|p| p.name.clone())).flatten()
    }
}

fn emit_state(shared: &Shared, r: &mut Running) {
    r.session.apply_channel_bitrate();
    shared.apply_focus(); // j'ai pu changer de salon
    refresh_whisper_targets(shared, r);
    restore_volumes(shared, r);
    let mut state = build_state(shared, &r.session);
    sync_whispers(shared, r);
    state.whispers = r.whisper_status.clone();
    state.announcement = current_announcement(r, &state);
    state.whispering = r.controls_slot_name(shared);
    let slot = r.whisper_slot();
    if slot != 0 && r.controls.is_speaking() {
        let forced = r.whisper_status.iter().any(|w| w.slot == slot && w.forced);
        if let Some(u) = state.users.iter_mut().find(|u| u.session == state.me) {
            u.whisper = whisper_label(forced);
        }
    }
    {
        let mut pending = lock(&shared.pending_channel_pw);
        if let Some((id, pw)) = pending.clone() {
            if state.current_channel == Some(id) {
                r.passwords.insert(id, pw);
                *pending = None;
            }
        }
    }
    r.prev_users = state.users.iter().map(|u| (u.session, (u.nick.clone(), u.channel))).collect();
    r.last_state_emit = Instant::now();
    (shared.emit)(UiEvent::State(state));
}

/// Joue une case du soundboard. Le serveur ne distingue pas ces sons d'une voix : c'est ici que le droit est exigé.
fn play_pad(shared: &Shared, session: &Session, row: u8, col: u8, solo: bool) -> Result<(), String> {
    let st = session.snapshot();
    if !st.can(perm::SOUNDBOARD) {
        return Err("Tu n'as pas la permission d'utiliser le soundboard.".into());
    }
    let pad = lock(&shared.board).pad(row, col).cloned().ok_or("Cette case est vide.")?;
    if !solo {
        if st.silenced.contains(&st.me) {
            return Err("Un administrateur t'a réduit au silence : le son ne serait entendu par personne.".into());
        }
        if session.is_muted() {
            return Err("Ton micro est coupé : rétablis-le pour envoyer un son.".into());
        }
        if pad.dest == DEST_NONE {
            return Err(format!("Choisis d'abord la destination de « {} ».", pad.name));
        }
        if pad.dest != 0 {
            if !st.can(perm::WHISPER) {
                return Err("Tu n'as pas la permission de chuchoter.".into());
            }
            let settings = lock(&shared.settings);
            let profile = settings.whisper_profiles.get(pad.dest as usize - 1).ok_or_else(|| format!("Choisis d'abord la destination de « {} ».", pad.name))?;
            if crate::targets::resolve(profile, session.server_fingerprint(), &st).is_empty() {
                return Err(format!("Aucun destinataire du profil « {} » n'est présent sur ce serveur.", profile.name));
            }
        }
    }
    let samples = Arc::new(soundboard::samples(&shared.cfg.config_dir, &pad)?);
    let long = !solo && soundboard::is_long(samples.len());
    if long && !st.can(perm::LONG_SOUNDS) {
        return Err(format!("« {} » dépasse 30 secondes : ton rôle sur ce serveur n'a pas le droit « Sons longs ».", pad.name));
    }
    let seconds = soundboard::seconds(samples.len());
    let mut playing = lock(&shared.board_playing);
    if let Some(before) = playing.and_then(|(tab, ..)| shared.tabs.session(tab)) {
        silence_board(&before); // un seul son à la fois, même lancé depuis un autre onglet
    }
    lock(&session.playout()).set_board_sound(Some(samples.clone()));
    if !solo {
        session.tx_controls().start_sound(samples, pad.dest, pad.cut_mic);
    }
    *playing = Some((shared.tab, !solo, Instant::now() + Duration::from_secs_f32(seconds), long));
    (shared.emit)(UiEvent::Sound(Some(SoundPlayingDto { row, col, solo, seconds })));
    Ok(())
}

fn silence_board(session: &Session) {
    session.tx_controls().stop_sound();
    lock(&session.playout()).set_board_sound(None);
}

/// Arrête le son en cours, dans quelque onglet que ce soit. `session` : celle qui le joue, si elle est déjà connue.
fn stop_board(shared: &Shared, session: Option<&Session>) {
    let mut playing = lock(&shared.board_playing);
    let Some((tab, ..)) = playing.take() else { return };
    match session {
        Some(s) => silence_board(s),
        None => {
            if let Some(s) = shared.tabs.session(tab) {
                silence_board(&s);
            }
        }
    }
    (shared.emit)(UiEvent::Sound(None));
}

/// Raccourci : le micro passe à l'onglet connecté suivant, dans l'ordre affiché.
fn switch_tab(shared: &Shared) {
    let tabs = &shared.tabs;
    // Chaque connexion surveille le clavier : une seule répond, sinon on ferait l'aller-retour.
    if (0..shared.tab).any(|t| tabs.session(t).is_some()) {
        return;
    }
    let now = {
        let mut focus = lock(&tabs.focus);
        let from = focus.order.iter().position(|t| *t == focus.active).unwrap_or(0);
        let live = |t: &usize| *t != focus.active && tabs.live[*t].load(Ordering::Relaxed);
        let Some(next) = focus.order.iter().copied().cycle().skip(from + 1).take(focus.order.len()).find(live) else { return };
        focus.active = next;
        next
    };
    shared.apply_focus();
    (shared.emit)(UiEvent::TabSwitched(now));
}

/// Fin d'un son : terminé, arrêté par le micro coupé, ou droit retiré entre-temps.
fn watch_board(shared: &Shared, r: &Running) {
    let Some((tab, sent, end, long)) = *lock(&shared.board_playing) else { return };
    if tab != shared.tab {
        return; // son onglet s'en occupe
    }
    let over = Instant::now() >= end;
    // Un son envoyé suit l'horloge de la carte son : on attend qu'il soit vraiment parti (avec une limite, si elle s'est arrêtée).
    let done = if sent { !r.controls.sound_active() && over || Instant::now() >= end + Duration::from_secs(2) } else { over };
    let cut = sent && (r.session.is_muted() || (!r.controls.sound_active() && !over && Instant::now() + Duration::from_millis(500) < end));
    let st = r.session.snapshot();
    if done || cut || !st.can(perm::SOUNDBOARD) || long && !st.can(perm::LONG_SOUNDS) {
        stop_board(shared, Some(&r.session));
    }
}

/// Joue le son de cet événement, s'il est activé et que le casque n'est pas coupé.
fn play(shared: &Shared, r: &Running, kind: SoundKind) {
    // Même salon dans les deux onglets : l'autre joue déjà ce son (sauf une déconnexion, qui ne concerne que celui-ci).
    let doubled = shared.tabs.same_place[shared.tab].load(Ordering::Relaxed) && kind != SoundKind::Disconnect;
    if r.session.is_deafened() || doubled {
        return;
    }
    let (sounds, device) = {
        let s = lock(&shared.settings);
        (s.sounds.clone(), s.output_device.clone())
    };
    if !sounds.event(kind).on || sounds.volume == 0 {
        return;
    }
    *lock(&shared.played).entry(kind).or_default() += 1;
    if shared.cfg.audio {
        shared.player.play(sounds::samples_for(&shared.cfg.config_dir, &sounds, kind), device);
    }
}

fn system(shared: &Shared, text: String, channel: Option<u32>) {
    (shared.emit)(UiEvent::System { text, channel, at: unix_now() });
}

/// Après une reconnexion automatique : retour dans le salon d'avant et états muet/sourd d'avant.
fn restore_after_reconnect(shared: &Shared, r: &mut Running) {
    let Some(rs) = r.restore.take() else { return };
    let mut channel_for_log = r.session.snapshot().current_channel();
    if let Some(ch) = rs.channel {
        if Some(ch) != channel_for_log {
            let pw = rs.passwords.get(&ch).cloned().unwrap_or_default();
            r.session.join_channel_with_password(ch, &pw);
        }
        channel_for_log = Some(ch);
    }
    r.passwords = rs.passwords;
    if rs.deafened {
        r.session.set_deafened(true);
    } else if rs.muted {
        r.session.set_muted(true);
    }
    system(shared, "Connexion rétablie.".to_string(), channel_for_log);
}

/// Retient le nom et les images du serveur, et lui demande celles qui manquent.
fn remember_server(shared: &Shared, r: &Running) {
    if let Some(p) = r.session.snapshot().server_profile {
        for hash in crate::servers::remember(&shared.cfg.config_dir, &r.req.address, &p, unix_now()) {
            r.session.request_avatar(hash);
        }
    }
}

/// Traite les événements du serveur. Renvoie un message si le serveur a exclu cet utilisateur.
fn pump(shared: &Shared, r: &mut Running) -> Option<String> {
    let mut kicked = None;
    let mut changed = shared.dirty.swap(false, Ordering::Relaxed);
    if r.restore.is_some() && r.session.snapshot().synced {
        restore_after_reconnect(shared, r);
        changed = true;
    }
    while let Some(ev) = r.session.next_event(Duration::ZERO) {
        let st = r.session.snapshot();
        let me = st.me;
        match ev {
            Event::BansChanged | Event::WelcomeChanged => changed = true,
            Event::ServerProfileChanged => {
                changed = true;
                remember_server(shared, r);
            }
            Event::TokenCreated { group, token } => (shared.emit)(UiEvent::TokenCreated { group, token }),
            Event::ChannelsExported { json } => (shared.emit)(UiEvent::ChannelsExported { json }),
            Event::ChannelsImported { ok, text } => (shared.emit)(UiEvent::ChannelsImported { ok, text }),
            Event::AvatarChanged { session, hash } => {
                changed = true;
                if let Some(h) = hash {
                    if crate::avatars::has_cached(&shared.cfg.config_dir, &h) {
                        (shared.emit)(UiEvent::Avatar(crate::avatars::hash_to_hex(&h)));
                    } else {
                        r.session.request_avatar(h);
                    }
                }
                let _ = session;
            }
            Event::AvatarReceived { hash, data } => {
                if st.server_profile.as_ref().is_some_and(|p| p.icon == hash || p.banner == hash) {
                    crate::servers::store(&shared.cfg.config_dir, &hash, &data);
                } else {
                    crate::avatars::store_cached(&shared.cfg.config_dir, &hash, &data);
                }
                (shared.emit)(UiEvent::Avatar(crate::avatars::hash_to_hex(&hash)));
            }
            Event::Synced => {
                changed = true;
                remember_server(shared, r);
                // Mon avatar est renvoyé à chaque connexion (le serveur ne garde rien).
                if let Some(data) = crate::avatars::load_own(&shared.cfg.config_dir) {
                    r.session.set_avatar(&data);
                }
                if let Some(ch) = st.current_channel() {
                    system(shared, format!("Vous avez rejoint le salon « {} ».", st.channel_name(ch)), Some(ch));
                }
                r.gate.event(SoundKind::Enter, Instant::now());
                if let Some((popup, text)) = st.welcome.clone().filter(|(_, t)| !t.is_empty() && !r.resumed) {
                    let nick = st.nick_of(me);
                    let text = text.replace("{pseudo}", &nick).replace("{nick}", &nick);
                    (shared.emit)(UiEvent::Welcome { popup, text, server: r.req.address.clone(), channel: st.current_channel(), at: unix_now() });
                }
            }
            Event::ChannelsChanged => changed = true,
            Event::UserJoined { session, nick, channel } => {
                changed = true;
                r.prev_users.insert(session, (nick.clone(), channel));
                let mine = st.users.get(&session).is_some_and(|u| Some(u.uid) == st.users.get(&me).map(|m| m.uid)); // mon autre onglet
                if !mine && st.current_channel() == Some(channel) {
                    r.gate.event(SoundKind::Join, Instant::now());
                }
                system(shared, format!("{nick} s'est connecté dans « {} ».", st.channel_name(channel)), Some(channel));
            }
            Event::UserLeft { session, nick } => {
                changed = true;
                let ch = r.prev_users.remove(&session).map(|(_, c)| c);
                if ch.is_some() && ch == st.current_channel() {
                    r.gate.event(SoundKind::Leave, Instant::now());
                }
                system(shared, format!("{nick} s'est déconnecté."), ch);
            }
            Event::UserMoved { session, nick, channel } => {
                changed = true;
                let name = st.channel_name(channel);
                // Retenu tout de suite : deux déplacements rapprochés partent chacun du bon salon.
                let old = r.prev_users.insert(session, (nick.clone(), channel)).map(|(_, c)| c);
                let mine = st.current_channel();
                let my_other = session != me && st.users.get(&session).is_some_and(|u| Some(u.uid) == st.users.get(&me).map(|m| m.uid));
                if session == me {
                    r.gate.event(SoundKind::Enter, Instant::now());
                } else if my_other {
                    // Ma deuxième connexion : je sais bien que je bouge.
                } else if mine == Some(channel) {
                    r.gate.event(SoundKind::Join, Instant::now());
                } else if old.is_some() && old == mine {
                    r.gate.event(SoundKind::Leave, Instant::now());
                }
                if session == me {
                    system(shared, format!("Vous avez rejoint le salon « {name} »."), Some(channel));
                } else {
                    if let Some(old) = old {
                        system(shared, format!("{nick} est parti vers « {name} »."), Some(old));
                        system(shared, format!("{nick} est arrivé de « {} ».", st.channel_name(old)), Some(channel));
                    } else {
                        system(shared, format!("{nick} est arrivé dans « {name} »."), Some(channel));
                    }
                }
            }
            Event::UserState { session, nick, muted, deafened } => {
                changed = true;
                if session != me {
                    let what = if deafened { "a coupé son casque" } else if muted { "a coupé son micro" } else { "est de retour" };
                    system(shared, format!("{nick} {what}."), st.users.get(&session).map(|u| u.channel));
                }
            }
            Event::MutedByUser { session, nick, on } => {
                changed = true;
                let what = if on { "a coupé votre son de son côté." } else { "a rétabli votre son." };
                system(shared, format!("{nick} {what}"), st.users.get(&session).map(|u| u.channel));
            }
            Event::UserSilenced { session, nick, on } => {
                changed = true;
                let what = if on { "a été réduit au silence par un administrateur" } else { "peut de nouveau parler" };
                let who = if session == me { "Vous".to_string() } else { nick };
                let what = if session == me { if on { "avez été réduit au silence par un administrateur" } else { "pouvez de nouveau parler" } } else { what };
                system(shared, format!("{who} {what}."), st.users.get(&session).map(|u| u.channel));
            }
            Event::Chat(m) => {
                (shared.emit)(UiEvent::Chat(ChatDto {
                    session: m.session,
                    nick: m.nick,
                    channel: m.channel,
                    channel_name: st.channel_name(m.channel),
                    at: m.at,
                    text: m.text,
                }));
            }
            Event::Private(m) => {
                r.gate.event(SoundKind::Private, Instant::now());
                (shared.emit)(UiEvent::Private(PrivateDto {
                    session: m.session,
                    uid: if m.uid == 0 { String::new() } else { crate::settings::uid_to_hex(m.uid) },
                    nick: m.nick,
                    at: m.at,
                    text: m.text,
                }));
            }
            Event::Notice(t) => (shared.emit)(UiEvent::Notice(t)),
            Event::RolesChanged => changed = true,
            Event::UserRenamed { session, old, nick } => {
                changed = true;
                let ch = st.users.get(&session).map(|u| u.channel);
                system(shared, format!("{old} s'appelle maintenant « {nick} »."), ch);
                if session == me && lock(&shared.pending_nick).take().as_deref() == Some(nick.as_str()) {
                    // C'est bien le changement que j'ai demandé : ce pseudo sera celui de l'écran de connexion.
                    let snapshot = {
                        let mut s = lock(&shared.settings);
                        s.nick = nick;
                        s.clone()
                    };
                    let _ = snapshot.save(&shared.cfg.config_dir);
                    (shared.emit)(UiEvent::SettingsChanged);
                }
            }
            Event::Kicked { reason, banned } => {
                let why = if reason.is_empty() { String::new() } else { format!(" Motif : {reason}") };
                kicked = Some(format!("Tu as été {} du serveur.{why}", if banned { "banni" } else { "exclu" }));
            }
        }
    }
    // Annonce forcée : bandeau tant qu'on l'entend (et un instant après), puis il disparaît tout seul.
    if let Some(&s) = r.session.forced_speakers().first() {
        r.announce = Some((s, Instant::now()));
    }
    let shown = r.announce.filter(|(_, t)| t.elapsed() < ANNOUNCE_LINGER).map(|(s, _)| s);
    if shown != r.last_announce_shown {
        r.last_announce_shown = shown;
        changed = true;
    }
    let slot = r.whisper_slot();
    if slot != r.last_whisper_slot {
        r.last_whisper_slot = slot;
        changed = true;
    }
    let speaking = r.session.speaking();
    let self_speaking = r.controls.is_speaking();
    if speaking != r.last_speaking || self_speaking != r.last_self_speaking {
        r.last_speaking = speaking;
        r.last_self_speaking = self_speaking;
        changed = true;
    }
    let whisperers = r.session.whisperers();
    if whisperers != r.last_whisperers {
        r.last_whisperers = whisperers;
        changed = true;
    }
    if r.last_periodic.elapsed() >= PERIODIC_REFRESH {
        r.last_periodic = Instant::now();
        changed = true; // latence, pertes…
    }
    if changed && r.last_state_emit.elapsed() >= STATE_THROTTLE {
        emit_state(shared, r);
    } else if changed {
        shared.dirty.store(true, Ordering::Relaxed); // sera émis au prochain tour
    }
    if shared.cfg.audio && shared.is_active() && r.last_mic_emit.elapsed() >= MIC_PERIOD {
        r.last_mic_emit = Instant::now();
        (shared.emit)(UiEvent::Mic(MicDto { level: r.controls.level(), speaking: self_speaking, cut: r.controls.mic_cut(), clipping: r.controls.take_clipping() }));
    }
    kicked
}
