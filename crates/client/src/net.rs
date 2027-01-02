//! Réseau du client : connexion, émission de la voix (avec détection d'activité),
//! réception, maintien de la connexion.

use std::io;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use riftcom_protocol::{fingerprint, Channel, ClientHandshake, DenyReason, Identity, Message, Opener, Sealer, Secret};

use crate::codec::{Encoder, FRAME, MAX_ENCODED, SAMPLE_RATE};
use crate::control::ControlLink;
use crate::echo::{Canceller, Speakers};
use crate::playout::Playout;
use crate::resample::LinearResampler;

pub const DEFAULT_PORT: u16 = 9987;
/// Silence du serveur (en ms) au bout duquel la liaison est considérée perdue.
const LOST_AFTER_MS: u64 = 8_000;

/// Ajoute le port par défaut si absent : c'est la forme sous laquelle un serveur est mémorisé.
pub fn normalize(server: &str) -> String {
    if server.contains(':') { server.to_string() } else { format!("{server}:{DEFAULT_PORT}") }
}

/// Toutes les adresses d'un nom, IPv4 d'abord (un nom comme « localhost » en a souvent deux : on les essaie toutes).
fn resolve_all(server: &str) -> io::Result<Vec<SocketAddr>> {
    let addrs = order_addrs(normalize(server).to_socket_addrs()?.collect());
    if addrs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "adresse introuvable"));
    }
    Ok(addrs)
}

/// IPv4 avant IPv6, sans doublon, en gardant l'ordre d'origine dans chaque famille.
fn order_addrs(addrs: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let mut out: Vec<SocketAddr> = Vec::new();
    for a in addrs.iter().filter(|a| a.is_ipv4()).chain(addrs.iter().filter(|a| a.is_ipv6())) {
        if !out.contains(a) {
            out.push(*a);
        }
    }
    out
}

#[derive(Debug)]
pub enum ConnectError {
    Io(io::Error),
    /// Pas de réponse du serveur.
    Timeout(String),
    /// L'utilisateur (ou l'empreinte épinglée) a refusé la clé d'identité du serveur.
    Untrusted,
    /// Le serveur a répondu, mais pas avec les bonnes clés : ce n'est pas le serveur attendu.
    ServerAuthFailed,
    Denied(DenyReason),
    /// Le serveur parle une autre version du protocole (`server` : sa version, `client` : la nôtre).
    VersionMismatch { server: u8, client: u8 },
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::Io(e) => write!(f, "{e}"),
            ConnectError::Timeout(t) => write!(f, "pas de réponse de {t}"),
            ConnectError::VersionMismatch { server, client } if server < client => {
                write!(f, "ce serveur est trop ancien (protocole v{server}, ton client est en v{client}) : mets-le à jour")
            }
            ConnectError::VersionMismatch { server, client } => {
                write!(f, "ce serveur est plus récent (protocole v{server}, ton client est en v{client}) : mets ton client à jour")
            }
            ConnectError::Untrusted => write!(f, "serveur non approuvé : connexion abandonnée (rien n'a été envoyé)"),
            ConnectError::ServerAuthFailed => write!(f, "le serveur n'a pas pu prouver son identité"),
            ConnectError::Denied(DenyReason::BadPassword) => {
                write!(f, "mot de passe refusé (voir --password ou la variable RIFTCOM_PASSWORD)")
            }
            ConnectError::Denied(DenyReason::ServerFull) => write!(f, "serveur plein"),
            ConnectError::Denied(DenyReason::BadRequest) => write!(f, "requête refusée par le serveur"),
            ConnectError::Denied(DenyReason::Banned) => write!(f, "tu es banni de ce serveur"),
            ConnectError::Denied(DenyReason::BadIdentity) => write!(f, "le serveur a refusé ta preuve d'identité"),
            ConnectError::Denied(DenyReason::BadToken) => write!(f, "clé de privilège invalide ou déjà utilisée"),
        }
    }
}
impl std::error::Error for ConnectError {}
impl From<io::Error> for ConnectError {
    fn from(e: io::Error) -> Self {
        ConnectError::Io(e)
    }
}

pub struct Connection {
    pub sock: UdpSocket,
    pub session: u32,
    pub sealer: Arc<Sealer>,
    pub opener: Arc<Opener>,
    pub server_fingerprint: String,
}

fn is_retryable(e: &io::Error) -> bool {
    // Timeout, ou ICMP « port inaccessible » (Windows) : on réessaie.
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionRefused
    )
}

