//! Moteur de l'application de téléphone : une connexion, le son en entrée et en sortie, et la reconnexion.
//!
//! Le micro et le haut-parleur appartiennent à Android : l'application donne ce qu'elle capte (`mic`) et demande
//! ce qu'il faut jouer (`fill`). Tout le reste (chiffrement, codec, salons) est le même code que sur ordinateur.

mod jni_api;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use riftcom_client::net::{self, ConnectError, Transmitter};
use riftcom_client::session::Session;
use riftcom_client::state::Event;
use riftcom_client::trust::{KnownServers, Trust};
use riftcom_client::identity_store;
use riftcom_protocol::{fingerprint, DenyReason, Identity};
use serde_json::{json, Value};

/// Fréquence demandée à Android pour le micro et la lecture (celle du codec : aucune conversion).
pub const RATE: u32 = 48_000;
const VAD: f32 = 0.01;
/// Attente avant chaque nouvel essai de connexion ; la dernière valeur se répète.
const RETRY_SECS: [u64; 5] = [0, 1, 2, 5, 10];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// Serveur jamais vu : son empreinte est à comparer, puis à redonner dans `accepted`.
    Unknown(String),
    /// L'empreinte n'est plus celle qui est mémorisée : jamais accepté ici.
    Changed { expected: String, got: String },
    Other(String),
}

#[derive(Clone)]
struct Target {
    server: String,
    nick: String,
    password: String,
}

/// Ce que l'utilisateur a choisi : réappliqué après chaque reconnexion.
struct Wish {
    channel: u32,
    channel_password: String,
    muted: bool,
    deafened: bool,
    ptt: bool,
    noise: bool,
}

struct Live {
    session: Arc<Session>,
    tx: Transmitter,
}

struct Status {
    state: &'static str,
    detail: String,
}

struct Shared {
    dir: PathBuf,
    target: Target,
    live: Mutex<Option<Live>>,
    wish: Mutex<Wish>,
    status: Mutex<Status>,
    reconnections: Mutex<u32>,
    /// (arrêt demandé, le réseau vient de changer)
    signal: Mutex<(bool, bool)>,
    wake: Condvar,
}

pub struct Phone {
    shared: Arc<Shared>,
    supervisor: Option<JoinHandle<()>>,
}

fn message(e: &ConnectError) -> String {
    match e {
        ConnectError::Denied(DenyReason::BadPassword) => "Mot de passe refusé.".into(),
        e => e.to_string(),
    }
}

/// Réessayer ne servirait à rien : le serveur a dit non, ou ce n'est plus le même serveur.
fn is_final(e: &ConnectError) -> bool {
    match e {
        ConnectError::Denied(r) => !matches!(r, DenyReason::ServerFull),
        ConnectError::Untrusted | ConnectError::VersionMismatch { .. } => true,
        _ => false,
    }
}

impl Shared {
    fn set_status(&self, state: &'static str, detail: impl Into<String>) {
        *lock(&self.status) = Status { state, detail: detail.into() };
    }

    fn identity(&self) -> Result<Identity, String> {
        identity_store::load_or_create(&self.dir.join("identity.key")).map_err(|e| format!("identité illisible : {e}"))
    }

    fn open(&self, accepted: &str) -> Result<Live, (Failure, bool)> {
        let other = |m: String| (Failure::Other(m), true);
        let identity = self.identity().map_err(other)?;
        let known = KnownServers::at(self.dir.join("known_servers.txt"));
        let mut refused = None;
        let mut trust = |host: &str, key: &[u8; 32]| {
            let fp = fingerprint(key);
            match known.check(host, &fp) {
                Trust::Known => true,
                Trust::Unknown if !accepted.is_empty() && fp.eq_ignore_ascii_case(accepted) => {
                    let _ = known.remember(host, &fp);
                    true
                }
                Trust::Unknown => {
                    refused = Some(Failure::Unknown(fp));
                    false
                }
                Trust::Mismatch { expected } => {
                    refused = Some(Failure::Changed { expected, got: fp });
                    false
                }
            }
        };
        let t = &self.target;
        let channel = lock(&self.wish).channel;
        let conn = net::connect(&t.server, &t.nick, channel, &t.password, &identity, "", &mut trust);
        let conn = conn.map_err(|e| match refused.take() {
            Some(f) => (f, true),
            None => (Failure::Other(message(&e)), is_final(&e)),
        })?;
        let session = Arc::new(Session::start(conn, false).map_err(|e| (Failure::Other(e.to_string()), false))?);
        if !session.wait_synced(Duration::from_secs(5)) {
            return Err((Failure::Other("le serveur n'a pas envoyé la liste des salons".into()), false));
        }
        let tx = session.transmitter(RATE, VAD, false).map_err(other)?;
        let w = lock(&self.wish);
        if w.channel != 0 && session.snapshot().current_channel() != Some(w.channel) {
            session.join_channel_with_password(w.channel, &w.channel_password);
        }
        apply(&session, &w);
        drop(w);
        Ok(Live { session, tx })
    }

