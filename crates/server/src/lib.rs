//! Serveur Riftcom : relais vocal chiffré, mot de passe, salons, utilisateurs et chat.
//!
//! Chaque client établit une session chiffrée (voir `riftcom_protocol::crypto`), s'authentifie
//! avec le mot de passe du serveur dans son premier message `Join`, puis échange :
//! - la **voix**, en paquets chiffrés non fiables (une trame perdue est simplement masquée) ;
//! - le **contrôle** (salons, utilisateurs, chat, états), dans un flux fiable et ordonné.
//!
//! Le serveur est la source de vérité : il valide chaque demande (changement de salon, état, chat)
//! puis la diffuse. Tous les utilisateurs voient l'arborescence complète, comme sur TeamSpeak.

/// Écrit une ligne de journal horodatée (heure UTC).
macro_rules! slog {
    ($($arg:tt)*) => { $crate::log_line(&format!($($arg)*)) };
}

mod admin;
pub mod branding;
mod api;
mod moderation;
mod profile;
pub use riftcom_protocol::frame::VERSION as PROTOCOL_VERSION;
pub mod channels;
pub mod fleet;
pub mod host;
pub mod groups;
pub mod logfile;
pub mod identity;
pub mod store;
pub mod welcome;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use channels::ChannelSpec;
use groups::GroupsConfig;
use store::{BanRecord, IdentityStore, TokenStore};
use riftcom_protocol::control::sanitize_chat;
use riftcom_protocol::frame::{self, Kind};
use riftcom_protocol::reliable::{ReliableRx, ReliableTx};
use riftcom_protocol::{AvatarHash, perm, validate_nick, verify_join, Channel, Control, DenyReason, Message, ServerIdentity, UserInfo, WhisperTarget, MAX_WHISPER_SLOTS};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::net::UdpSocket;

/// `HH:MM:SS` (UTC) à partir de secondes Unix.
pub fn hms(unix_secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", (unix_secs / 3600) % 24, (unix_secs / 60) % 60, unix_secs % 60)
}

type LogSink = Box<dyn Fn(&str) + Send + Sync>;
static LOG_SINK: std::sync::OnceLock<std::sync::Mutex<Option<LogSink>>> = std::sync::OnceLock::new();

/// Redirige le journal vers une fonction (application sans console) au lieu de l'erreur standard.
pub fn set_log_sink(sink: impl Fn(&str) + Send + Sync + 'static) {
    let cell = LOG_SINK.get_or_init(|| std::sync::Mutex::new(None));
    *cell.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(sink));
}

tokio::task_local! {
    /// Numéro du serveur dont on exécute le code, quand l'application en fait tourner plusieurs.
    static LOG_SERVER: u32;
}

/// Serveur auquel appartient la ligne de journal en cours (1 : le premier, ou le seul).
pub fn log_server() -> u32 {
    LOG_SERVER.try_with(|n| *n).unwrap_or(1)
}

/// Exécute `f` en rangeant ses lignes de journal chez ce serveur.
pub async fn logging_as<F: std::future::Future>(server: u32, f: F) -> F::Output {
    LOG_SERVER.scope(server, f).await
}

/// Comme `logging_as`, pour du code bloquant.
pub fn logging_as_sync<R>(server: u32, f: impl FnOnce() -> R) -> R {
    LOG_SERVER.sync_scope(server, f)
}

pub fn log_line(msg: &str) {
    let line = format!("[{}] {msg}", hms(unix_now()));
    if let Some(cell) = LOG_SINK.get() {
        if let Some(sink) = cell.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            sink(&line);
            return;
        }
    }
    eprintln!("{line}");
}

/// Échecs de mot de passe tolérés par adresse IP, par fenêtre de `FAIL_WINDOW`.
const MAX_FAILURES: u32 = 5;
const FAIL_WINDOW: Duration = Duration::from_secs(60);
/// Au plus `CHAT_BURST` messages de chat par `CHAT_WINDOW` et par utilisateur.
const CHAT_BURST: usize = 5;
const CHAT_WINDOW: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct Config {
    /// Un client silencieux plus longtemps que cela est retiré.
    pub client_timeout: Duration,
    /// Une connexion muette depuis ce délai est tenue pour perdue si la même personne revient (les clients écrivent toutes les 2 s).
    pub ghost_after: Duration,
    pub max_clients: usize,
    /// Poignées de main en cours (avant `Join`) acceptées simultanément.
    pub max_pending: usize,
    pub pending_timeout: Duration,
    /// `None` : serveur ouvert, sans mot de passe.
    pub password: Option<String>,
    /// Salons du serveur ; le premier est le salon d'arrivée par défaut.
    pub channels: Vec<ChannelSpec>,
    /// Salon d'arrivée ; le premier salon de `channels` si absent.
    pub default_channel: Option<u32>,
    /// Écrire le CONTENU des messages de chat dans le journal (désactivé par défaut : vie privée).
    pub log_chat: bool,
    /// Groupes (rôles) et leurs permissions.
    pub groups: GroupsConfig,
    /// Fichiers du registre des identités et des clés de privilège ; `None` : en mémoire seulement (tests).
    pub identities_path: Option<PathBuf>,
    pub tokens_path: Option<PathBuf>,
    /// Fichiers des salons et des rôles : réécrits quand un administrateur les modifie depuis l'application ;
    /// `None` : modifications gardées en mémoire seulement (tests).
    pub channels_path: Option<PathBuf>,
    pub groups_path: Option<PathBuf>,
    /// Fichier du message d'arrivée.
    pub welcome_path: Option<PathBuf>,
    /// Fichier de la présentation du serveur (nom, places…) ; l'icône et la bannière sont à côté.
    pub profile_path: Option<PathBuf>,
    /// Prochain numéro de salon à attribuer (voir `ChannelsConfig::next_id`) ; sinon : dernier numéro + 1.
    pub next_channel_id: Option<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_timeout: Duration::from_secs(15),
            ghost_after: Duration::from_secs(5),
            max_clients: 512,
            max_pending: 256,
            pending_timeout: Duration::from_secs(10),
            password: None,
            channels: channels::default_channels(),
            default_channel: None,
            log_chat: false,
            groups: groups::default_config(),
            identities_path: None,
            tokens_path: None,
            channels_path: None,
            groups_path: None,
            welcome_path: None,
            profile_path: None,
            next_channel_id: None,
        }
    }
}

/// Profil de chuchotement enregistré par un utilisateur (voir `Control::SetWhisper`).
#[derive(Clone)]
struct WhisperProfile {
    forced: bool,
    targets: Vec<WhisperTarget>,
}