/// Établit une session chiffrée, vérifie l'identité du serveur, puis s'authentifie.
///
/// `trust(adresse, clé_publique_du_serveur)` est appelée AVANT l'envoi du pseudo et du mot de passe ;
/// si elle renvoie `false`, la connexion est abandonnée sans rien révéler.
///
/// `identity` prouve qui tu es (voir `riftcom_protocol::identity`) ; `token` : clé de privilège éventuelle (vide sinon).
#[allow(clippy::too_many_arguments)]
pub fn connect(
    server: &str,
    nick: &str,
    channel: u32,
    password: &str,
    identity: &Identity,
    token: &str,
    trust: &mut dyn FnMut(&str, &[u8; 32]) -> bool,
) -> Result<Connection, ConnectError> {
    let targets = resolve_all(server)?;
    let host_key = normalize(server);
    let mut buf = [0u8; 2048];

    // 1. Poignée de main, avec chaque adresse du nom tour à tour (le serveur n'écoute peut-être que sur l'une d'elles).
    let attempts = if targets.len() > 1 { 3 } else { 5 };
    let mut found: Option<(riftcom_protocol::ServerHelloInfo, SocketAddr)> = None;
    for target in &targets {
        let sock = UdpSocket::bind(if target.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
        sock.connect(target)?;
        sock.set_read_timeout(Some(Duration::from_millis(700)))?;
        let hs = ClientHandshake::new();
        let hello = hs.hello();
        for _ in 0..attempts {
            sock.send(&hello)?;
            match sock.recv(&mut buf) {
                Ok(n) => {
                    if let Some(server) = riftcom_protocol::frame::parse_version_notice(&buf[..n]) {
                        return Err(ConnectError::VersionMismatch { server, client: riftcom_protocol::frame::VERSION });
                    }
                    if let Ok(i) = hs.finish(&buf[..n]) {
                        found = Some((i, *target));
                        break;
                    }
                }
                Err(e) if is_retryable(&e) => {}
                Err(e) => return Err(e.into()),
            }
        }
        if let Some((info, target)) = found.take() {
            // On garde cette socket pour la suite.
            return connect_established(sock, target, info, &host_key, nick, channel, password, identity, token, trust);
        }
    }
    let tried: Vec<String> = targets.iter().map(|t| t.to_string()).collect();
    Err(ConnectError::Timeout(tried.join(" / ")))
}

/// Suite de `connect` une fois la poignée de main faite avec `target` : empreinte du serveur, puis authentification.
#[allow(clippy::too_many_arguments)]
fn connect_established(
    sock: UdpSocket,
    target: SocketAddr,
    info: riftcom_protocol::ServerHelloInfo,
    host_key: &str,
    nick: &str,
    channel: u32,
    password: &str,
    identity: &Identity,
    token: &str,
    trust: &mut dyn FnMut(&str, &[u8; 32]) -> bool,
) -> Result<Connection, ConnectError> {
    let mut buf = [0u8; 2048];
    // 2. Identité du serveur : vérifiée avant de révéler quoi que ce soit.
    if !trust(host_key, &info.static_pub) {
        return Err(ConnectError::Untrusted);
    }
    let chan = Channel::client(&info.keys, info.session);
    let (sealer, opener) = (Arc::new(chan.sealer), Arc::new(chan.opener));

    // 3. Authentification. Chaque tentative utilise un nouveau compteur (sinon l'anti-rejeu du serveur la refuserait).
    let mut bad_auth = false;
    for _ in 0..5 {
        let join = Message::Join {
            nick: nick.to_string(),
            channel,
            password: Secret(password.to_string()),
            identity: identity.public(),
            signature: identity.sign_join(&info.keys.transcript),
            token: Secret(token.to_string()),
        };
        sock.send(&sealer.seal(&join))?;
        match sock.recv(&mut buf) {
            Ok(n) => match opener.open(&buf[..n]) {
                Ok(Message::JoinAck { session }) => {
                    return Ok(Connection {
                        sock,
                        session,
                        sealer,
                        opener,
                        server_fingerprint: fingerprint(&info.static_pub),
                    });
                }
                Ok(Message::Denied { reason }) => return Err(ConnectError::Denied(reason)),
                Ok(_) => {}
                Err(_) => bad_auth = true,
            },
            Err(e) if is_retryable(&e) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(if bad_auth { ConnectError::ServerAuthFailed } else { ConnectError::Timeout(target.to_string()) })
}

/// État partagé de la liaison (mesure de latence, détection de coupure).
pub struct Link {
    epoch: Instant,
    last_pong_ms: AtomicU64,
    rtt_ms: AtomicU64,
    lost: AtomicBool,
}

impl Link {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { epoch: Instant::now(), last_pong_ms: AtomicU64::new(0), rtt_ms: AtomicU64::new(0), lost: AtomicBool::new(false) })
    }
    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }
    pub fn rtt_ms(&self) -> u64 {
        self.rtt_ms.load(Ordering::Relaxed)
    }
    /// Vrai quand le serveur ne répond plus depuis longtemps.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}

/// Reçoit voix, contrôle et réponses ; alimente le `Playout` et le `ControlLink`.
pub fn spawn_receiver(
    sock: UdpSocket,
    opener: Arc<Opener>,
    ctl: Arc<ControlLink>,
    playout: Arc<Mutex<Playout>>,
    link: Arc<Link>,
    stop: Arc<AtomicBool>,
    verbose: bool,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let _ = sock.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 2048];
        let mut last_prune = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            if let Ok(n) = sock.recv(&mut buf) {
                match opener.open(&buf[..n]) {
                    Ok(Message::Voice { speaker, seq, payload }) => {
                        let now = Instant::now();
                        playout.lock().unwrap_or_else(|e| e.into_inner()).on_voice(speaker, seq, &payload, now);
                    }
                    Ok(Message::WhisperedVoice { speaker, seq, forced, payload }) => {
                        let now = Instant::now();
                        playout.lock().unwrap_or_else(|e| e.into_inner()).on_whisper(speaker, seq, forced, &payload, now);
                    }
                    Ok(Message::Reliable { seq, body }) => ctl.on_reliable(seq, body),
                    Ok(Message::Ack { next }) => ctl.on_ack(next),
                    Ok(Message::Pong { nonce }) => {
                        let now = link.now_ms();
                        link.last_pong_ms.store(now, Ordering::Relaxed);
                        let rtt = now.saturating_sub(nonce);
                        link.rtt_ms.store(rtt, Ordering::Relaxed);
                        if verbose {
                            eprintln!("[net] latence aller-retour : {rtt} ms");
                        }
                    }
                    _ => {}
                }
            } // timeout / ICMP : on boucle
            if last_prune.elapsed() > Duration::from_secs(1) {
                playout.lock().unwrap_or_else(|e| e.into_inner()).prune(Instant::now());
                last_prune = Instant::now();
            }
        }
    })
}

/// Retransmissions du contrôle toutes les 100 ms ; ping toutes les 2 s ; sans réponse pendant
/// 8 s, la liaison est déclarée perdue (`Link::is_lost`).
pub fn spawn_keepalive(
    sock: UdpSocket,
    sealer: Arc<Sealer>,
    ctl: Arc<ControlLink>,
    link: Arc<Link>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        link.last_pong_ms.store(link.now_ms(), Ordering::Relaxed);
        let mut ticks = 0u64;
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(100));
            ticks += 1;
            ctl.pump();
            if ticks % 20 != 0 {
                continue;
            }
            let _ = sock.send(&sealer.seal(&Message::Ping { nonce: link.now_ms() }));
            let silent_for = link.now_ms().saturating_sub(link.last_pong_ms.load(Ordering::Relaxed));
            if silent_for > LOST_AFTER_MS {
                link.lost.store(true, Ordering::Relaxed);
            }
        }
    })
}

/// Amplification maximale du micro (en pour cent).
pub const MAX_MIC_GAIN_PERCENT: u32 = 300;

/// Un son du soundboard en cours d'envoi.
struct SoundTx {
    samples: Arc<Vec<f32>>,
    pos: usize,
    /// 0 : mon salon ; sinon numéro du profil de chuchotement.
    slot: u8,
    /// Le micro ne passe pas pendant le son.
    cut_mic: bool,
}

/// Réglages et mesures de l'émission, partagés entre l'émetteur (thread audio) et l'interface.
pub struct TxControls {
    level_bits: AtomicU32,
    speaking: AtomicBool,
    vad_bits: AtomicU32,
    /// Amplification du micro, en pour cent (100 = inchangé).
    gain_pct: AtomicU32,
    /// Réduction de bruit (RNNoise) avant détection de voix et encodage.
    denoise: AtomicBool,
    bitrate_bps: AtomicU32,
    ptt_mode: AtomicBool,
    ptt_held: AtomicBool,
    whisper_slot: AtomicU8,
    sound: Mutex<Option<SoundTx>>,
    /// Profil vers lequel part ce qui est émis en ce moment, voix ou son (0 : le salon, ou rien).
    sending_slot: AtomicU8,
    /// Le micro est coupé par un son du soundboard en ce moment.
    mic_cut: AtomicBool,
    /// Le micro parle dans l'autre onglet : rien n'en part ici (un son du soundboard déjà lancé, lui, se termine).
    paused: AtomicBool,
    /// Le son du micro arrive saturé du système (lu une fois par l'interface).
    clipping: AtomicBool,
}

