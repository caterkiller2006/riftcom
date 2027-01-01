//! Moteur de l'application de téléphone : une connexion, le son en entrée et en sortie, et la reconnexion.
//!
//! Le micro et le haut-parleur appartiennent à Android : l'application donne ce qu'elle capte (`mic`) et demande
//! ce qu'il faut jouer (`fill`). Tout le reste (chiffrement, codec, salons) est le même code que sur ordinateur.

mod jni_api;
pub mod images;
pub mod pads;
mod talks;
mod volumes;
mod whispers;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use riftcom_client::net::{self, ConnectError, Transmitter};
use riftcom_client::session::Session;
use riftcom_client::state::Event;
use riftcom_client::trust::{KnownServers, Trust};
use riftcom_client::{avatars, identity_store};
use riftcom_protocol::{fingerprint, AvatarHash, DenyReason, Identity};
use serde_json::{json, Value};

use crate::pads::Board;
use crate::talks::Talks;
use crate::volumes::Volumes;
use crate::whispers::Whispers;

pub use crate::talks::ROOM;

/// Fréquence demandée à Android pour le micro et la lecture (celle du codec : aucune conversion).
pub const RATE: u32 = 48_000;
const VAD: f32 = 0.01;
/// Le serveur refuse deux avatars en moins de 5 s : on attend le bon moment au lieu de perdre le changement.
const AVATAR_DELAY: Duration = Duration::from_millis(5300);
/// À taper pour remplacer une empreinte mémorisée (même mot que le client console).
pub const REPLACE_WORD: &str = "REMPLACER";
/// Attente avant chaque nouvel essai de connexion ; la dernière valeur se répète.
const RETRY_SECS: [u64; 5] = [0, 1, 2, 5, 10];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// Serveur jamais vu : son empreinte est à comparer, puis à redonner dans `accepted`.
    Unknown(String),
    /// Mot de passe du serveur absent ou refusé.
    Password,
    /// L'empreinte n'est plus celle qui est mémorisée : remplacée seulement si l'utilisateur tape `REPLACE_WORD`.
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

/// Réglages par personne, retrouvés par identifiant stable (le numéro de session change à chaque connexion).
struct People {
    volumes: Volumes,
    muted: HashSet<u64>,
    /// Ce qui est déjà appliqué à la session en cours : session -> (volume, coupé).
    applied: HashMap<u32, (u32, bool)>,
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
    people: Mutex<People>,
    talks: Mutex<Talks>,
    whispers: Mutex<Whispers>,
    board: Mutex<Board>,
    /// (dernier envoi de mon avatar, un changement attend d'être annoncé)
    avatar: Mutex<(Option<Instant>, bool)>,
    /// Dernier avertissement du serveur, numéroté pour que l'écran ne le montre qu'une fois.
    notice: Mutex<(u32, String)>,
    reconnections: Mutex<u32>,
    /// (arrêt demandé, le réseau vient de changer)
    signal: Mutex<(bool, bool)>,
    wake: Condvar,
}