struct ActiveUser {
    /// Arrivée de cette connexion (pour distinguer les deux connexions d'une même personne).
    joined: Instant,
    /// Identifiant stable de la personne sur ce serveur (voir `ServerIdentity::user_id`).
    uid: u64,
    nick: String,
    channel: u32,
    muted: bool,
    deafened: bool,
    /// Réduit au silence par un administrateur (voir `moderation`).
    silenced: bool,
    /// Avatar actuel (l'image est dans `Server::avatars`), envoi en cours, et limites de débit (voir `profile`).
    avatar: Option<AvatarHash>,
    avatar_upload: Option<(usize, Vec<u8>)>,
    /// Icône ou bannière du serveur en cours d'envoi : (laquelle, taille annoncée, octets reçus).
    server_image: Option<(u8, usize, Vec<u8>)>,
    /// Document (liste de salons à importer) en cours de réception.
    doc_in: Option<api::DocIn>,
    last_avatar: Option<Instant>,
    avatar_requests: VecDeque<Instant>,
    nick_changes: VecDeque<Instant>,
    chat_times: VecDeque<Instant>,
    /// Sessions qui ont coupé le son de cette personne chez elles (pour ne prévenir l'intéressé qu'en cas de changement).
    muted_by: std::collections::BTreeSet<u32>,
    /// Clé publique de l'utilisateur (son identité).
    identity: [u8; 32],
    groups: Vec<String>,
    perms: BTreeSet<String>,
    priority: u16,
    /// Profils de chuchotement (index = numéro − 1).
    whispers: Vec<Option<WhisperProfile>>,
}

enum State {
    /// Poignée de main faite, `Join` pas encore reçu.
    Pending { created: Instant },
    Active(ActiveUser),
    /// Exclu : on garde la session un court instant pour que le message d'exclusion arrive (retransmissions).
    Closing { since: Instant },
}

struct Peer {
    addr: SocketAddr,
    chan: Channel,
    state: State,
    last_seen: Instant,
    ctl_tx: ReliableTx,
    ctl_rx: ReliableRx,
}

impl Peer {
    fn active(&self) -> Option<&ActiveUser> {
        match &self.state {
            State::Active(u) => Some(u),
            State::Pending { .. } | State::Closing { .. } => None,
        }
    }
}

pub struct Server {
    welcome: welcome::Welcome,
    branding: branding::Branding,
    socket: UdpSocket,
    identity: ServerIdentity,
    cfg: Config,
    channels: BTreeMap<u32, ChannelSpec>,
    /// Ordre des salons (celui du fichier) : parents et frères s'affichent dans cet ordre.
    order: Vec<u32>,
    next_channel_id: u32,
    default_channel: u32,
    peers: HashMap<u32, Peer>,
    failures: HashMap<IpAddr, (u32, Instant)>,
    groups: GroupsConfig,
    identities: IdentityStore,
    tokens: TokenStore,
    /// Identités réduites au silence (en mémoire seulement).
    silenced: HashSet<[u8; 32]>,
    /// Images d'avatars en cours d'utilisation, par empreinte (en mémoire seulement).
    avatars: HashMap<AvatarHash, Vec<u8>>,
    /// Nombre de clients connectés, mis à jour chaque seconde (lu par l'application serveur).
    connected: Arc<AtomicUsize>,
}

struct JoinRequest {
    nick: String,
    channel: u32,
    password: String,
    identity: [u8; 32],
    signature: [u8; 64],
    token: String,
}

/// Motif d'une exclusion : espaces de bord retirés, caractères de contrôle supprimés, longueur bornée.
fn clean_reason(reason: &str) -> String {
    let r: String = reason.chars().filter(|c| !c.is_control()).collect();
    r.trim().chars().take(riftcom_protocol::MAX_REASON / 2).collect()
}

fn digest(s: &str) -> [u8; 32] {
    Sha256::digest(s.as_bytes()).into()
}

pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Server {
    pub async fn bind(addr: impl tokio::net::ToSocketAddrs, identity: ServerIdentity, cfg: Config) -> io::Result<Self> {
        let default_channel = cfg
            .default_channel
            .or_else(|| cfg.channels.first().map(|c| c.id))
            .filter(|id| cfg.channels.iter().any(|c| c.id == *id))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "la configuration doit contenir au moins un salon, dont le salon d'arrivée"))?;
        let known = cfg.groups.names();
        for ch in &cfg.channels {
            if let Some(g) = ch.allowed_groups.iter().find(|g| !known.contains(*g)) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("salon « {} » : le groupe « {g} » n'existe pas", ch.name)));
            }
        }
        let identities = match &cfg.identities_path {
            Some(p) => IdentityStore::load(p)?,
            None => IdentityStore::in_memory(),
        };
        let tokens = match &cfg.tokens_path {
            Some(p) => TokenStore::load(p)?,
            None => TokenStore::in_memory(),
        };
        let groups = cfg.groups.clone();
        let channels = cfg.channels.iter().map(|c| (c.id, c.clone())).collect();
        let order: Vec<u32> = cfg.channels.iter().map(|c| c.id).collect();
        let next_channel_id = cfg.next_channel_id.unwrap_or(0).max(order.iter().copied().max().unwrap_or(0).saturating_add(1));
        let welcome = cfg.welcome_path.as_deref().map(welcome::Welcome::load).unwrap_or_default();
        let branding = cfg.profile_path.as_deref().map(branding::Branding::load).unwrap_or_default();
        Ok(Self {
            socket: UdpSocket::bind(addr).await?,
            welcome,
            branding,
            identity,
            cfg,
            channels,
            order,
            next_channel_id,
            default_channel,
            peers: HashMap::new(),
            failures: HashMap::new(),
            groups,
            identities,
            tokens,
            silenced: HashSet::new(),
            avatars: HashMap::new(),
            connected: Arc::default(),
        })
    }

    /// Au premier démarrage (aucun administrateur, aucune clé en attente), crée la clé de privilège de l'administrateur.
    pub fn bootstrap_admin_token(&mut self) -> io::Result<Option<String>> {
        let Some(admin) = self.groups.groups.iter().find(|g| g.permissions.contains("*")).map(|g| g.name.clone()) else { return Ok(None) };
        if self.identities.any_in_group(&admin) || self.tokens.has_unused_for(&admin) {
            return Ok(None);
        }
        Ok(Some(self.tokens.create(&admin)?))
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub fn fingerprint(&self) -> String {
        self.identity.fingerprint()
    }

    /// Compteur des clients connectés : à prendre avant `run`, il reste lisible pendant que le serveur tourne.
    pub fn connected_counter(&self) -> Arc<AtomicUsize> {
        self.connected.clone()
    }

    /// Boucle principale ; ne retourne qu'en cas d'erreur d'E/S fatale.
    pub async fn run(mut self) -> io::Result<()> {
        let mut buf = [0u8; 2048];
        let mut slow = tokio::time::interval(Duration::from_secs(1));
        let mut fast = tokio::time::interval(Duration::from_millis(100));
        loop {
            tokio::select! {
                res = self.socket.recv_from(&mut buf) => {
                    let (n, from) = match res {
                        Ok(v) => v,
                        // Sous Windows, un ICMP « port unreachable » remonte en erreur : on l'ignore.
                        Err(e) if e.kind() == io::ErrorKind::ConnectionReset => continue,
                        Err(e) => return Err(e),
                    };
                    // Tout ce qui est invalide est ignoré en silence : pas de réponse = pas d'oracle ni d'amplification.
                    match frame::kind(&buf[..n]) {
                        Ok(Kind::ClientHello) => self.on_hello(&buf[..n], from).await,
                        Ok(Kind::Data) => self.on_data(&buf[..n], from).await,
                        // Client d'une autre version : un petit avis (4 octets, plus petit que la requête), sinon silence.
                        Err(frame::FrameError::BadVersion(_)) if frame::is_foreign_hello(&buf[..n]) => {
                            let _ = self.socket.send_to(&frame::encode_version_notice(), from).await;
                        }
                        _ => {}
                    }
                }
                _ = fast.tick() => self.pump().await,
                _ = slow.tick() => {
                    self.sync_identities().await;
                    self.forget_departed_muters();
                    for session in self.prune() {
                        self.broadcast(&Control::UserLeft { session }, None, Some(session)).await;
                    }
                    let active = self.peers.values().filter(|p| matches!(p.state, State::Active(_))).count();
                    self.connected.store(active, Ordering::Relaxed);
                }
            }
        }
    }

    // ------------------------------------------------------------ limitation des échecs

    fn is_blocked(&self, ip: IpAddr) -> bool {
        matches!(self.failures.get(&ip), Some((n, t)) if *n >= MAX_FAILURES && t.elapsed() < FAIL_WINDOW)
    }

    fn record_failure(&mut self, ip: IpAddr) {
        let e = self.failures.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() >= FAIL_WINDOW {
            *e = (0, Instant::now());
        }
        e.0 += 1;
        if e.0 == MAX_FAILURES {
            slog!("[{ip}] trop d'échecs d'authentification : bloqué {} s", FAIL_WINDOW.as_secs());
        }
    }

    /// Retire les clients expirés ; renvoie les sessions actives retirées (à annoncer aux autres).
    fn prune(&mut self) -> Vec<u32> {
        let (timeout, pending_timeout) = (self.cfg.client_timeout, self.cfg.pending_timeout);
        let mut left = Vec::new();
        self.peers.retain(|session, p| match &p.state {
            State::Pending { created } => created.elapsed() < pending_timeout,
            State::Closing { since } => since.elapsed() < Duration::from_secs(3) && p.ctl_tx.in_flight() > 0,
            State::Active(u) => {
                let keep = p.last_seen.elapsed() < timeout;
                if !keep {
                    slog!("[{}] {} (session {session}) : timeout", p.addr, u.nick);
                    left.push(*session);
                }
                keep
            }
        });
        self.failures.retain(|_, (_, t)| t.elapsed() < FAIL_WINDOW);
        left
    }

    // ------------------------------------------------------------ poignée de main

    async fn on_hello(&mut self, buf: &[u8], from: SocketAddr) {
        if self.is_blocked(from.ip()) {
            return;
        }
        let pending = self.peers.values().filter(|p| matches!(p.state, State::Pending { .. })).count();
        if pending >= self.cfg.max_pending {
            return;
        }
        let Some(session) = self.fresh_session_id() else { return };
        let Ok((reply, chan)) = self.identity.respond(buf, session) else { return };
        self.peers.insert(
            session,
            Peer {
                addr: from,
                chan,
                state: State::Pending { created: Instant::now() },
                last_seen: Instant::now(),
                ctl_tx: ReliableTx::new(),
                ctl_rx: ReliableRx::new(),
            },
        );
        let _ = self.socket.send_to(&reply, from).await;
    }

    fn fresh_session_id(&self) -> Option<u32> {
        for _ in 0..8 {
            let mut b = [0u8; 4];
            getrandom::getrandom(&mut b).ok()?;
            let id = u32::from_be_bytes(b);
            if id != 0 && !self.peers.contains_key(&id) {
                return Some(id);
            }
        }
        None
    }

    // ------------------------------------------------------------ paquets chiffrés

    async fn on_data(&mut self, buf: &[u8], from: SocketAddr) {
        let Some(session) = frame::peek_session(buf) else { return };
        let Some(peer) = self.peers.get_mut(&session) else { return };
        let Ok(msg) = peer.chan.opener.open(buf) else { return };
        // Authentifié et non rejoué : on peut suivre l'adresse du client (changement de réseau, NAT).
        peer.addr = from;
        peer.last_seen = Instant::now();

        // Session exclue : on n'écoute plus que les accusés de réception, pour que le message d'exclusion arrive.
        if matches!(peer.state, State::Closing { .. }) {
            if let Message::Ack { next } = msg {
                peer.ctl_tx.on_ack(next);
            }
            return;
        }

        match msg {
            Message::Join { nick, channel, password, identity, signature, token } => {
                let req = JoinRequest { nick, channel, password: password.0, identity, signature, token: token.0 };
                self.on_join(session, req, from).await
            }
            Message::Voice { seq, payload, .. } => self.relay_voice(session, seq, payload).await,
            Message::WhisperVoice { slot, seq, payload } => self.relay_whisper(session, slot, seq, payload).await,
            Message::Ping { nonce } => {
                if self.is_active(session) {
                    self.send(session, &Message::Pong { nonce }).await;
                }
            }
            Message::Reliable { seq, body } => {
                // Un client qui n'a pas fini de s'authentifier ne peut rien mettre en mémoire.
                let Some(Peer { state: State::Active(_), .. }) = self.peers.get(&session) else { return };
                let peer = self.peers.get_mut(&session).unwrap();
                let bodies = peer.ctl_rx.on_packet(seq, body);
                let next = peer.ctl_rx.ack_next();
                self.send(session, &Message::Ack { next }).await;
                for b in bodies {
                    if let Ok(ctl) = Control::decode(&b) {
                        self.on_control(session, ctl).await;
                    }
                }
            }
            Message::Ack { next } => {
                if let Some(p) = self.peers.get_mut(&session) {
                    if p.active().is_some() {
                        p.ctl_tx.on_ack(next);
                    }
                }
                self.flush(session).await;
            }
            Message::Leave => {
                if let Some(p) = self.peers.remove(&session) {
                    if let State::Active(u) = p.state {
                        slog!("[{}] {} quitte (session {session})", p.addr, u.nick);
                        self.broadcast(&Control::UserLeft { session }, None, None).await;
                    }
                }
            }
            // Messages réservés au sens serveur -> client : ignorés.
            Message::JoinAck { .. } | Message::Denied { .. } | Message::Pong { .. } | Message::WhisperedVoice { .. } => {}
        }
    }

    fn channel_name(&self, id: u32) -> String {
        self.channels.get(&id).map(|c| c.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    fn is_active(&self, session: u32) -> bool {
        self.peers.get(&session).is_some_and(|p| p.active().is_some())
    }

    fn users_in(&self, channel: u32) -> usize {
        self.peers.values().filter(|p| p.active().is_some_and(|u| u.channel == channel)).count()
    }

    fn is_full(&self, channel: u32) -> bool {
        match self.channels.get(&channel) {
            Some(spec) => spec.max_users > 0 && self.users_in(channel) >= spec.max_users as usize,
            None => true,
        }
    }

    async fn on_join(&mut self, session: u32, req: JoinRequest, from: SocketAddr) {
        let ip = from.ip();
        if self.is_blocked(ip) {
            self.peers.remove(&session);
            return;
        }
        // `Join` répété (l'accusé s'est perdu) : on ré-accuse réception, sans rien recommencer.
        if self.is_active(session) {
            self.send(session, &Message::JoinAck { session }).await;
            return;
        }
        // Registre modifié à la main depuis la dernière fois (rôle retiré, ban levé…) : on le relit avant de décider quoi que ce soit.
        self.sync_identities().await;
        // 1. Mot de passe du serveur.
        let ok = match &self.cfg.password {
            None => true,
            Some(expected) => digest(expected).ct_eq(&digest(&req.password)).into(),
        };
        if !ok {
            self.refuse(session, ip, DenyReason::BadPassword, true, &format!("[{from}] mot de passe refusé")).await;
            return;
        }
        // 2. Preuve de possession de l'identité, liée à CETTE session (une signature interceptée ne sert à rien ailleurs).
        let Some(transcript) = self.peers.get(&session).map(|p| p.chan.transcript) else { return };
        if !verify_join(&req.identity, &transcript, &req.signature) {
            self.refuse(session, ip, DenyReason::BadIdentity, true, &format!("[{from}] preuve d'identité invalide")).await;
            return;
        }
        let short = riftcom_protocol::fingerprint(&req.identity)[..9].to_string();
        // 3. Bannissement (par identité : changer de pseudo ou d'adresse ne contourne rien).
        if let Some(ban) = self.identities.get(&req.identity).and_then(|r| r.ban.clone()) {
            self.refuse(session, ip, DenyReason::Banned, false, &format!("[{from}] identité {short} bannie ({}) : connexion refusée", ban.reason)).await;
            return;
        }
        // 4. Place disponible ? Vérifié avant d'user la clé de privilège, qui ne sert qu'une fois. Les connexions de la même personne
        // ne comptent pas encore : après une coupure, elle reprend la sienne.
        let slots = self.cfg.max_clients.min(self.branding.file.slots as usize);
        let taken = self.peers.values().filter(|p| p.active().is_some_and(|u| u.identity != req.identity)).count();
        if taken >= slots {
            self.refuse(session, ip, DenyReason::ServerFull, false, &format!("[{from}] serveur plein")).await;
            return;
        }
        // 5. Clé de privilège éventuelle.
        let mut granted = None;
        if !req.token.is_empty() {
            match self.tokens.redeem(&req.token) {
                Some(g) => granted = Some(g),
                None => {
                    self.refuse(session, ip, DenyReason::BadToken, true, &format!("[{from}] clé de privilège refusée")).await;
                    return;
                }
            }
        }
        // 6. Registre de l'identité : dernier pseudo demandé, groupes (+ éventuelle clé de privilège).
        {
            let rec = self.identities.entry(&req.identity);
            rec.nick = req.nick.clone();
            rec.last_seen = store::now();
            if let Some(g) = &granted {
                if !rec.groups.contains(g) {
                    rec.groups.push(g.clone());
                }
            }
        }
        if let Err(e) = self.identities.save() {
            slog!("ATTENTION : registre des identités non enregistré : {e}");
        }
        let rec = self.identities.get(&req.identity).cloned().unwrap_or_default();
        if let Some(g) = &granted {
            slog!("[{from}] {} reçoit le rôle « {g} » grâce à une clé de privilège (identité {short})", rec.effective_nick());
        }
        let nick = rec.effective_nick().to_string();
        let groups = self.groups.known(&rec.groups);
        let perms = self.groups.permissions_of(&groups);
        let priority = self.groups.priority_of(&groups);

        // 7. Même identité déjà connectée : l'ancienne session est fermée. Avec le droit « double_connection », on en garde une :
        // celle qui a écrit le plus récemment, car après une coupure l'autre n'est plus qu'un fantôme.
        let mut others: Vec<(u32, Instant)> = self
            .peers
            .iter()
            .filter(|(s, p)| **s != session && p.active().is_some_and(|u| u.identity == req.identity))
            .map(|(s, p)| (*s, p.last_seen))
            .collect();
        others.sort_by_key(|(_, seen)| std::cmp::Reverse(*seen));
        let keep = perms.contains(perm::DOUBLE_CONNECTION) && others.first().is_some_and(|(_, seen)| seen.elapsed() < self.cfg.ghost_after);
        // Une deuxième connexion occupe une place de plus ; les dernières sont réservées à ceux qui en ont le droit.
        let free_for_me = if perms.contains(perm::RESERVED_SLOT) { slots } else { slots.saturating_sub(self.branding.file.reserved as usize) };
        let returning = others.len() > keep as usize; // elle reprend une place déjà à elle, réservée ou non
        if !returning && taken + keep as usize >= free_for_me {
            self.refuse(session, ip, DenyReason::ServerFull, false, &format!("[{from}] {nick} : plus de place libre (il ne reste que des places réservées, ou aucune)")).await;
            return;
        }
        for (old, _) in others.into_iter().skip(keep as usize) {
            self.kick_peer(old, "Tu t'es connecté depuis un autre endroit.", false).await;
        }

        // 8. Salon d'arrivée : celui demandé s'il est accessible sans mot de passe, sinon le salon par défaut.
        let requested_ok = self.channels.get(&req.channel).is_some_and(|c| {
            c.password.is_none() && (perms.contains(perm::BYPASS_CHANNEL_ACCESS) || c.allowed_groups.is_empty() || c.allowed_groups.iter().any(|g| groups.contains(g)))
        }) && (perms.contains(perm::BYPASS_CHANNEL_ACCESS) || !self.is_full(req.channel));
        let channel = if requested_ok { req.channel } else { self.default_channel };
        slog!("[{from}] {nick} rejoint « {} » (session {session}, identité {short})", self.channel_name(channel));

        let uid = self.identity.user_id(&req.identity);
        let me = UserInfo { session, uid, nick: nick.clone(), channel, muted: false, deafened: false, groups: groups.clone() };
        let me_perms = perms.clone();
        if let Some(p) = self.peers.get_mut(&session) {
            p.state = State::Active(ActiveUser {
                joined: Instant::now(),
                uid,
                nick,
                channel,
                muted: false,
                deafened: false,
                silenced: self.silenced.contains(&req.identity),
                avatar: None,
                avatar_upload: None,
                server_image: None,
                doc_in: None,
                last_avatar: None,
                avatar_requests: VecDeque::new(),
                muted_by: Default::default(),
                nick_changes: VecDeque::new(),
                chat_times: VecDeque::new(),
                identity: req.identity,
                groups: groups.clone(),
                perms: perms.clone(),
                priority,
                whispers: vec![None; MAX_WHISPER_SLOTS as usize],
            });
        }
        self.failures.remove(&ip);
        self.send(session, &Message::JoinAck { session }).await;

        // État initial pour le nouveau : rôles, ses droits, salons, utilisateurs présents, lui-même, puis « synchronisé ».
        let mut initial: Vec<Control> = vec![Control::ServerInfo { version: env!("CARGO_PKG_VERSION").to_string() }];
        initial.extend(self.groups.infos().into_iter().map(Control::GroupAdded));
        initial.push(Control::YouAre { groups, permissions: perms.into_iter().collect() });
        initial.extend(self.channel_infos().into_iter().map(Control::ChannelAdded));
        initial.extend(self.admin_details_for(&me_perms));
        for (s, p) in &self.peers {
            if let (Some(u), true) = (p.active(), *s != session) {
                initial.push(Control::UserJoined(UserInfo { session: *s, uid: u.uid, nick: u.nick.clone(), channel: u.channel, muted: u.muted, deafened: u.deafened, groups: u.groups.clone() }));
            }
        }
        initial.push(Control::UserJoined(me.clone()));
        for (s, p) in &self.peers {
            if p.active().is_some_and(|u| u.silenced) {
                initial.push(Control::Silenced { session: *s, on: true });
            }
        }
        for (s, p) in &self.peers {
            if let Some(h) = p.active().and_then(|u| u.avatar) {
                initial.push(Control::UserAvatar { session: *s, hash: h });
            }
        }
        initial.push(self.branding.control());
        initial.push(self.welcome.control());
        initial.push(Control::Synced { session });
        if let Some(p) = self.peers.get_mut(&session) {
            for c in &initial {
                p.ctl_tx.push(c.encode());
            }
        }
        self.flush(session).await;
        // Et les autres apprennent son arrivée.
        self.broadcast(&Control::UserJoined(me), None, Some(session)).await;
        if self.peers.get(&session).and_then(|p| p.active()).is_some_and(|u| u.silenced) {
            self.broadcast(&Control::Silenced { session, on: true }, None, Some(session)).await;
            self.notice(session, "Un administrateur t'a réduit au silence : on ne t'entend pas.").await;
        }
    }

    /// Refuse une connexion : message au client, session supprimée, et (si `count`) échec compté contre son adresse.
    async fn refuse(&mut self, session: u32, ip: IpAddr, reason: DenyReason, count: bool, log: &str) {
        if count {
            self.record_failure(ip);
        }
        slog!("{log}");
        self.send(session, &Message::Denied { reason }).await;
        self.peers.remove(&session);
    }

    /// Ferme la session d'un utilisateur actif en l'informant (exclusion, session remplacée…).
    async fn kick_peer(&mut self, session: u32, reason: &str, banned: bool) {
        let Some(p) = self.peers.get_mut(&session) else { return };
        if p.active().is_none() {
            return;
        }
        p.ctl_tx.push(Control::Kicked { reason: reason.to_string(), banned }.encode());
        p.state = State::Closing { since: Instant::now() };
        self.flush(session).await;
        self.broadcast(&Control::UserLeft { session }, None, None).await;
    }

    // ------------------------------------------------------------ contrôle

    async fn on_control(&mut self, session: u32, ctl: Control) {
        match ctl {
            Control::SetChannel { channel, password } => {
                let Some((current, nick, ip, groups, perms)) = self
                    .peers
                    .get(&session)
                    .and_then(|p| p.active().map(|u| (u.channel, u.nick.clone(), p.addr.ip(), u.groups.clone(), u.perms.clone())))
                else {
                    return;
                };
                if channel == current {
                    return;
                }
                if self.is_blocked(ip) {
                    self.notice(session, "Trop d'essais : réessaie dans un moment.").await;
                    return;
                }
                let Some((expected, name, allowed)) = self.channels.get(&channel).map(|c| (c.password.clone(), c.name.clone(), c.allowed_groups.clone())) else {
                    slog!("{nick} : déplacement refusé (le salon {channel} n'existe pas)");
                    self.notice(session, "Ce salon n'existe pas.").await;
                    return;
                };
                let bypass = perms.contains(perm::BYPASS_CHANNEL_ACCESS);
                // 1. Rôle exigé.
                if !bypass && !allowed.is_empty() && !allowed.iter().any(|g| groups.contains(g)) {
                    let names: Vec<String> = allowed.iter().map(|g| self.groups.get(g).map_or(g.clone(), |x| x.display.clone())).collect();
                    slog!("{nick} : accès à « {name} » refusé (rôle requis)");
                    self.notice(session, &format!("Ce salon est réservé à : {}.", names.join(", "))).await;
                    return;
                }
                // 2. Mot de passe, vérifié AVANT de dire si le salon est plein : un salon protégé ne révèle rien à qui ne le connaît pas.
                if let (false, Some(expected)) = (bypass, expected) {
                    let ok = channels::verify_password(&expected, &password.0);
                    if !ok {
                        self.record_failure(ip);
                        slog!("{nick} : mot de passe incorrect pour « {name} »");
                        self.notice(session, "Mot de passe du salon incorrect.").await;
                        return;
                    }
                }
                // 3. Place disponible.
                if !bypass && self.is_full(channel) {
                    slog!("{nick} : déplacement vers « {name} » refusé (salon plein)");
                    self.notice(session, "Ce salon est plein.").await;
                } else {
                    slog!("{nick} : « {} » → « {name} »", self.channel_name(current));
                    if let Some(State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) {
                        u.channel = channel;
                    }
                    self.broadcast(&Control::UserMoved { session, channel }, None, None).await;
                }
            }
            Control::BanListRequest => self.send_ban_list(session).await,
            Control::Unban { uid } => self.admin_unban(session, uid).await,
            Control::MoveGroup { group, channel } => self.admin_move_group(session, &group, channel).await,
            Control::SetNick { nick } => self.set_own_nick(session, &nick).await,
            Control::AvatarUpload { size } => self.avatar_upload(session, size).await,
            Control::AvatarChunk { data } => self.avatar_chunk(session, data).await,
            Control::AvatarRequest { hash } => self.avatar_request(session, hash).await,
            Control::AvatarRemove { session: target } => self.avatar_remove_by_admin(session, target).await,
            Control::MoveUsers { sessions, channel } => self.admin_move_users(session, sessions, channel).await,
            Control::Silence { target, on } => self.admin_silence(session, target, on).await,
            Control::SetWhisper { slot, forced, targets } => self.set_whisper(session, slot, forced, targets).await,
            Control::Kick { session: target, reason } => self.admin_kick(session, target, &reason, false).await,
            Control::Ban { session: target, reason } => self.admin_kick(session, target, &reason, true).await,
            Control::Rename { session: target, nick } => self.admin_rename(session, target, &nick).await,
            Control::SetGroup { session: target, group, member } => self.admin_set_group(session, target, &group, member).await,
            Control::ChannelSave { id, parent, name, max_users, bitrate_kbps, password, groups } => {
                self.admin_channel_save(session, id, parent, &name, max_users, bitrate_kbps, password, groups).await
            }
            Control::ChannelMove { id, parent, index } => self.admin_channel_move(session, id, parent, index).await,
            Control::ChannelDelete { id } => self.admin_channel_delete(session, id).await,
            Control::SetDefaultChannel { id } => self.admin_set_default_channel(session, id).await,
            Control::GroupSave { is_new, name, display, color, priority, permissions } => {
                self.admin_group_save(session, is_new, &name, &display, &color, priority, permissions).await
            }
            Control::GroupDelete { name } => self.admin_group_delete(session, &name).await,
            Control::SetServerProfile { name, link, slots, reserved } => self.set_server_profile(session, &name, &link, slots, reserved).await,
            Control::ServerImageUpload { kind, size } => self.server_image_upload(session, kind, size).await,
            Control::SetWelcome { popup, text } => self.set_welcome(session, popup, &text).await,
            Control::TokenCreate { group } => self.token_create(session, &group).await,
            Control::ChannelsExportRequest { passwords } => self.channels_export(session, passwords).await,
            Control::ChannelsImportBegin { size, replace } => self.channels_import_begin(session, size, replace).await,
            Control::DocChunk { data } => self.doc_chunk(session, data).await,
            Control::MuteUser { session: target, on } => {
                // Le son se coupe chez celui qui écoute ; le serveur ne fait que prévenir l'intéressé, et seulement s'il y a un changement.
                if target == session {
                    return;
                }
                let changed = match self.peers.get_mut(&target).map(|p| &mut p.state) {
                    Some(State::Active(u)) => {
                        if on {
                            u.muted_by.insert(session)
                        } else {
                            u.muted_by.remove(&session)
                        }
                    }
                    _ => false,
                };
                if changed {
                    self.queue(target, &Control::MutedBy { session, on }).await;
                }
            }
            Control::SetState { muted, deafened } => {
                // Se rendre sourd coupe aussi le micro (comme dans TeamSpeak).
                let muted = muted || deafened;
                if let Some(State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) {
                    if u.muted == muted && u.deafened == deafened {
                        return;
                    }
                    u.muted = muted;
                    u.deafened = deafened;
                    let what = match (muted, deafened) {
                        (_, true) => "casque et micro coupés",
                        (true, false) => "micro coupé",
                        (false, false) => "micro et casque rétablis",
                    };
                    slog!("{} : {what}", u.nick);
                }
                self.broadcast(&Control::UserState { session, muted, deafened }, None, None).await;
            }
            Control::Private { session: target, text } => {
                let Some(text) = sanitize_chat(&text) else { return };
                if target == session {
                    self.notice(session, "Tu ne peux pas t'envoyer un message privé.").await;
                    return;
                }
                if !self.take_chat_slot(session).await {
                    return;
                }
                if self.peers.get(&target).and_then(|p| p.active()).is_none() {
                    self.notice(session, "Cet utilisateur n'est plus connecté : message non remis.").await;
                    return;
                }
                // Le contenu d'un message privé n'est jamais écrit dans le journal (même avec --log-chat) ni conservé :
                // il est relayé, puis oublié.
                self.queue(target, &Control::PrivateFrom { session, at: unix_now(), text }).await;
            }
            Control::Say { text } => {
                let Some(text) = sanitize_chat(&text) else { return };
                if !self.take_chat_slot(session).await {
                    return;
                }
                let Some(State::Active(u)) = self.peers.get(&session).map(|p| &p.state) else { return };
                let channel = u.channel;
                if self.cfg.log_chat {
                    slog!("[chat « {} »] <{}> {text}", self.channels.get(&channel).map_or("?", |c| c.name.as_str()), u.nick);
                }
                self.broadcast(&Control::Chat { session, channel, at: unix_now(), text }, Some(channel), None).await;
            }
            // Messages réservés au sens serveur -> client : ignorés.
            _ => {}
        }
    }

    /// Limite de débit du texte (salon et messages privés confondus) : `false` si l'envoyeur doit attendre.
    async fn take_chat_slot(&mut self, session: u32) -> bool {
        let Some(State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) else { return false };
        let now = Instant::now();
        while u.chat_times.front().is_some_and(|t| now.duration_since(*t) > CHAT_WINDOW) {
            u.chat_times.pop_front();
        }
        if u.chat_times.len() >= CHAT_BURST {
            slog!("{} : limite de messages atteinte", u.nick);
            self.notice(session, "Doucement : trop de messages à la suite.").await;
            return false;
        }
        u.chat_times.push_back(now);
        true
    }

    // ------------------------------------------------------------ chuchotements

    async fn set_whisper(&mut self, session: u32, slot: u8, forced: bool, targets: Vec<WhisperTarget>) {
        if slot == 0 || slot > MAX_WHISPER_SLOTS {
            return;
        }
        let Some(perms) = self.peers.get(&session).and_then(|p| p.active()).map(|u| u.perms.clone()) else { return };
        let idx = slot as usize - 1;
        if targets.is_empty() {
            if let Some(State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) {
                u.whispers[idx] = None; // effacer ne demande aucun droit
            }
            return;
        }
        if !perms.contains(perm::WHISPER) {
            self.notice(session, "Tu n'as pas la permission de chuchoter.").await;
            return;
        }
        if forced && !perms.contains(perm::WHISPER_FORCED) {
            self.notice(session, "Tu n'as pas la permission d'envoyer des annonces forcées.").await;
            return;
        }
        // Les rôles inconnus du serveur sont ignorés (les utilisateurs et salons, eux, peuvent apparaître plus tard).
        let targets: Vec<WhisperTarget> = targets
            .into_iter()
            .filter(|t| !matches!(t, WhisperTarget::Role { name } if self.groups.get(name).is_none()))
            .collect();
        if let Some(State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) {
            u.whispers[idx] = (!targets.is_empty()).then_some(WhisperProfile { forced, targets });
        }
    }

    /// Relaie une voix chuchotée aux destinataires du profil, évalués maintenant. Une annonce forcée atteint aussi
    /// ceux qui ont coupé leur casque ; un chuchotement ordinaire non.
    async fn relay_whisper(&mut self, from: u32, slot: u8, seq: u32, payload: Vec<u8>) {
        if slot == 0 || slot > MAX_WHISPER_SLOTS {
            return;
        }
        let Some(sender) = self.peers.get(&from).and_then(|p| p.active()) else { return };
        if sender.muted || sender.silenced || !sender.perms.contains(perm::WHISPER) {
            return;
        }
        let Some(Some(profile)) = sender.whispers.get(slot as usize - 1) else { return };
        // Les droits sont revérifiés à chaque paquet : retirer un rôle coupe l'annonce forcée aussitôt.
        let forced = profile.forced && sender.perms.contains(perm::WHISPER_FORCED);
        let (targets, me) = (profile.targets.clone(), sender.identity);
        let mut to: Vec<(&ActiveUser, &Peer)> = self
            .peers
            .iter()
            .filter_map(|(s, p)| p.active().map(|u| (s, u, p)))
            .filter(|(s, u, _)| {
                u.identity != me
                    && (forced || !u.deafened)
                    && targets.iter().any(|t| match t {
                        WhisperTarget::User { session } => session == *s,
                        WhisperTarget::Channel { id } => *id == u.channel,
                        WhisperTarget::Role { name } => u.groups.contains(name),
                    })
            })
            .map(|(_, u, p)| (u, p))
            .collect();
        // Une personne connectée deux fois ne l'entend qu'une fois : de préférence là où son casque est ouvert.
        to.sort_by_key(|(u, _)| (u.deafened, u.joined));
        let mut served = HashSet::new();
        to.retain(|(u, _)| served.insert(u.identity));
        let out: Vec<(SocketAddr, Vec<u8>)> = to
            .into_iter()
            .map(|(_, p)| {
                let msg = Message::WhisperedVoice { speaker: from, seq, forced, payload: payload.clone() };
                (p.addr, p.chan.sealer.seal(&msg))
            })
            .collect();
        for (addr, bytes) in out {
            let _ = self.socket.send_to(&bytes, addr).await;
        }
    }

    // ------------------------------------------------------------ actions d'administration

    /// Oublie les sessions parties dans les listes « a coupé mon son » (les clients, eux, effacent la marque à `UserLeft`).
    fn forget_departed_muters(&mut self) {
        let active: std::collections::BTreeSet<u32> = self.peers.iter().filter(|(_, p)| p.active().is_some()).map(|(s, _)| *s).collect();
        for p in self.peers.values_mut() {
            if let State::Active(u) = &mut p.state {
                if !u.muted_by.is_empty() {
                    u.muted_by.retain(|s| active.contains(s));
                }
            }
        }
    }

    /// Relit `riftcom_identities.json` s'il a été modifié à la main et répercute le changement sur les personnes connectées
    /// (rôles et permissions, pseudo imposé, bannissement) sans qu'il faille relancer le serveur.
    async fn sync_identities(&mut self) {
        match self.identities.refresh() {
            Ok(false) => return,
            Ok(true) => slog!("Registre des identités modifié sur le disque : relu, les changements sont appliqués."),
            Err(e) => {
                slog!("ATTENTION : registre des identités illisible, l'ancien état est conservé : {e}");
                return;
            }
        }
        let online: Vec<(u32, [u8; 32])> = self.peers.iter().filter_map(|(s, p)| p.active().map(|u| (*s, u.identity))).collect();
        for (session, identity) in online {
            let rec = self.identities.get(&identity).cloned().unwrap_or_default();
            if let Some(ban) = &rec.ban {
                slog!("Identité bannie dans le registre : session {session} exclue");
                self.kick_peer(session, &ban.reason, true).await;
                continue;
            }
            let groups = self.groups.known(&rec.groups);
            let perms = self.groups.permissions_of(&groups);
            let priority = self.groups.priority_of(&groups);
            let nick = rec.effective_nick().to_string();
            let (roles_changed, nick_changed) = match self.peers.get_mut(&session).map(|p| &mut p.state) {
                Some(State::Active(u)) => {
                    let rc = u.groups != groups || u.perms != perms || u.priority != priority;
                    let nc = !nick.is_empty() && u.nick != nick;
                    if rc {
                        u.groups = groups.clone();
                        u.perms = perms.clone();
                        u.priority = priority;
                    }
                    if nc {
                        u.nick = nick.clone();
                    }
                    (rc, nc)
                }
                _ => continue,
            };
            if roles_changed {
                slog!("Rôles de la session {session} mis à jour depuis le registre : {}", if groups.is_empty() { "aucun".to_string() } else { groups.join(", ") });
                self.queue(session, &Control::YouAre { groups: groups.clone(), permissions: perms.into_iter().collect() }).await;
                self.broadcast(&Control::UserGroups { session, groups }, None, None).await;
                self.send_admin_details(session).await;
            }
            if nick_changed {
                self.broadcast(&Control::UserRenamed { session, nick }, None, None).await;
            }
        }
        self.close_extra_connections().await;
    }

    /// Ajouter un rôle (plus bas que le sien) à quelqu'un est permis même si cette personne a un rôle égal ou supérieur : on ne lui
    /// retire rien. Seul le retrait reste réservé à un rôle strictement supérieur (`check_admin`).
    fn check_admin_additive(&self, actor: u32, target: u32, needed: &str) -> Result<(), &'static str> {
        let a = self.peers.get(&actor).and_then(|p| p.active()).ok_or("Session invalide.")?;
        if !a.perms.contains(needed) {
            return Err("Tu n'as pas la permission de faire ça.");
        }
        self.peers.get(&target).and_then(|p| p.active()).ok_or("Cet utilisateur n'est plus connecté.")?;
        Ok(()) // y compris sur soi-même : on peut s'ajouter un rôle plus bas que le sien (le rang, lui, ne change pas)
    }

    /// L'acteur a-t-il le droit d'agir sur la cible ? Il faut la permission ET un rôle strictement plus haut.
    fn check_admin(&self, actor: u32, target: u32, needed: &str, allow_self: bool) -> Result<(), &'static str> {
        let a = self.peers.get(&actor).and_then(|p| p.active()).ok_or("Session invalide.")?;
        if !a.perms.contains(needed) {
            return Err("Tu n'as pas la permission de faire ça.");
        }
        let t = self.peers.get(&target).and_then(|p| p.active()).ok_or("Cet utilisateur n'est plus connecté.")?;
        if actor == target {
            return if allow_self { Ok(()) } else { Err("Tu ne peux pas faire ça sur toi-même.") };
        }
        if a.priority <= t.priority {
            return Err("Son rôle est égal ou supérieur au tien.");
        }
        Ok(())
    }

    async fn admin_kick(&mut self, actor: u32, target: u32, reason: &str, ban: bool) {
        let needed = if ban { perm::BAN } else { perm::KICK };
        if let Err(m) = self.check_admin(actor, target, needed, false) {
            self.notice(actor, m).await;
            return;
        }
        let reason = clean_reason(reason);
        let (actor_nick, target_nick, identity) = {
            let a = self.peers.get(&actor).and_then(|p| p.active()).map(|u| u.nick.clone()).unwrap_or_default();
            let t = self.peers.get(&target).and_then(|p| p.active()).map(|u| (u.nick.clone(), u.identity));
            let Some((tn, ti)) = t else { return };
            (a, tn, ti)
        };
        if ban {
            let rec = self.identities.entry(&identity);
            rec.ban = Some(BanRecord { reason: reason.clone(), by: actor_nick.clone(), at: store::now() });
            if let Err(e) = self.identities.save() {
                slog!("ATTENTION : bannissement non enregistré sur disque : {e}");
            }
            slog!("{actor_nick} bannit {target_nick} ({})", if reason.is_empty() { "sans motif" } else { &reason });
        } else {
            slog!("{actor_nick} exclut {target_nick} ({})", if reason.is_empty() { "sans motif" } else { &reason });
        }
        self.kick_peer(target, &reason, ban).await;
        if ban {
            for other in self.sessions_of(&identity) {
                self.kick_peer(other, &reason, true).await;
            }
        }
        let done = if ban { format!("{target_nick} est banni.") } else { format!("{target_nick} est exclu.") };
        self.notice(actor, &done).await;
    }

    /// Impose un pseudo (permanent pour cette identité). Un pseudo vide lève l'imposition.
    async fn admin_rename(&mut self, actor: u32, target: u32, nick: &str) {
        if let Err(m) = self.check_admin(actor, target, perm::RENAME_USERS, true) {
            self.notice(actor, m).await;
            return;
        }
        let nick = nick.trim();
        if !nick.is_empty() && !validate_nick(nick) {
            self.notice(actor, "Pseudo invalide (1 à 32 caractères, sans caractère spécial).").await;
            return;
        }
        let (actor_nick, old_nick, identity) = {
            let a = self.peers.get(&actor).and_then(|p| p.active()).map(|u| u.nick.clone()).unwrap_or_default();
            let Some((on, oi)) = self.peers.get(&target).and_then(|p| p.active()).map(|u| (u.nick.clone(), u.identity)) else { return };
            (a, on, oi)
        };
        let new_nick = {
            let rec = self.identities.entry(&identity);
            rec.forced_nick = (!nick.is_empty()).then(|| nick.to_string());
            rec.effective_nick().to_string()
        };
        if let Err(e) = self.identities.save() {
            slog!("ATTENTION : pseudo imposé non enregistré sur disque : {e}");
        }
        slog!("{actor_nick} renomme {old_nick} en « {new_nick} »{}", if nick.is_empty() { " (pseudo libéré)" } else { "" });
        self.apply_nick(&identity, &new_nick).await;
    }

    /// Connexions de cette personne, la plus ancienne d'abord.
    fn sessions_of(&self, identity: &[u8; 32]) -> Vec<u32> {
        let mut v: Vec<(Instant, u32)> = self.peers.iter().filter_map(|(s, p)| p.active().filter(|u| u.identity == *identity).map(|u| (u.joined, *s))).collect();
        v.sort_unstable();
        v.into_iter().map(|(_, s)| s).collect()
    }

    /// Montre ce pseudo sur toutes les connexions de cette personne.
    async fn apply_nick(&mut self, identity: &[u8; 32], nick: &str) {
        for session in self.sessions_of(identity) {
            if let Some(State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) {
                u.nick = nick.to_string();
            }
            self.broadcast(&Control::UserRenamed { session, nick: nick.to_string() }, None, None).await;
        }
    }

    /// Droit « double_connection » retiré à quelqu'un de connecté deux fois : seule sa première connexion reste.
    async fn close_extra_connections(&mut self) {
        let mut all: Vec<(Instant, u32, [u8; 32], bool)> =
            self.peers.iter().filter_map(|(s, p)| p.active().map(|u| (u.joined, *s, u.identity, u.perms.contains(perm::DOUBLE_CONNECTION)))).collect();
        all.sort_unstable();
        let mut seen = HashSet::new();
        for (_, session, identity, allowed) in all {
            if !seen.insert(identity) && !allowed {
                self.kick_peer(session, "Ton rôle ne permet plus d'être connecté deux fois.", false).await;
            }
        }
    }

    async fn admin_set_group(&mut self, actor: u32, target: u32, group: &str, member: bool) {
        // Sur soi-même : ajouter ou retirer un rôle strictement inférieur au sien (contrôlé plus bas) ; jamais le sien ni un rôle supérieur.
        let allowed = if member { self.check_admin_additive(actor, target, perm::MANAGE_GROUPS) } else { self.check_admin(actor, target, perm::MANAGE_GROUPS, true) };
        if let Err(m) = allowed {
            self.notice(actor, m).await;
            return;
        }
        let Some(g) = self.groups.get(group).cloned() else {
            self.notice(actor, "Ce rôle n'existe pas.").await;
            return;
        };
        let actor_priority = self.peers.get(&actor).and_then(|p| p.active()).map_or(0, |u| u.priority);
        if g.priority >= actor_priority {
            self.notice(actor, "Tu ne peux gérer que des rôles inférieurs au tien.").await;
            return;
        }
        let (actor_nick, target_nick, identity) = {
            let a = self.peers.get(&actor).and_then(|p| p.active()).map(|u| u.nick.clone()).unwrap_or_default();
            let Some((tn, ti)) = self.peers.get(&target).and_then(|p| p.active()).map(|u| (u.nick.clone(), u.identity)) else { return };
            (a, tn, ti)
        };
        {
            let rec = self.identities.entry(&identity);
            rec.groups.retain(|x| x != group);
            if member {
                rec.groups.push(group.to_string());
            }
        }
        if let Err(e) = self.identities.save() {
            slog!("ATTENTION : rôles non enregistrés sur disque : {e}");
        }
        let all = self.identities.get(&identity).map(|r| r.groups.clone()).unwrap_or_default();
        let groups = self.groups.known(&all);
        let perms = self.groups.permissions_of(&groups);
        let priority = self.groups.priority_of(&groups);
        if let Some(State::Active(u)) = self.peers.get_mut(&target).map(|p| &mut p.state) {
            u.groups = groups.clone();
            u.perms = perms.clone();
            u.priority = priority;
        }
        slog!("{actor_nick} {} le rôle « {group} » à {target_nick}", if member { "donne" } else { "retire" });
        self.queue(target, &Control::YouAre { groups: groups.clone(), permissions: perms.into_iter().collect() }).await;
        self.broadcast(&Control::UserGroups { session: target, groups }, None, None).await;
        self.send_admin_details(target).await;
        self.recompute_rights().await; // son éventuelle deuxième connexion
    }

    async fn notice(&mut self, session: u32, text: &str) {
        self.queue(session, &Control::Notice { text: text.to_string() }).await;
    }

    /// Met un message de contrôle en file pour une session et l'envoie tout de suite.
    async fn queue(&mut self, session: u32, ctl: &Control) {
        if let Some(p) = self.peers.get_mut(&session) {
            if p.active().is_some() {
                p.ctl_tx.push(ctl.encode());
            }
        }
        self.flush(session).await;
    }

    /// Diffuse à tous les utilisateurs actifs (ou à ceux d'un salon), sauf éventuellement un.
    async fn broadcast(&mut self, ctl: &Control, only_channel: Option<u32>, except: Option<u32>) {
        let body = ctl.encode();
        let targets: Vec<u32> = self
            .peers
            .iter_mut()
            .filter(|(s, p)| {
                Some(**s) != except && p.active().is_some_and(|u| only_channel.map_or(true, |c| u.channel == c))
            })
            .map(|(s, p)| {
                p.ctl_tx.push(body.clone());
                *s
            })
            .collect();
        for s in targets {
            self.flush(s).await;
        }
    }

    /// Envoie ce qui est à (re)transmettre pour une session.
    async fn flush(&mut self, session: u32) {
        let Some(p) = self.peers.get_mut(&session) else { return };
        let due = p.ctl_tx.due(Instant::now());
        for (seq, body) in due {
            let bytes = p.chan.sealer.seal(&Message::Reliable { seq, body });
            let _ = self.socket.send_to(&bytes, p.addr).await;
        }
    }

    /// Retransmissions périodiques.
    async fn pump(&mut self) {
        let sessions: Vec<u32> = self.peers.iter().filter(|(_, p)| p.ctl_tx.in_flight() > 0).map(|(s, _)| *s).collect();
        for s in sessions {
            self.flush(s).await;
        }
    }

    // ------------------------------------------------------------ voix

    async fn relay_voice(&mut self, from_session: u32, seq: u32, payload: Vec<u8>) {
        let Some(sender) = self.peers.get(&from_session).and_then(|p| p.active()) else { return };
        if sender.muted || sender.silenced {
            return; // un utilisateur muet ne peut pas parler, même avec un client modifié
        }
        let (channel, identity) = (sender.channel, sender.identity); // on ne s'entend pas par sa deuxième connexion
        // Le champ `speaker` envoyé par le client est ignoré : l'identité vient de la session authentifiée.
        let out: Vec<(SocketAddr, Vec<u8>)> = self
            .peers
            .iter()
            .filter(|(_, p)| p.active().is_some_and(|u| u.identity != identity && u.channel == channel && !u.deafened))
            .map(|(_, p)| {
                let msg = Message::Voice { speaker: from_session, seq, payload: payload.clone() };
                (p.addr, p.chan.sealer.seal(&msg))
            })
            .collect();
        for (addr, bytes) in out {
            let _ = self.socket.send_to(&bytes, addr).await;
        }
    }

    async fn send(&self, session: u32, msg: &Message) {
        if let Some(p) = self.peers.get(&session) {
            let _ = self.socket.send_to(&p.chan.sealer.seal(msg), p.addr).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hms;

    #[test]
    fn hms_formatting() {
        assert_eq!(hms(0), "00:00:00");
        assert_eq!(hms(3661), "01:01:01");
        assert_eq!(hms(86_399), "23:59:59");
        assert_eq!(hms(86_400 + 5), "00:00:05");
    }
}