impl TxControls {
    pub fn new(vad_threshold: f32, bitrate_bps: u32) -> Arc<Self> {
        Arc::new(Self {
            level_bits: AtomicU32::new(0f32.to_bits()),
            speaking: AtomicBool::new(false),
            vad_bits: AtomicU32::new(vad_threshold.to_bits()),
            gain_pct: AtomicU32::new(100),
            denoise: AtomicBool::new(false),
            bitrate_bps: AtomicU32::new(bitrate_bps),
            ptt_mode: AtomicBool::new(false),
            ptt_held: AtomicBool::new(false),
            whisper_slot: AtomicU8::new(0),
            sound: Mutex::new(None),
            sending_slot: AtomicU8::new(0),
            mic_cut: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            clipping: AtomicBool::new(false),
        })
    }
    /// Profil de chuchotement réellement en cours d'émission, fin de mot comprise (0 : aucun).
    pub fn sending_slot(&self) -> u8 {
        self.sending_slot.load(Ordering::Relaxed)
    }
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
    /// Le son du micro arrive-t-il saturé du système ? Répond oui une seule fois par saturation constatée.
    pub fn take_clipping(&self) -> bool {
        self.clipping.swap(false, Ordering::Relaxed)
    }
    /// Un son du soundboard retient-il le micro en ce moment (le son, puis un court instant après) ?
    pub fn mic_cut(&self) -> bool {
        self.mic_cut.load(Ordering::Relaxed)
    }
    fn sound_lock(&self) -> std::sync::MutexGuard<'_, Option<SoundTx>> {
        self.sound.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Envoie ce son (48 kHz mono) comme une voix ; il remplace celui qui serait en cours.
    pub fn start_sound(&self, samples: Arc<Vec<f32>>, slot: u8, cut_mic: bool) {
        *self.sound_lock() = (!samples.is_empty()).then_some(SoundTx { samples, pos: 0, slot, cut_mic });
    }
    pub fn stop_sound(&self) {
        *self.sound_lock() = None;
    }
    pub fn sound_active(&self) -> bool {
        self.sound_lock().is_some()
    }
    /// Les 20 ms suivantes du son en cours (complétées par du silence à la fin) : (échantillons, destination, micro coupé).
    fn next_sound_frame(&self) -> Option<(Vec<f32>, u8, bool)> {
        let mut guard = self.sound_lock();
        let s = guard.as_mut()?;
        let end = (s.pos + FRAME).min(s.samples.len());
        let mut frame = s.samples[s.pos..end].to_vec();
        frame.resize(FRAME, 0.0);
        s.pos = end;
        let out = (frame, s.slot, s.cut_mic);
        if end == s.samples.len() {
            *guard = None;
        }
        Some(out)
    }
    /// Profil de chuchotement dont la touche est tenue (0 : voix normale, dans le salon).
    pub fn set_whisper_slot(&self, slot: u8) {
        self.whisper_slot.store(slot, Ordering::Relaxed);
    }
    pub fn whisper_slot(&self) -> u8 {
        self.whisper_slot.load(Ordering::Relaxed)
    }
    /// Mode « push-to-talk » : le micro n'émet que touche enfoncée, sans tenir compte du seuil de voix.
    pub fn set_ptt_mode(&self, on: bool) {
        self.ptt_mode.store(on, Ordering::Relaxed);
    }
    pub fn ptt_mode(&self) -> bool {
        self.ptt_mode.load(Ordering::Relaxed)
    }
    /// La touche de push-to-talk est-elle enfoncée en ce moment ?
    pub fn set_ptt_held(&self, held: bool) {
        self.ptt_held.store(held, Ordering::Relaxed);
    }
    pub fn ptt_held(&self) -> bool {
        self.ptt_held.load(Ordering::Relaxed)
    }
    /// Niveau récent du micro (RMS, avec une retombée progressive pour qu'un affichage ne rate pas les pics).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }
    pub fn is_speaking(&self) -> bool {
        self.speaking.load(Ordering::Relaxed)
    }
    pub fn vad(&self) -> f32 {
        f32::from_bits(self.vad_bits.load(Ordering::Relaxed))
    }
    pub fn set_vad(&self, threshold: f32) {
        self.vad_bits.store(threshold.max(0.0).to_bits(), Ordering::Relaxed);
    }
    /// Niveau du micro en pour cent : 100 = tel quel, plus pour un micro faible, moins pour un micro qui sature.
    /// Il agit avant la détection de voix, le niveau affiché et l'encodage.
    pub fn set_gain_percent(&self, percent: u32) {
        self.gain_pct.store(percent.min(MAX_MIC_GAIN_PERCENT), Ordering::Relaxed);
    }
    pub fn gain_percent(&self) -> u32 {
        self.gain_pct.load(Ordering::Relaxed)
    }
    /// Active ou coupe la réduction de bruit (souffle, ventilateur, clavier…). Agit après le niveau du micro, avant le seuil de voix.
    pub fn set_noise_suppression(&self, on: bool) {
        self.denoise.store(on, Ordering::Relaxed);
    }
    pub fn noise_suppression(&self) -> bool {
        self.denoise.load(Ordering::Relaxed)
    }
    pub fn bitrate_bps(&self) -> u32 {
        self.bitrate_bps.load(Ordering::Relaxed)
    }
    pub fn set_bitrate_bps(&self, bps: u32) {
        self.bitrate_bps.store(bps, Ordering::Relaxed);
    }
}

/// Chaîne d'émission : PCM mono (à la fréquence de la carte son) -> 48 kHz -> VAD -> Opus -> UDP.
pub struct Transmitter {
    /// Par où partent les paquets ; `None` : essai du micro, rien ne peut partir.
    link: Option<(UdpSocket, Arc<Sealer>)>,
    /// Numérotation propre à chaque flux (voix du salon, chuchotement) : les deux peuvent être émis en même temps.
    seq_voice: u32,
    seq_whisper: u32,
    enc: Encoder,
    /// Encodeur du soundboard, créé au premier son.
    sound_enc: Option<Encoder>,
    /// Débruiteur RNNoise, créé à la première utilisation (il garde un peu d'historique entre les trames).
    denoiser: Option<Box<nnnoiseless::DenoiseState<'static>>>,
    /// Ce que jouent les haut-parleurs, et l'anti-écho qui s'en sert (créé quand l'option est activée).
    speakers: Option<Arc<Speakers>>,
    canceller: Option<Box<Canceller>>,
    resampler: Option<LinearResampler>,
    pending: Vec<f32>,
    scratch: Vec<f32>,
    vad_threshold: f32,
    hangover: u32,
    speaking: bool,
    verbose: bool,
    meter_frames: u32,
    meter_peak: f32,
    muted: Option<Arc<AtomicBool>>,
    controls: Option<Arc<TxControls>>,
    /// Aucun micro : seuls les sons du soundboard partent.
    no_mic: bool,
    applied_bitrate: u32,
    sound_bitrate: u32,
    /// Profil de chuchotement en cours d'émission, conservé pendant la fin du mot après le relâchement de la touche.
    whisper_latch: u8,
    whisper_tail: u32,
    /// Trames pendant lesquelles le micro reste coupé après un son : les haut-parleurs le jouent encore un peu.
    cut_tail: u32,
    /// Monte à chaque trame saturée, redescend aux autres.
    clip_score: u32,
    pub packets_sent: u64,
}