    /// Surveille la liaison : la rétablit quand elle tombe ou quand le téléphone change de réseau.
    fn supervise(&self) {
        let mut attempt = 0;
        let mut next_try = Instant::now();
        loop {
            let (stop, moved) = {
                let g = lock(&self.signal);
                let (mut g, _) = self
                    .wake
                    .wait_timeout_while(g, Duration::from_millis(250), |s| !s.0 && !s.1)
                    .unwrap_or_else(|e| e.into_inner());
                (g.0, std::mem::take(&mut g.1))
            };
            if stop {
                return;
            }
            let current = lock(&self.live).as_ref().map(|l| l.session.clone());
            if let Some(s) = current {
                while let Some(ev) = s.next_event(Duration::ZERO) {
                    if let Event::Kicked { reason, banned } = ev {
                        lock(&self.live).take();
                        let what = if banned { "Tu as été banni du serveur." } else { "Tu as été exclu du serveur." };
                        return self.set_status("ended", format!("{what} {reason}").trim_end());
                    }
                }
                s.apply_channel_bitrate();
                if !moved && !s.is_lost() {
                    continue;
                }
                self.set_status("reconnecting", if moved { "Le réseau a changé" } else { "Le serveur ne répond plus" });
                // On ne garde pas le verrou pendant la fermeture : le son continue de tourner à vide.
                let old = lock(&self.live).take();
                drop(old);
                attempt = 0;
                next_try = Instant::now();
            } else if moved {
                attempt = 0;
                next_try = Instant::now();
            }
            if Instant::now() < next_try {
                continue;
            }
            match self.open("") {
                Ok(live) => {
                    if lock(&self.signal).0 {
                        return; // l'utilisateur a quitté pendant l'essai
                    }
                    let session = live.session.clone();
                    *lock(&self.live) = Some(live);
                    // Un bouton touché pendant la reconnexion doit compter (surtout « micro coupé »).
                    apply(&session, &lock(&self.wish));
                    *lock(&self.reconnections) += 1;
                    self.set_status("online", "");
                }
                Err((f, last)) => {
                    let text = match f {
                        Failure::Other(m) => m,
                        _ => "l'identité du serveur a changé".into(),
                    };
                    if last {
                        return self.set_status("ended", text);
                    }
                    attempt = (attempt + 1).min(RETRY_SECS.len() - 1);
                    next_try = Instant::now() + Duration::from_secs(RETRY_SECS[attempt]);
                    self.set_status("reconnecting", text);
                }
            }
        }
    }
}

fn apply(s: &Session, w: &Wish) {
    let c = s.tx_controls();
    c.set_ptt_mode(w.ptt);
    c.set_ptt_held(false); // jamais d'émission rouverte toute seule après une coupure
    c.set_noise_suppression(w.noise);
    s.set_deafened(w.deafened);
    s.set_muted(w.muted || w.deafened);
    s.apply_channel_bitrate();
}

impl Phone {
    /// Se connecte (appel bloquant). `dir` : dossier privé de l'application ; `accepted` : empreinte que l'utilisateur vient d'approuver.
    pub fn connect(dir: PathBuf, server: &str, nick: &str, password: &str, accepted: &str) -> Result<Phone, Failure> {
        let shared = Arc::new(Shared {
            dir,
            target: Target { server: server.trim().into(), nick: nick.trim().into(), password: password.into() },
            live: Mutex::new(None),
            wish: Mutex::new(Wish { channel: 0, channel_password: String::new(), muted: false, deafened: false, ptt: false, noise: true }),
            status: Mutex::new(Status { state: "online", detail: String::new() }),
            reconnections: Mutex::new(0),
            signal: Mutex::new((false, false)),
            wake: Condvar::new(),
        });
        let live = shared.open(accepted).map_err(|(f, _)| f)?;
        lock(&shared.wish).channel = live.session.snapshot().current_channel().unwrap_or(0);
        *lock(&shared.live) = Some(live);
        let s = shared.clone();
        let supervisor = Some(thread::spawn(move || s.supervise()));
        Ok(Phone { shared, supervisor })
    }

    fn with(&self, f: impl FnOnce(&Session, &mut Wish)) {
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        let mut w = lock(&self.shared.wish);
        if let Some(s) = session {
            f(&s, &mut w);
        }
    }