pub struct Phone {
    shared: Arc<Shared>,
    supervisor: Option<JoinHandle<()>>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn message(e: &ConnectError) -> String {
    match e {
        ConnectError::Denied(DenyReason::BadPassword) => "Mot de passe refusé.".into(),
        ConnectError::Denied(DenyReason::Banned) => "Tu es banni de ce serveur.".into(),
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

    /// Applique volume et sourdine de chacun, y compris à ceux qui viennent d'arriver.
    fn apply_people(&self, s: &Session) {
        let users: Vec<(u32, u64)> = s.snapshot().users.values().map(|u| (u.session, u.uid)).collect();
        let mut p = lock(&self.people);
        p.applied.retain(|id, _| users.iter().any(|u| u.0 == *id));
        for (id, uid) in users {
            if id == s.id() {
                continue;
            }
            let want = (p.volumes.get(s.server_fingerprint(), uid), p.muted.contains(&uid));
            let had = p.applied.get(&id).copied().unwrap_or((100, false));
            if want.0 != had.0 {
                s.set_user_volume(id, want.0);
            }
            if want.1 != had.1 {
                s.set_user_muted_locally(id, want.1);
            }
            p.applied.insert(id, want);
        }
    }

    fn open(&self, accepted: &str, typed: &str) -> Result<Live, (Failure, bool)> {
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
                // L'empreinte approuvée doit être exactement celle qui a été affichée, en plus du mot tapé.
                Trust::Mismatch { .. } if typed.trim().eq_ignore_ascii_case(REPLACE_WORD) && fp.eq_ignore_ascii_case(accepted) => {
                    known.replace(host, &fp).is_ok()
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
            None if matches!(e, ConnectError::Denied(DenyReason::BadPassword)) => (Failure::Password, true),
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
        lock(&self.whispers).connected(&session);
        lock(&self.people).applied.clear();
        self.apply_people(&session);
        // Le serveur ne garde pas les avatars : le mien est renvoyé à chaque connexion.
        *lock(&self.avatar) = (None, false);
        if avatars::load_own(&self.dir).is_some() {
            self.send_avatar(&session);
        }
        Ok(Live { session, tx })
    }

    fn update_whispers(&self, s: &Session) {
        lock(&self.whispers).update(s, |uid| lock(&self.people).muted.contains(&uid));
    }

    fn send_avatar(&self, s: &Session) {
        s.set_avatar(&avatars::load_own(&self.dir).unwrap_or_default());
        *lock(&self.avatar) = (Some(Instant::now()), false);
    }

    /// Surveille la liaison : la rétablit quand elle tombe ou quand le téléphone change de réseau.
    fn supervise(&self) {
        let mut asked: HashSet<AvatarHash> = HashSet::new();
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
                    if let Event::Notice(text) = &ev {
                        let mut n = lock(&self.notice);
                        *n = (n.0 + 1, text.clone());
                    }
                    match &ev {
                        Event::Chat(m) => lock(&self.talks).chat(&s.snapshot(), m),
                        Event::AvatarReceived { hash, data } => avatars::store_cached(&self.dir, hash, data),
                        Event::Private(m) => lock(&self.talks).private(&s.snapshot(), m),
                        _ => {}
                    }
                    if let Event::Kicked { reason, banned } = ev {
                        lock(&self.live).take();
                        let what = if banned { "Tu as été banni du serveur." } else { "Tu as été exclu du serveur." };
                        let why = if reason.is_empty() { String::new() } else { format!(" Motif : {reason}") };
                        return self.set_status("ended", format!("{what}{why}"));
                    }
                }
                s.apply_channel_bitrate();
                self.apply_people(&s);
                self.update_whispers(&s);
                lock(&self.board).watch(&s);
                let (sent, waiting) = *lock(&self.avatar);
                if waiting && sent.is_none_or(|t| t.elapsed() > AVATAR_DELAY) {
                    self.send_avatar(&s);
                }
                images::request_missing(&self.dir, &s, &mut asked);
                if !moved && !s.is_lost() {
                    continue;
                }
                self.set_status("reconnecting", if moved { "Le réseau a changé" } else { "Le serveur ne répond plus" });
                // On ne garde pas le verrou pendant la fermeture : le son continue de tourner à vide.
                let old = lock(&self.live).take();
                drop(old);
                lock(&self.board).stop(None);
                attempt = 0;
                next_try = Instant::now();
            } else if moved {
                attempt = 0;
                next_try = Instant::now();
            }
            if Instant::now() < next_try {
                continue;
            }
            match self.open("", "") {
                Ok(live) => {
                    if lock(&self.signal).0 {
                        return; // l'utilisateur a quitté pendant l'essai
                    }
                    let session = live.session.clone();
                    *lock(&self.live) = Some(live);
                    // Un bouton touché pendant la reconnexion doit compter (surtout « micro coupé »).
                    apply(&session, &lock(&self.wish));
                    lock(&self.whispers).connected(&session);
                    asked.clear();
                    *lock(&self.reconnections) += 1;
                    self.set_status("online", "");
                }
                Err((f, last)) => {
                    let text = match f {
                        Failure::Other(m) => m,
                        Failure::Password => "Le mot de passe du serveur a changé.".into(),
                        _ => "L'identité du serveur a changé.".into(),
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

/// Change mon avatar (image déjà réduite, 48 Ko au plus ; vide : le retire), connecté ou non.
pub fn set_own_avatar(dir: &Path, data: &[u8], phone: Option<&Phone>) -> Result<(), String> {
    if data.is_empty() {
        avatars::remove_own(dir);
    } else {
        avatars::validate(data)?;
        avatars::save_own(dir, data)?;
    }
    if let Some(p) = phone {
        lock(&p.shared.avatar).1 = true; // annoncé aux autres par la surveillance de la liaison
    }
    Ok(())
}

impl Phone {
    /// Se connecte (appel bloquant). `dir` : dossier privé de l'application ; `accepted` : empreinte que l'utilisateur vient
    /// d'approuver ; `typed` : le mot qu'il a tapé pour remplacer une empreinte qui a changé.
    pub fn connect(dir: PathBuf, server: &str, nick: &str, password: &str, accepted: &str, typed: &str) -> Result<Phone, Failure> {
        let shared = Arc::new(Shared {
            people: Mutex::new(People { volumes: Volumes::load(dir.join("volumes.json")), muted: HashSet::new(), applied: HashMap::new() }),
            notice: Mutex::new((0, String::new())),
            talks: Mutex::new(Talks::default()),
            whispers: Mutex::new(Whispers::default()),
            board: Mutex::new(Board::default()),
            avatar: Mutex::new((None, false)),
            dir,
            target: Target { server: server.trim().into(), nick: nick.trim().into(), password: password.into() },
            live: Mutex::new(None),
            wish: Mutex::new(Wish { channel: 0, channel_password: String::new(), muted: false, deafened: false, ptt: false, noise: true }),
            status: Mutex::new(Status { state: "online", detail: String::new() }),
            reconnections: Mutex::new(0),
            signal: Mutex::new((false, false)),
            wake: Condvar::new(),
        });
        let live = shared.open(accepted, typed).map_err(|(f, _)| f)?;
        let st = live.session.snapshot();
        lock(&shared.wish).channel = st.current_channel().unwrap_or(0);
        lock(&shared.talks).welcome(&st, now());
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

    /// Volume d'une personne pour moi seul (0 à 200 %), retenu d'une fois sur l'autre.
    pub fn set_volume(&self, session: u32, percent: u32) {
        self.person(session, |p, server, uid| p.volumes.set(server, uid, percent));
    }

    /// Coupe une personne pour moi seul, jusqu'à la déconnexion.
    pub fn mute_user(&self, session: u32, on: bool) {
        self.person(session, |p, _, uid| {
            if on { p.muted.insert(uid) } else { p.muted.remove(&uid) };
        });
    }

    fn person(&self, session: u32, f: impl FnOnce(&mut People, &str, u64)) {
        let Some(s) = lock(&self.shared.live).as_ref().map(|l| l.session.clone()) else { return };
        let uid = s.snapshot().uid_of(session);
        if uid != 0 {
            f(&mut lock(&self.shared.people), s.server_fingerprint(), uid);
            self.shared.apply_people(&s);
        }
    }

    // --- Conversations. `place` : `ROOM` ou l'identifiant d'une personne. ---

    /// Envoie un message ; en cas de refus, la raison à afficher (le texte reste alors dans le champ).
    pub fn write(&self, place: &str, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Message vide.".into());
        }
        if text.len() > talks::MAX_BYTES {
            return Err("Message trop long : coupe-le en deux.".into());
        }
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        let Some(s) = session else { return Err("Reconnexion en cours : message non envoyé.".into()) };
        if place == ROOM {
            s.say(text); // le serveur nous le renvoie : il s'affiche à ce moment-là
            return Ok(());
        }
        let st = s.snapshot();
        let target = talks::uid_of(place).and_then(|uid| Some((uid, st.session_of_uid(uid)?)));
        let Some((uid, to)) = target else { return Err("Cette personne n'est plus connectée : message non envoyé.".into()) };
        s.send_private(to, text);
        lock(&self.shared.talks).sent(&st, uid, text, now());
        Ok(())
    }

    pub fn lines(&self, place: &str) -> Value {
        let channel = lock(&self.shared.wish).channel;
        lock(&self.shared.talks).lines(place, channel)
    }

    /// La conversation à l'écran (vide : aucune, par exemple écran éteint) : ses messages comptent comme lus.
    pub fn look(&self, place: &str) {
        let channel = lock(&self.shared.wish).channel;
        lock(&self.shared.talks).look(place, channel);
    }

    pub fn forget(&self, place: &str) {
        lock(&self.shared.talks).forget(place);
    }

    pub fn popup_seen(&self) {
        lock(&self.shared.talks).popup.clear();
    }

    /// « Maintenir pour parler » : rien ne part tant que `hold(true)` n'est pas appelé.
    pub fn set_ptt(&self, on: bool) {
        lock(&self.shared.wish).ptt = on;
        self.with(|s, w| {
            s.tx_controls().set_ptt_held(false);
            s.tx_controls().set_ptt_mode(w.ptt);
        });
    }

    /// Relâcher referme tout, chuchotement compris : c'est aussi ce qu'appelle Android quand l'écran est quitté.
    pub fn hold(&self, on: bool) {
        self.with(|s, _| s.tx_controls().set_ptt_held(on));
        if !on {
            self.whisper(0);
        }
    }

    /// Chuchote tant que `slot` (celui de `state`) n'est pas remis à 0, même en détection de voix.
    pub fn whisper(&self, slot: u8) {
        let mut w = lock(&self.shared.whispers);
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        w.hold(slot, session.as_deref());
    }

    /// Destinataires des prochains chuchotements (`p:` personne, `c:` salon, `r:` rôle).
    pub fn whisper_to(&self, keys: &[String]) {
        lock(&self.shared.whispers).choose(keys);
        self.refresh_whispers();
    }

    pub fn whisper_close(&self) {
        lock(&self.shared.whispers).close();
        self.refresh_whispers();
    }

    /// Joue un son de la liste, pour les autres ou (`solo`) pour moi seul ; en cas de refus, la raison à afficher.
    pub fn play_pad(&self, id: u64, solo: bool) -> Result<(), String> {
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        let Some(s) = session else { return Err("Reconnexion en cours : son non envoyé.".into()) };
        lock(&self.shared.board).play(&self.shared.dir, &s, id, solo)
    }

    pub fn stop_pad(&self) {
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        lock(&self.shared.board).stop(session.as_deref());
    }

    fn refresh_whispers(&self) {
        let session = lock(&self.shared.live).as_ref().map(|l| l.session.clone());
        if let Some(s) = session {
            self.shared.update_whispers(&s);
        }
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
        let (mut name, mut slots, mut count) = (String::new(), 0, 0);
        let (mut icon, mut banner, mut link) = (String::new(), String::new(), String::new());
        if let Some(s) = &session {
            let st = s.snapshot();
            if let Some(p) = &st.server_profile {
                (name, slots) = (p.name.clone(), p.slots);
                (icon, banner, link) = (images::name(Some(&p.icon)), images::name(Some(&p.banner)), p.link.clone());
            }
            count = st.users.len();
            let people = lock(&self.shared.people);
            // Le salon réel fait foi (un administrateur a pu nous déplacer) : c'est lui qu'on retrouvera après une coupure.
            w.channel = st.current_channel().unwrap_or(w.channel);
            let speaking = s.speaking();
            let whisperers = s.whisperers();
            fn walk(st: &riftcom_client::state::ServerState, parent: Option<u32>, depth: u32, f: &mut dyn FnMut(u32, u32)) {
                for c in st.children(parent) {
                    f(c.id, depth);
                    if depth < 8 {
                        walk(st, Some(c.id), depth + 1, f);
                    }
                }
            }
            walk(&st, None, 0, &mut |id, depth| {
                let users: Vec<Value> = st
                    .users_in(id)
                    .iter()
                    .map(|u| {
                        let role = u.groups.iter().filter_map(|g| st.groups.get(g)).min_by_key(|g| std::cmp::Reverse(g.priority)); // à égalité, le premier : le serveur les a rangés
                        json!({
                            "id": u.session, "key": talks::key_of(u.uid), "avatar": images::name(st.avatars.get(&u.session)), "nick": u.nick, "speaking": speaking.contains(&u.session),
                            "whisper": whisperers.iter().find(|w| w.0 == u.session).map_or("", |w| if w.1 { "annonce" } else { "oui" }),
                            "muted": u.muted, "deafened": u.deafened, "silenced": st.silenced.contains(&u.session),
                            "role": role.map_or("", |g| if g.display.is_empty() { &g.name } else { &g.display }),
                            "color": role.map_or("", |g| &g.color),
                            "volume": people.volumes.get(s.server_fingerprint(), u.uid), "cut": people.muted.contains(&u.uid),
                        })
                    })
                    .collect();
                let c = &st.channels[&id];
                channels.push(json!({
                    "id": id, "name": c.name, "depth": depth, "users": users,
                    "max": c.max_users, "password": c.has_password, "restricted": c.restricted,
                }));
            });
            let c = s.tx_controls();
            (rtt, level, talking, me, held) = (s.rtt_ms(), c.level(), c.is_speaking() && c.sending_slot() == 0, st.me, c.ptt_held());
            loss = lock(&s.playout()).average_loss_percent();
        }
        let snapshot = session.as_ref().map(|s| s.snapshot());
        let whisper = snapshot.as_ref().map(|st| lock(&self.shared.whispers).state(st));
        let board = session.as_ref().map(|s| lock(&self.shared.board).state(s));
        let mut talks = lock(&self.shared.talks);
        let (room_unread, privates) = (talks.room_unread(w.channel), talks.list(snapshot.as_ref()));
        let status = lock(&self.shared.status);
        let notice = lock(&self.shared.notice);
        json!({
            "status": status.state, "detail": status.detail, "server": self.shared.target.server, "name": name, "slots": slots, "count": count,
            "icon": icon, "banner": banner, "link": link,
            "me": me, "talks": talks.version, "room_unread": room_unread, "privates": privates, "popup": talks.popup,
            "whisper": whisper, "board": board, "notice": notice.0, "notice_text": notice.1,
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