/// Au-delà, le système est au maximum de ce qu'il peut transmettre : le haut du son est coupé.
const CLIP_LEVEL: f32 = 0.97;
/// Échantillons à ce niveau pour dire une trame saturée (un pic isolé ne compte pas).
const CLIP_SAMPLES: usize = 5;
const CLIP_RISE: u32 = 4;
/// Environ 0,4 s de trames saturées ; jamais atteint si moins d'une trame sur cinq l'est.
const CLIP_SCORE: u32 = 80;

/// En push-to-talk, on prolonge de 120 ms après le relâchement pour ne pas couper la fin du mot.
const PTT_TAIL_FRAMES: u32 = 6;
/// 300 ms : le temps que la fin d'un son sorte des haut-parleurs et ne soit pas reprise par le micro.
const CUT_TAIL_FRAMES: u32 = 15;

/// Après la dernière trame « parlée », on continue d'émettre 300 ms pour ne pas couper les fins de mots.
const HANGOVER_FRAMES: u32 = 15;

impl Transmitter {
    pub fn new(sock: UdpSocket, sealer: Arc<Sealer>, device_rate: u32, vad_threshold: f32, verbose: bool) -> Result<Self, String> {
        Self::build(Some((sock, sealer)), device_rate, vad_threshold, verbose)
    }

    /// Pour essayer le micro sans être connecté : mêmes traitements et mêmes mesures, mais aucun accès au réseau.
    pub fn without_network(device_rate: u32, vad_threshold: f32) -> Result<Self, String> {
        Self::build(None, device_rate, vad_threshold, false)
    }

