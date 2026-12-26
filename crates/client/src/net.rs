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
        })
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
    sock: UdpSocket,
    sealer: Arc<Sealer>,
    seq: u32,
    enc: Encoder,
    /// Débruiteur RNNoise, créé à la première utilisation (il garde un peu d'historique entre les trames).
    denoiser: Option<Box<nnnoiseless::DenoiseState<'static>>>,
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
    applied_bitrate: u32,
    /// Profil de chuchotement en cours d'émission, conservé pendant la fin du mot après le relâchement de la touche.
    whisper_latch: u8,
    whisper_tail: u32,
    pub packets_sent: u64,
}

/// En push-to-talk, on prolonge de 120 ms après le relâchement pour ne pas couper la fin du mot.
const PTT_TAIL_FRAMES: u32 = 6;

/// Après la dernière trame « parlée », on continue d'émettre 300 ms pour ne pas couper les fins de mots.
const HANGOVER_FRAMES: u32 = 15;

impl Transmitter {
    pub fn new(sock: UdpSocket, sealer: Arc<Sealer>, device_rate: u32, vad_threshold: f32, verbose: bool) -> Result<Self, String> {
        let resampler = (device_rate != SAMPLE_RATE).then(|| LinearResampler::new(device_rate, SAMPLE_RATE));
        Ok(Self {
            sock,
            sealer,
            seq: 0,
            enc: Encoder::new()?,
            denoiser: None,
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
            applied_bitrate: 0,
            whisper_latch: 0,
            whisper_tail: 0,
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

    /// Fournit du PCM mono ; émet autant de trames de 20 ms que possible.
    pub fn feed(&mut self, mono: &[f32]) {
        if self.muted.as_ref().is_some_and(|m| m.load(Ordering::Relaxed)) {
            self.pending.clear();
            self.hangover = 0;
            if self.speaking {
                self.speaking = false;
                eprintln!("[mic] silence");
            }
            if let Some(c) = &self.controls {
                c.speaking.store(false, Ordering::Relaxed);
                c.level_bits.store(0f32.to_bits(), Ordering::Relaxed);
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
        // Niveau du micro réglé par l'utilisateur : appliqué d'abord, pour que seuil, vumètre et voix envoyée en tiennent compte.
        let gain = self.controls.as_ref().map_or(1.0, |c| c.gain_percent() as f32 / 100.0);
        let amplified: Vec<f32>;
        let frame: &[f32] = if (gain - 1.0).abs() > f32::EPSILON {
            amplified = frame.iter().map(|x| (x * gain).clamp(-1.0, 1.0)).collect();
            &amplified
        } else {
            frame
        };
        let denoised: Vec<f32>;
        let frame: &[f32] = if self.controls.as_ref().is_some_and(|c| c.noise_suppression()) {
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
            c.level_bits.store(rms.max(prev * 0.85).to_bits(), Ordering::Relaxed);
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
        let whisper_open = if slot_now != 0 {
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
        } else if open {
            self.hangover = if ptt { PTT_TAIL_FRAMES } else { HANGOVER_FRAMES };
        }
        let should_send = whisper_open || self.hangover > 0;
        if !whisper_open && should_send {
            self.hangover -= 1;
        }
        if should_send != self.speaking {
            self.speaking = should_send;
            if let Some(c) = &self.controls {
                c.speaking.store(should_send, Ordering::Relaxed);
            }
            eprintln!("[mic] {}", if should_send { "transmission" } else { "silence" });
        }
        if !should_send {
            return;
        }
        let mut buf = [0u8; MAX_ENCODED];
        let Ok(n) = self.enc.encode(frame, &mut buf) else { return };
        // `speaker` est ignoré par le serveur : il met l'identité authentifiée de l'émetteur.
        let pkt = if whisper_open {
            Message::WhisperVoice { slot: self.whisper_latch, seq: self.seq, payload: buf[..n].to_vec() }
        } else {
            Message::Voice { speaker: 0, seq: self.seq, payload: buf[..n].to_vec() }
        };
        self.seq = self.seq.wrapping_add(1);
        if self.sock.send(&self.sealer.seal(&pkt)).is_ok() {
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