    /// Son capté par le micro : PCM 16 bits mono à `RATE`.
    pub fn mic(&self, pcm: &[i16]) {
        if let Some(l) = lock(&self.shared.live).as_mut() {
            let f: Vec<f32> = pcm.iter().map(|&x| x as f32 / 32768.0).collect();
            l.tx.feed(&f);
        }
    }

    /// Son à jouer : PCM 16 bits mono à `RATE` ; du silence pendant une coupure.
    pub fn fill(&self, out: &mut [i16]) {
        let playout = lock(&self.shared.live).as_ref().map(|l| l.session.playout());
        let Some(p) = playout else { return out.fill(0) };
        let mut f = vec![0.0f32; out.len()];
        lock(&p).mix(&mut f);
        for (o, x) in out.iter_mut().zip(f) {
            *o = (x.clamp(-1.0, 1.0) * 32767.0) as i16;
        }
    }

    pub fn join(&self, channel: u32, password: &str) {
        self.with(|s, w| {
            s.join_channel_with_password(channel, password);
            w.channel_password = password.into();
        });
    }

    pub fn set_muted(&self, on: bool) {
        lock(&self.shared.wish).muted = on;
        self.with(|s, w| s.set_muted(w.muted || w.deafened));
    }

    pub fn set_deafened(&self, on: bool) {
        lock(&self.shared.wish).deafened = on;
        self.with(|s, w| {
            s.set_deafened(w.deafened);
            s.set_muted(w.muted || w.deafened);
        });
    }

    /// « Maintenir pour parler » : rien ne part tant que `hold(true)` n'est pas appelé.
    pub fn set_ptt(&self, on: bool) {
        lock(&self.shared.wish).ptt = on;
        self.with(|s, w| {
            s.tx_controls().set_ptt_held(false);
            s.tx_controls().set_ptt_mode(w.ptt);
        });
    }

    pub fn hold(&self, on: bool) {
        self.with(|s, _| s.tx_controls().set_ptt_held(on));
    }

    pub fn set_noise(&self, on: bool) {
        lock(&self.shared.wish).noise = on;
        self.with(|s, w| s.tx_controls().set_noise_suppression(w.noise));
    }

    /// Android signale un passage du Wi‑Fi au réseau mobile (ou l'inverse) : on se reconnecte sans attendre.
    pub fn network_changed(&self) {
        lock(&self.shared.signal).1 = true;
        self.shared.wake.notify_all();
    }

    /// Tout ce que l'écran affiche.
    pub fn state(&self) -> Value {
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        let mut w = lock(&self.shared.wish);
        let mut channels = Vec::new();
        let (mut rtt, mut level, mut talking, mut loss, mut me, mut held) = (0, 0.0, false, 0.0, 0, false);
        if let Some(s) = &session {
            let st = s.snapshot();
            // Le salon réel fait foi (un administrateur a pu nous déplacer) : c'est lui qu'on retrouvera après une coupure.
            w.channel = st.current_channel().unwrap_or(w.channel);
            let speaking = s.speaking();
            fn walk(st: &riftcom_client::state::ServerState, parent: Option<u32>, depth: u32, f: &mut dyn FnMut(u32, u32)) {
                for c in st.children(parent) {
                    f(c.id, depth);
                    if depth < 8 {
                        walk(st, Some(c.id), depth + 1, f);
                    }
                }
            }
            walk(&st, None, 0, &mut |id, depth| {
                let users: Vec<Value> =
                    st.users_in(id).iter().map(|u| json!({"id": u.session, "nick": u.nick, "speaking": speaking.contains(&u.session)})).collect();
                channels.push(json!({"id": id, "name": st.channel_name(id), "depth": depth, "users": users}));
            });
            let c = s.tx_controls();
            (rtt, level, talking, me, held) = (s.rtt_ms(), c.level(), c.is_speaking(), st.me, c.ptt_held());
            loss = lock(&s.playout()).average_loss_percent();
        }
        let status = lock(&self.shared.status);
        json!({
            "status": status.state, "detail": status.detail, "server": self.shared.target.server, "me": me,
            "channel": w.channel, "channels": channels, "muted": w.muted, "deafened": w.deafened, "ptt": w.ptt, "noise": w.noise,
            "talking": talking, "held": held, "level": level, "rtt": rtt, "loss": loss, "reconnections": *lock(&self.shared.reconnections),
        })
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        lock(&self.shared.signal).0 = true;
        self.shared.wake.notify_all();
        if let Some(h) = self.supervisor.take() {
            let _ = h.join();
        }
        let old = lock(&self.shared.live).take();
        drop(old);
    }
}