    fn build(link: Option<(UdpSocket, Arc<Sealer>)>, device_rate: u32, vad_threshold: f32, verbose: bool) -> Result<Self, String> {
        let resampler = (device_rate != SAMPLE_RATE).then(|| LinearResampler::new(device_rate, SAMPLE_RATE));
        Ok(Self {
            link,
            seq_voice: 0,
            seq_whisper: 0,
            enc: Encoder::new()?,
            sound_enc: None,
            denoiser: None,
            speakers: None,
            canceller: None,
            resampler,
            pending: Vec::with_capacity(FRAME * 4),
            scratch: Vec::new(),
            vad_threshold,
            hangover: 0,
            speaking: false,
            verbose,
            meter_frames: 0,
            meter_peak: 0.0,
            muted: None,
            controls: None,
            no_mic: false,
            applied_bitrate: 0,
            sound_bitrate: 0,
            whisper_latch: 0,
            whisper_tail: 0,
            cut_tail: 0,
            clip_score: 0,
            packets_sent: 0,
        })
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    /// Réglages partagés (seuil de voix, débit) et mesures (niveau, « je parle »).
    pub fn set_controls(&mut self, controls: Arc<TxControls>) {
        self.controls = Some(controls);
    }

    /// Drapeau « micro coupé » partagé avec l'interface : tant qu'il est levé, rien n'est capté ni envoyé.
    pub fn set_mute_flag(&mut self, flag: Arc<AtomicBool>) {
        self.muted = Some(flag);
    }

    /// Anti-écho : il retire du micro ce que ces haut-parleurs jouent, tant qu'il y est activé.
    pub fn set_speakers(&mut self, speakers: Arc<Speakers>) {
        self.speakers = Some(speakers);
    }

    /// Aucun micro disponible : ni seuil de voix ni touche ne peuvent ouvrir l'émission.
    pub fn set_no_mic(&mut self) {
        self.no_mic = true;
    }

    /// Fournit du PCM mono ; émet autant de trames de 20 ms que possible.
    pub fn feed(&mut self, mono: &[f32]) {
        if self.muted.as_ref().is_some_and(|m| m.load(Ordering::Relaxed)) {
            self.pending.clear();
            if let Some(c) = &mut self.canceller {
                c.skip();
            }
            self.hangover = 0;
            self.cut_tail = 0;
            if self.speaking {
                self.speaking = false;
                eprintln!("[mic] silence");
            }
            if let Some(c) = &self.controls {
                c.speaking.store(false, Ordering::Relaxed);
                c.level_bits.store(0f32.to_bits(), Ordering::Relaxed);
                c.sending_slot.store(0, Ordering::Relaxed);
                c.mic_cut.store(false, Ordering::Relaxed);
                c.stop_sound(); // le serveur refuse tout ce qui vient de quelqu'un de muet
            }
            return;
        }
        match &mut self.resampler {
            Some(r) => {
                self.scratch.clear();
                r.process(mono, &mut self.scratch);
                self.pending.extend_from_slice(&self.scratch);
            }
            None => self.pending.extend_from_slice(mono),
        }
        let mut offset = 0;
        while self.pending.len() - offset >= FRAME {
            let frame: Vec<f32> = self.pending[offset..offset + FRAME].to_vec();
            offset += FRAME;
            self.process_frame(&frame);
        }
        self.pending.drain(..offset);
    }

    /// RNNoise travaille par 480 échantillons (10 ms) à 48 kHz, en échelle 16 bits : une trame de 20 ms en fait deux.
    fn denoise(&mut self, frame: &[f32]) -> Vec<f32> {
        const HALF: usize = nnnoiseless::DenoiseState::FRAME_SIZE;
        const SCALE: f32 = 32768.0;
        debug_assert_eq!(FRAME, 2 * HALF);
        let state = self.denoiser.get_or_insert_with(nnnoiseless::DenoiseState::new);
        let mut out = vec![0.0f32; frame.len()];
        let mut input = [0.0f32; HALF];
        let mut output = [0.0f32; HALF];
        for (src, dst) in frame.chunks_exact(HALF).zip(out.chunks_exact_mut(HALF)) {
            for (i, x) in input.iter_mut().zip(src) {
                *i = x * SCALE;
            }
            state.process_frame(&mut output, &input);
            for (d, o) in dst.iter_mut().zip(&output) {
                *d = (o / SCALE).clamp(-1.0, 1.0);
            }
        }
        out
    }

    fn process_frame(&mut self, frame: &[f32]) {
        let mut sound = self.controls.as_ref().and_then(|c| c.next_sound_frame());
        let cut_by_sound = if sound.as_ref().is_some_and(|(_, _, cut_mic)| *cut_mic) {
            self.cut_tail = CUT_TAIL_FRAMES;
            true
        } else if self.cut_tail > 0 {
            self.cut_tail -= 1;
            true
        } else {
            false
        };
        let paused = self.controls.as_ref().is_some_and(|c| c.is_paused());
        let cut = cut_by_sound || paused;
        let clipped = frame.iter().filter(|x| x.abs() >= CLIP_LEVEL).count() >= CLIP_SAMPLES; // avant tout traitement
        // Anti-écho en tout premier : il compare le micro tel quel à ce qui vient d'être joué.
        let cleaned: Vec<f32>;
        let frame: &[f32] = match self.speakers.as_ref().filter(|s| s.enabled() && !paused && !self.no_mic) {
            Some(s) => {
                cleaned = self.canceller.get_or_insert_with(|| Box::new(Canceller::new())).process(frame, s, Instant::now());
                &cleaned
            }
            None => {
                self.canceller = None;
                frame
            }
        };
        // Niveau du micro réglé par l'utilisateur : appliqué ensuite, pour que seuil, vumètre et voix envoyée en tiennent compte.
        let gain = self.controls.as_ref().map_or(1.0, |c| c.gain_percent() as f32 / 100.0);
        let amplified: Vec<f32>;
        let frame: &[f32] = if (gain - 1.0).abs() > f32::EPSILON {
            amplified = frame.iter().map(|x| (x * gain).clamp(-1.0, 1.0)).collect();
            &amplified
        } else {
            frame
        };
        let denoised: Vec<f32>;
        let frame: &[f32] = if self.controls.as_ref().is_some_and(|c| c.noise_suppression() && !paused) {
            denoised = self.denoise(frame);
            &denoised
        } else {
            self.denoiser = None; // option coupée : on repart d'un état neuf à la prochaine activation
            frame
        };
        let rms = (frame.iter().map(|x| x * x).sum::<f32>() / FRAME as f32).sqrt();
        if let Some(c) = &self.controls {
            self.vad_threshold = c.vad();
            let prev = f32::from_bits(c.level_bits.load(Ordering::Relaxed));
            // Micro coupé par un son : le vumètre montre ce qui passe, donc rien.
            c.level_bits.store(if cut { 0.0 } else { rms.max(prev * 0.85) }.to_bits(), Ordering::Relaxed);
            c.mic_cut.store(cut_by_sound && !self.no_mic, Ordering::Relaxed);
            let wanted = c.bitrate_bps();
            if wanted != self.applied_bitrate {
                self.enc.set_bitrate(wanted);
                self.applied_bitrate = wanted;
            }
        }
        if self.verbose {
            self.meter_peak = self.meter_peak.max(rms);
            self.meter_frames += 1;
            if self.meter_frames >= 50 {
                eprintln!("[mic] niveau max sur 1 s : {:.4} (seuil {:.4})", self.meter_peak, self.vad_threshold);
                self.meter_frames = 0;
                self.meter_peak = 0.0;
            }
        }
        // Chuchotement : tant que sa touche est tenue (puis un court instant après), la voix part vers le profil
        // choisi, micro ouvert quoi qu'indique le seuil de voix, et NE part PAS dans le salon.
        let slot_now = self.controls.as_ref().map_or(0, |c| c.whisper_slot());
        let whisper_open = if self.no_mic {
            false
        } else if slot_now != 0 {
            self.whisper_latch = slot_now;
            self.whisper_tail = PTT_TAIL_FRAMES;
            true
        } else if self.whisper_tail > 0 {
            self.whisper_tail -= 1;
            true
        } else {
            false
        };
        let ptt = self.controls.as_ref().is_some_and(|c| c.ptt_mode());
        let open = if ptt { self.controls.as_ref().is_some_and(|c| c.ptt_held()) } else { rms >= self.vad_threshold };
        if whisper_open {
            self.hangover = 0; // pas de reste de voix « salon » après l'annonce
        } else if open && !self.no_mic {
            self.hangover = if ptt { PTT_TAIL_FRAMES } else { HANGOVER_FRAMES };
        }
        if cut {
            self.hangover = 0;
        }
        if paused {
            self.whisper_tail = 0;
        }
        let mic_open = !cut && (whisper_open || self.hangover > 0);
        if !whisper_open && mic_open {
            self.hangover -= 1;
        }
        // Même sans rien envoyer : un micro trop fort sature déjà avec le bruit de la pièce.
        if !cut && !self.no_mic {
            self.clip_score = if clipped { self.clip_score + CLIP_RISE } else { self.clip_score.saturating_sub(1) };
            if self.clip_score >= CLIP_SCORE {
                self.clip_score = 0;
                if let Some(c) = &self.controls {
                    c.clipping.store(true, Ordering::Relaxed);
                }
            }
        }
        let mic_slot = if whisper_open && !cut { self.whisper_latch } else { 0 };
        // Micro resté ouvert et deux chuchotements à la fois : ils partageraient le même flux. La voix en direct l'emporte.
        if sound.as_ref().is_some_and(|(_, slot, _)| mic_open && *slot != 0 && mic_slot != 0 && *slot != mic_slot) {
            sound = None;
            if let Some(c) = &self.controls {
                c.stop_sound();
            }
        }
        let should_send = mic_open || sound.is_some();
        if let Some(c) = &self.controls {
            let slot = sound.as_ref().map_or(0, |(_, slot, _)| *slot);
            c.sending_slot.store(if slot != 0 { slot } else { mic_slot }, Ordering::Relaxed);
        }
        if should_send != self.speaking {
            self.speaking = should_send;
            if let Some(c) = &self.controls {
                c.speaking.store(should_send, Ordering::Relaxed);
            }
            if self.link.is_some() {
                eprintln!("[mic] {}", if should_send { "transmission" } else { "silence" });
            }
        }
        let Some((mut sound, slot, _)) = sound else {
            if mic_open {
                self.send_mic(frame, mic_slot);
            }
            return;
        };
        if mic_open {
            if mic_slot == slot {
                sound.iter_mut().zip(frame).for_each(|(s, m)| *s = (*s + m).clamp(-1.0, 1.0));
            } else {
                self.send_mic(frame, mic_slot);
            }
        }
        self.send_sound(&sound, slot);
    }

    fn send_mic(&mut self, frame: &[f32], slot: u8) {
        let mut buf = [0u8; MAX_ENCODED];
        if let Ok(n) = self.enc.encode(frame, &mut buf) {
            self.send_packet(slot, &buf[..n]);
        }
    }

    fn send_sound(&mut self, frame: &[f32], slot: u8) {
        if self.sound_enc.is_none() {
            self.sound_enc = Encoder::new_audio().ok();
            self.sound_bitrate = 0;
        }
        let Some(enc) = &mut self.sound_enc else { return };
        let wanted = self.controls.as_ref().map_or(0, |c| c.bitrate_bps());
        if wanted != self.sound_bitrate {
            enc.set_bitrate(wanted);
            self.sound_bitrate = wanted;
        }
        let mut buf = [0u8; MAX_ENCODED];
        if let Ok(n) = enc.encode(frame, &mut buf) {
            self.send_packet(slot, &buf[..n]);
        }
    }

    fn send_packet(&mut self, slot: u8, payload: &[u8]) {
        let Some((sock, sealer)) = &self.link else { return };
        let payload = payload.to_vec();
        let seq = if slot != 0 { &mut self.seq_whisper } else { &mut self.seq_voice };
        // `speaker` est ignoré par le serveur : il met l'identité authentifiée de l'émetteur.
        let pkt = if slot != 0 { Message::WhisperVoice { slot, seq: *seq, payload } } else { Message::Voice { speaker: 0, seq: *seq, payload } };
        *seq = seq.wrapping_add(1);
        if sock.send(&sealer.seal(&pkt)).is_ok() {
            self.packets_sent += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riftcom_protocol::SessionKeys;

    /// Deux sockets reliées, et un canal chiffré (côté client pour l'émetteur, côté serveur pour le contrôle).
    fn pair() -> (UdpSocket, UdpSocket, Channel, Channel) {
        let a = UdpSocket::bind("127.0.0.1:0").unwrap();
        let b = UdpSocket::bind("127.0.0.1:0").unwrap();
        a.connect(b.local_addr().unwrap()).unwrap();
        b.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let keys = SessionKeys { c2s: [1; 32], s2c: [2; 32], transcript: [0; 32] };
        (a, b, Channel::client(&keys, 1), Channel::server(&keys, 1))
    }

    #[test]
    fn silence_sends_nothing_and_speech_sends_with_hangover() {
        let (a, b, client, server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        tx.feed(&vec![0.0; FRAME * 10]);
        assert_eq!(tx.packets_sent, 0);
        assert!(!tx.is_speaking());

        let loud: Vec<f32> = (0..FRAME).map(|i| 0.3 * (i as f32 * 0.1).sin()).collect();
        tx.feed(&loud);
        assert_eq!(tx.packets_sent, 1);
        assert!(tx.is_speaking());
        // Puis silence : 14 trames de hangover encore émises, puis plus rien.
        tx.feed(&vec![0.0; FRAME * 30]);
        assert_eq!(tx.packets_sent, 1 + (HANGOVER_FRAMES as u64 - 1));
        assert!(!tx.is_speaking());

        let mut buf = [0u8; 2048];
        let n = b.recv(&mut buf).unwrap();
        assert!(matches!(server.opener.open(&buf[..n]), Ok(Message::Voice { seq: 0, .. })));
    }

    /// Reçoit tout ce qui a été émis : (0 = salon ou numéro de profil, numéro de séquence).
    fn received(b: &UdpSocket, server: &Channel) -> Vec<(u8, u32)> {
        let (mut out, mut buf) = (Vec::new(), [0u8; 2048]);
        while let Ok(n) = b.recv(&mut buf) {
            out.push(match server.opener.open(&buf[..n]).unwrap() {
                Message::Voice { seq, .. } => (0, seq),
                Message::WhisperVoice { slot, seq, .. } => (slot, seq),
                m => panic!("{m:?}"),
            });
        }
        out
    }

    #[test]
    fn a_board_sound_is_sent_to_its_destination_with_or_without_the_mic() {
        let (a, b, client, server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let c = TxControls::new(0.01, 32_000);
        tx.set_controls(c.clone());
        let loud: Vec<f32> = (0..FRAME).map(|i| 0.3 * (i as f32 * 0.1).sin()).collect();
        let sound = Arc::new(vec![0.2; FRAME * 2 + 10]); // trois trames, la dernière complétée par du silence
        // Micro silencieux, vers mon salon : le son part quand même, puis s'arrête seul.
        c.start_sound(sound.clone(), 0, true);
        tx.feed(&vec![0.0; FRAME * 5]);
        assert_eq!(received(&b, &server), [(0, 0), (0, 1), (0, 2)]);
        assert!(!c.sound_active() && !tx.is_speaking());
        // Vers un profil, micro coupé : ma voix ne passe pas.
        c.start_sound(sound.clone(), 3, true);
        (0..3).for_each(|_| tx.feed(&loud));
        assert_eq!(c.sending_slot(), 3);
        assert_eq!(received(&b, &server), [(3, 0), (3, 1), (3, 2)]);
        assert!(c.mic_cut() && c.level() == 0.0, "micro montré coupé");
        // Juste après, ce que les haut-parleurs finissent de jouer ne repart pas par le micro ; puis il revient.
        (0..CUT_TAIL_FRAMES).for_each(|_| tx.feed(&loud));
        assert!(c.mic_cut() && received(&b, &server).is_empty());
        tx.feed(&loud);
        assert!(!c.mic_cut() && c.level() > 0.15);
        assert_eq!(received(&b, &server), [(0, 3)]);
        // Micro laissé ouvert : ma voix dans le salon et le son au profil, chacun avec sa numérotation continue.
        c.start_sound(sound.clone(), 3, false);
        (0..3).for_each(|_| tx.feed(&loud));
        assert_eq!(received(&b, &server), [(0, 4), (3, 3), (0, 5), (3, 4), (0, 6), (3, 5)]);
        // Même destination : un seul flux, mélangé.
        c.start_sound(sound.clone(), 0, false);
        (0..3).for_each(|_| tx.feed(&loud));
        assert_eq!(received(&b, &server), [(0, 7), (0, 8), (0, 9)]);
        // Deux chuchotements différents : la voix en direct arrête le son.
        c.start_sound(sound.clone(), 3, false);
        c.set_whisper_slot(2);
        tx.feed(&loud);
        assert_eq!(received(&b, &server), [(2, 6)]);
        assert!(!c.sound_active());
        c.set_whisper_slot(0);
        // Micro parti dans l'autre onglet : ma voix et mes chuchotements ne partent plus d'ici, mais un son lancé se termine.
        c.set_paused(true);
        c.set_whisper_slot(2);
        (0..3).for_each(|_| tx.feed(&loud));
        assert!(received(&b, &server).is_empty() && !c.is_speaking() && c.level() == 0.0 && !c.mic_cut());
        c.start_sound(sound.clone(), 3, false);
        (0..4).for_each(|_| tx.feed(&loud));
        assert_eq!(received(&b, &server).iter().map(|(slot, _)| *slot).collect::<Vec<_>>(), [3, 3, 3]);
        c.set_whisper_slot(0);
        c.set_paused(false);
        tx.feed(&loud);
        assert_eq!(received(&b, &server).len(), 1, "le micro revient aussitôt");
        // Arrêt à la demande, et arrêt quand je me rends muet.
        c.start_sound(sound.clone(), 0, true);
        c.stop_sound();
        assert!(!c.sound_active());
        c.start_sound(sound, 0, true);
        tx.set_mute_flag(Arc::new(AtomicBool::new(true)));
        tx.feed(&loud);
        assert!(!c.sound_active() && received(&b, &server).is_empty());
    }

    #[test]
    fn partial_chunks_accumulate_into_frames() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.0, false).unwrap(); // seuil 0 : toujours émettre
        for _ in 0..4 {
            tx.feed(&vec![0.1; FRAME / 4]);
        }
        assert_eq!(tx.packets_sent, 1);
    }

    #[test]
    fn controls_follow_the_transmitter_and_drive_it() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let controls = TxControls::new(0.5, 32_000);
        tx.set_controls(controls.clone());
        let loud: Vec<f32> = (0..FRAME).map(|i| 0.3 * (i as f32 * 0.1).sin()).collect();
        tx.feed(&loud); // RMS ~0.21 < seuil 0.5 (celui des contrôles remplace celui du constructeur)
        assert_eq!(tx.packets_sent, 0);
        assert!(controls.level() > 0.15);
        controls.set_vad(0.01);
        tx.feed(&loud);
        assert_eq!(tx.packets_sent, 1);
        assert!(controls.is_speaking());
        controls.set_bitrate_bps(64_000);
        tx.feed(&loud);
        assert_eq!(tx.applied_bitrate, 64_000);
        // Micro coupé : plus de niveau ni de « parle ».
        let flag = Arc::new(AtomicBool::new(true));
        tx.set_mute_flag(flag);
        tx.feed(&loud);
        assert!(!controls.is_speaking());
        assert_eq!(controls.level(), 0.0);
    }

    #[test]
    fn the_mic_level_setting_scales_the_signal_before_detection_and_the_meter() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.05, false).unwrap();
        let controls = TxControls::new(0.05, 32_000);
        tx.set_controls(controls.clone());
        // Voix faible (RMS 0,02) : sous le seuil de 0,05 à 100 %.
        let quiet: Vec<f32> = (0..FRAME).map(|i| if i % 2 == 0 { 0.02 } else { -0.02 }).collect();
        tx.feed(&quiet);
        assert_eq!(tx.packets_sent, 0);
        assert!(controls.level() < 0.03, "{}", controls.level());
        // À 250 %, la même voix passe le seuil, et le vumètre montre le niveau réglé.
        controls.set_gain_percent(250);
        tx.feed(&quiet);
        assert_eq!(tx.packets_sent, 1);
        assert!(controls.level() > 0.045, "{}", controls.level());
        // Plafond, et pas de dépassement du maximum numérique.
        controls.set_gain_percent(10_000);
        assert_eq!(controls.gain_percent(), MAX_MIC_GAIN_PERCENT);
        let loud: Vec<f32> = vec![0.9; FRAME];
        tx.feed(&loud);
        assert!(controls.level() <= 1.0 + f32::EPSILON);
    }

    #[test]
    fn a_saturated_microphone_is_noticed_but_not_a_few_loud_peaks() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let controls = TxControls::new(0.01, 32_000);
        tx.set_controls(controls.clone());
        let voice = |amp: f32| -> Vec<f32> { (0..FRAME).map(|i| (amp * (i as f32 * 0.05).sin()).clamp(-1.0, 1.0)).collect() };
        // Voix forte mais saine, avec une trame saturée sur dix (rire, choc sur la table).
        for i in 0..500 {
            tx.feed(&voice(if i % 10 == 0 { 3.0 } else { 0.8 }));
        }
        assert!(!controls.take_clipping());
        for _ in 0..30 {
            tx.feed(&voice(3.0));
        }
        assert!(controls.take_clipping());
        assert!(!controls.take_clipping(), "dit une seule fois");
        // Push-to-talk relâché, ou bruit de la pièce effacé par la réduction de bruit : rien ne part, mais c'est dit aussi.
        controls.set_ptt_mode(true);
        controls.set_noise_suppression(true);
        controls.set_gain_percent(20); // le niveau réglé dans Riftcom n'y change rien
        let mut seed = 7;
        for _ in 0..30 {
            tx.feed(&noise(FRAME, 8.0, &mut seed).iter().map(|x| x.clamp(-1.0, 1.0)).collect::<Vec<_>>());
        }
        assert!(controls.take_clipping() && !controls.is_speaking());
        // Micro coupé, ou qui parle dans un autre onglet : rien à signaler.
        controls.set_paused(true);
        for _ in 0..100 {
            tx.feed(&voice(3.0));
        }
        controls.set_paused(false);
        tx.set_mute_flag(Arc::new(AtomicBool::new(true)));
        for _ in 0..100 {
            tx.feed(&voice(3.0));
        }
        assert!(!controls.take_clipping());
    }

    #[test]
    fn trying_the_microphone_measures_it_and_sends_nothing() {
        let mut tx = Transmitter::without_network(48_000, 0.01).unwrap();
        let controls = TxControls::new(0.01, 32_000);
        tx.set_controls(controls.clone());
        let loud: Vec<f32> = (0..FRAME).map(|i| (3.0 * (i as f32 * 0.05).sin()).clamp(-1.0, 1.0)).collect();
        for _ in 0..30 {
            tx.feed(&loud);
        }
        assert!(controls.level() > 0.5 && controls.take_clipping());
        assert_eq!(tx.packets_sent, 0);
    }

    /// Bruit large bande déterministe (générateur congruentiel), pour ne dépendre d'aucun fichier.
    fn noise(n: usize, amp: f32, seed: &mut u32) -> Vec<f32> {
        (0..n)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * amp
            })
            .collect()
    }

    #[test]
    fn noise_suppression_is_off_by_default_and_attenuates_steady_noise_when_on() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let controls = TxControls::new(0.01, 32_000);
        assert!(!controls.noise_suppression(), "désactivée par défaut");
        tx.set_controls(controls.clone());
        let rms = |f: &[f32]| (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt();
        let mut seed = 7;
        // Sans réduction : un souffle constant (RMS ≈ 0,03) dépasse le seuil de voix et part sur le réseau.
        for _ in 0..10 {
            tx.feed(&noise(FRAME, 0.05, &mut seed));
        }
        assert!(tx.packets_sent > 0, "sans réduction, le souffle déclenche l'émission");
        // La réduction elle-même : après un court temps d'adaptation, le souffle est nettement atténué (> 6 dB).
        let mut last = (0.0, 0.0);
        for _ in 0..200 {
            let f = noise(FRAME, 0.05, &mut seed);
            last = (rms(&f), rms(&tx.denoise(&f)));
        }
        assert!(last.1 < last.0 * 0.5, "souffle {} -> {}", last.0, last.1);
        // Dans la chaîne : plus d'émission pour du simple souffle, puis retour au signal brut une fois coupée.
        controls.set_noise_suppression(true);
        for _ in 0..200 {
            tx.feed(&noise(FRAME, 0.05, &mut seed));
        }
        let sent = tx.packets_sent;
        for _ in 0..30 {
            tx.feed(&noise(FRAME, 0.05, &mut seed));
        }
        assert_eq!(tx.packets_sent, sent, "plus d'émission pour du simple souffle");
        controls.set_noise_suppression(false);
        for _ in 0..30 {
            tx.feed(&noise(FRAME, 0.05, &mut seed));
        }
        assert!(tx.packets_sent > sent, "réduction coupée : le souffle repart");
    }

    /// Toute la chaîne : ce que le lecteur joue revient dans le micro, et ne doit plus ouvrir l'émission.
    #[test]
    fn with_echo_cancelling_what_i_hear_is_not_sent_back() {
        let sent_with = |on: bool| {
            let (a, _b, client, _server) = pair();
            let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
            let speakers = Arc::new(Speakers::default());
            speakers.set_enabled(on);
            let mut playout = Playout::new();
            playout.set_speakers(speakers.clone());
            tx.set_speakers(speakers);
            let far = crate::echo::tests::babble(48_000 * 6, 3);
            playout.play_sound(far.clone());
            let (mut played, mut half, mut before) = (Vec::new(), [0f32; 480], 0);
            for k in 0..300 {
                for _ in 0..2 {
                    playout.mix(&mut half);
                    played.extend_from_slice(&half);
                }
                if k == 150 {
                    before = tx.packets_sent; // l'outil a eu 3 s pour apprendre la pièce
                }
                let mic: Vec<f32> = crate::echo::tests::room(&played)[k * FRAME..].iter().map(|x| x * 2.0).collect();
                tx.feed(&mic);
            }
            tx.packets_sent - before
        };
        assert!(sent_with(false) > 50, "sans anti-écho, le son des haut-parleurs repart");
        assert_eq!(sent_with(true), 0, "avec, rien ne repart");
    }

    #[test]
    fn push_to_talk_ignores_the_voice_threshold_and_has_a_release_tail() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let controls = TxControls::new(0.01, 32_000);
        controls.set_ptt_mode(true);
        tx.set_controls(controls.clone());
        let loud: Vec<f32> = (0..FRAME).map(|i| 0.3 * (i as f32 * 0.1).sin()).collect();
        let quiet = vec![0.0f32; FRAME];

        // Touche relâchée : même une voix forte n'est pas émise.
        tx.feed(&loud);
        assert_eq!(tx.packets_sent, 0);
        assert!(!controls.is_speaking());

        // Touche enfoncée : on émet, même en silence (c'est l'utilisateur qui décide).
        controls.set_ptt_held(true);
        tx.feed(&quiet);
        tx.feed(&quiet);
        assert_eq!(tx.packets_sent, 2);
        assert!(controls.is_speaking());

        // Relâchement : 5 trames de plus (la fin du mot), puis plus rien.
        controls.set_ptt_held(false);
        tx.feed(&vec![0.0; FRAME * 20]);
        assert_eq!(tx.packets_sent, 2 + (PTT_TAIL_FRAMES as u64 - 1));
        assert!(!controls.is_speaking());

        // Retour au mode « détection de voix ».
        controls.set_ptt_mode(false);
        tx.feed(&loud);
        assert_eq!(tx.packets_sent, 2 + (PTT_TAIL_FRAMES as u64 - 1) + 1);
    }

    #[test]
    fn a_held_whisper_key_sends_to_the_profile_not_the_channel_and_releases_cleanly() {
        let (a, b, client, server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let controls = TxControls::new(0.01, 32_000);
        tx.set_controls(controls.clone());
        let loud: Vec<f32> = (0..FRAME).map(|i| 0.3 * (i as f32 * 0.1).sin()).collect();
        let quiet = vec![0.0f32; FRAME];
        let read = |n: usize| -> Vec<Message> {
            let mut buf = [0u8; 2048];
            (0..n)
                .map(|_| {
                    let len = b.recv(&mut buf).unwrap();
                    server.opener.open(&buf[..len]).unwrap()
                })
                .collect()
        };

        // Touche tenue : le micro s'ouvre même en silence, et tout part en chuchotement vers le profil 2.
        controls.set_whisper_slot(2);
        tx.feed(&quiet);
        tx.feed(&loud);
        assert!(read(2).iter().all(|m| matches!(m, Message::WhisperVoice { slot: 2, .. })));
        // Relâchement : la fin du mot (quelques trames) part encore vers le profil, puis plus rien (silence).
        controls.set_whisper_slot(0);
        tx.feed(&vec![0.0; FRAME * 20]);
        let tail = PTT_TAIL_FRAMES as usize; // 120 ms de fin de mot, toujours vers le profil
        let msgs = read(tail);
        assert!(msgs.iter().all(|m| matches!(m, Message::WhisperVoice { slot: 2, .. })), "la fin du mot ne fuit pas dans le salon");
        assert!(!controls.is_speaking());
        // Ensuite la voix normale reprend, avec la détection de voix : en salon.
        tx.feed(&loud);
        assert!(matches!(read(1)[0], Message::Voice { .. }));
    }

    #[test]
    fn push_to_talk_respects_the_mute_button() {
        let (a, _b, client, _server) = pair();
        let mut tx = Transmitter::new(a, Arc::new(client.sealer), 48_000, 0.01, false).unwrap();
        let controls = TxControls::new(0.01, 32_000);
        controls.set_ptt_mode(true);
        controls.set_ptt_held(true);
        tx.set_controls(controls);
        tx.set_mute_flag(Arc::new(AtomicBool::new(true)));
        tx.feed(&vec![0.3; FRAME * 3]);
        assert_eq!(tx.packets_sent, 0);
    }

    #[test]
    fn addresses_are_tried_ipv4_first_without_duplicates() {
        let a = |s: &str| s.parse::<SocketAddr>().unwrap();
        let ordered = order_addrs(vec![a("[::1]:9987"), a("127.0.0.1:9987"), a("[::1]:9987"), a("10.0.0.2:9987")]);
        assert_eq!(ordered, vec![a("127.0.0.1:9987"), a("10.0.0.2:9987"), a("[::1]:9987")]);
        assert!(order_addrs(vec![]).is_empty());
    }

    #[test]
    fn normalize_adds_the_default_port() {
        assert_eq!(normalize("exemple.org"), "exemple.org:9987");
        assert_eq!(normalize("10.0.0.1:1234"), "10.0.0.1:1234");
    }
}
