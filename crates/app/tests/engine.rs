//! Tests du moteur avec un vrai serveur et de vrais chiffrements, sans périphériques audio.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use riftcom_app::{ConnectRequest, Engine, EngineConfig, Settings, StateDto, UiEvent, WhisperProfileCfg};
use riftcom_app::{LegacyTarget, TargetKind};
use riftcom_client::net;
use riftcom_client::session::Session;
use riftcom_protocol::{fingerprint, Secret, ServerIdentity};
use riftcom_server::channels::{default_channels, ChannelSpec};
use riftcom_server::store::TokenStore;
use riftcom_server::{Config, Server};

const PASSWORD: &str = "secret-de-test";
const GENERAL: u32 = 2;
const JEUX: u32 = 3;
const STAFF: u32 = 8;

struct Srv {
    /// Dossier du registre (identités, clés de privilège) de ce serveur.
    dir: PathBuf,
    addr: String,
    public: [u8; 32],
    secret: [u8; 32],
    password: String,
    rt: Option<tokio::runtime::Runtime>,
}

impl Srv {
    /// Arrête le serveur (ferme sa socket) : simule un redémarrage ou une panne.
    fn stop(&mut self) {
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }
}

fn start_server() -> Srv {
    start_server_with(None, "127.0.0.1:0", PASSWORD)
}

/// `secret` : réutilise une identité existante (redémarrage du « même » serveur) ; `bind` : adresse à reprendre.
fn start_server_with(secret: Option<[u8; 32]>, bind: &str, password: &str) -> Srv {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("riftcom-app-srv-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    start_server_in(secret, bind, password, &dir)
}

/// Comme `start_server_with`, mais le registre vit dans `dir` : un « redémarrage » dans le même dossier retrouve rôles et bans.
fn start_server_in(secret: Option<[u8; 32]>, bind: &str, password: &str, dir: &std::path::Path) -> Srv {
    std::fs::create_dir_all(dir).unwrap();
    let mut chans = default_channels();
    chans.push(ChannelSpec { id: STAFF, parent: None, max_users: 0, bitrate_kbps: 96, name: "Staff".into(), password: Some(Secret("sesame".into())), allowed_groups: vec![] });
    let rt = tokio::runtime::Runtime::new().unwrap();
    let id = secret.map(ServerIdentity::from_bytes).unwrap_or_else(ServerIdentity::generate);
    let (public, secret) = (id.public(), id.secret_bytes());
    let cfg = Config {
        password: Some(password.into()),
        channels: chans,
        identities_path: Some(dir.join("identities.json")),
        tokens_path: Some(dir.join("tokens.json")),
        welcome_path: Some(dir.join("welcome.json")),
        profile_path: Some(dir.join("profile.json")),
        ..Config::default()
    };
    // Le port peut mettre un instant à se libérer après l'arrêt du serveur précédent.
    let mut server = None;
    for _ in 0..40 {
        match rt.block_on(Server::bind(bind, ServerIdentity::from_bytes(id.secret_bytes()), cfg.clone())) {
            Ok(s) => {
                server = Some(s);
                break;
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
    let server = server.expect("port disponible");
    let addr = server.local_addr().unwrap().to_string();
    rt.spawn(server.run());
    Srv { dir: dir.to_path_buf(), addr, public, secret, password: password.into(), rt: Some(rt) }
}

struct Harness {
    engine: Engine,
    rx: Receiver<UiEvent>,
    /// Événements du deuxième onglet.
    rx1: Receiver<UiEvent>,
    dir: PathBuf,
}

fn harness(name: &str) -> Harness {
    let dir = std::env::temp_dir().join(format!("riftcom-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    harness_in(dir)
}

fn harness_in(dir: PathBuf) -> Harness {
    let (tx, rx) = mpsc::channel();
    let (tx1, rx1) = mpsc::channel();
    let tx = Mutex::new([tx, tx1]);
    let engine = Engine::start(EngineConfig { config_dir: dir.clone(), audio: false }, move |tab, e| {
        if let Some(tx) = tx.lock().unwrap().get(tab) {
            let _ = tx.send(e);
        }
    });
    Harness { engine, rx, rx1, dir }
}

impl Harness {
    fn wait(&self, timeout: Duration, mut pred: impl FnMut(&UiEvent) -> bool) -> Option<UiEvent> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Ok(e) = self.rx.recv_timeout(Duration::from_millis(50)) {
                if pred(&e) {
                    return Some(e);
                }
            }
        }
        None
    }

    fn wait_state(&self, pred: impl Fn(&StateDto) -> bool) -> Option<StateDto> {
        match self.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::State(s) if pred(s))) {
            Some(UiEvent::State(s)) => Some(s),
            _ => None,
        }
    }

    fn wait_status(&self, phase: &str) -> Option<String> {
        match self.wait(Duration::from_secs(6), |e| matches!(e, UiEvent::Status(s) if s.phase == phase)) {
            Some(UiEvent::Status(s)) => Some(s.message),
            _ => None,
        }
    }

    /// Se connecte en acceptant l'empreinte si on la demande ; renvoie quand l'état initial est reçu.
    fn connect_trusting(&self, srv: &Srv, nick: &str) -> StateDto {
        self.connect_trusting_with(srv, nick, "")
    }

    /// Comme `connect_trusting`, avec une clé de privilège.
    fn connect_trusting_with(&self, srv: &Srv, nick: &str, token: &str) -> StateDto {
        self.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: nick.into(), password: srv.password.clone(), token: token.into() });
        loop {
            match self.rx.recv_timeout(Duration::from_secs(8)).expect("événement attendu") {
                UiEvent::Trust(_) => self.engine.trust_decision(true),
                UiEvent::State(s) if s.connected && s.channels.len() >= 6 && s.users.iter().any(|u| u.session == s.me) => return s,
                UiEvent::Status(s) if s.phase == "disconnected" => panic!("connexion échouée : {}", s.message),
                _ => {}
            }
        }
    }
}

#[test]
fn first_connection_asks_for_the_fingerprint_then_remembers_it() {
    let srv = start_server();
    let h = harness("trust");
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: PASSWORD.into(), token: String::new() });
    let prompt = h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).expect("question d'empreinte");
    let UiEvent::Trust(p) = prompt else { unreachable!() };
    assert_eq!(p.kind, "unknown");
    assert_eq!(p.fingerprint, fingerprint(&srv.public));
    h.engine.trust_decision(true);
    assert!(h.wait_status("connected").is_some());
    let st = h.wait_state(|s| s.connected && s.channels.len() == 7).expect("état initial");
    assert_eq!(st.current_channel, Some(1), "arrivée dans le salon par défaut");
    assert_eq!(st.users.len(), 1);
    assert!(st.channels.iter().any(|c| c.id == STAFF && c.has_password));
    assert_eq!(st.server_fingerprint, fingerprint(&srv.public));

    // Déconnexion, puis nouvelle connexion : plus de question.
    h.engine.disconnect();
    assert!(h.wait_status("disconnected").is_some());
    while h.rx.try_recv().is_ok() {}
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: PASSWORD.into(), token: String::new() });
    let mut asked = false;
    let ok = h.wait(Duration::from_secs(6), |e| {
        if matches!(e, UiEvent::Trust(_)) {
            asked = true;
        }
        matches!(e, UiEvent::Status(s) if s.phase == "connected")
    });
    assert!(ok.is_some() && !asked, "le serveur est mémorisé");

    // Les réglages retiennent le dernier serveur et le pseudo, jamais le mot de passe.
    let saved = std::fs::read_to_string(h.dir.join("settings.json")).unwrap();
    assert!(saved.contains("david") && saved.contains(&srv.addr) && !saved.contains(PASSWORD));
}

#[test]
fn refusing_the_fingerprint_sends_nothing_and_a_changed_one_needs_confirmation() {
    let srv = start_server();
    let h = harness("mismatch");
    // L'utilisateur refuse l'empreinte inconnue.
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: PASSWORD.into(), token: String::new() });
    h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).unwrap();
    h.engine.trust_decision(false);
    let msg = h.wait_status("disconnected").unwrap();
    assert!(msg.contains("non approuvé"), "{msg}");

    // Une empreinte différente est déjà mémorisée pour ce serveur.
    std::fs::create_dir_all(&h.dir).unwrap();
    std::fs::write(h.dir.join("known_servers.txt"), format!("{} AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA\n", srv.addr)).unwrap();
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: PASSWORD.into(), token: String::new() });
    let UiEvent::Trust(p) = h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).unwrap() else { unreachable!() };
    assert_eq!(p.kind, "mismatch");
    assert_eq!(p.expected.as_deref(), Some("AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA"));
    h.engine.trust_decision(false);
    assert!(h.wait_status("disconnected").is_some());
    let known = std::fs::read_to_string(h.dir.join("known_servers.txt")).unwrap();
    assert!(known.contains("AAAA-AAAA"), "refus : l'ancienne empreinte est conservée");

    // Confirmation : l'empreinte est remplacée et la connexion aboutit.
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: PASSWORD.into(), token: String::new() });
    h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).unwrap();
    h.engine.trust_decision(true);
    assert!(h.wait_status("connected").is_some());
    let known = std::fs::read_to_string(h.dir.join("known_servers.txt")).unwrap();
    assert!(known.contains(&fingerprint(&srv.public)) && !known.contains("AAAA-AAAA"));
    assert_eq!(known.lines().count(), 1);
}

#[test]
fn bad_input_and_bad_password_give_clear_messages() {
    let srv = start_server();
    let h = harness("errors");
    h.engine.connect(ConnectRequest { address: "  ".into(), nick: "x".into(), password: String::new(), token: String::new() });
    assert!(h.wait_status("disconnected").unwrap().contains("adresse"));
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: " ".into(), password: String::new(), token: String::new() });
    assert!(h.wait_status("disconnected").unwrap().contains("pseudo"));
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "x".into(), password: "faux".into(), token: String::new() });
    h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).unwrap();
    h.engine.trust_decision(true);
    let msg = h.wait_status("disconnected").unwrap();
    assert!(msg.contains("mot de passe"), "{msg}");
    // Pas connecté : les commandes le disent.
    assert!(h.engine.say("salut").unwrap_err().contains("Pas connecté"));
    assert!(h.engine.join_channel(2, "").is_err());
}

#[test]
fn chat_moves_mute_and_protected_channels_between_two_engines() {
    let srv = start_server();
    let (alice, bob) = (harness("alice"), harness("bob"));
    let a0 = alice.connect_trusting(&srv, "alice");
    bob.connect_trusting(&srv, "bob");
    alice.wait_state(|s| s.users.len() == 2).unwrap();

    // Chat : dans le même salon seulement.
    alice.engine.join_channel(GENERAL, "").unwrap();
    bob.engine.join_channel(GENERAL, "").unwrap();
    bob.wait_state(|s| s.current_channel == Some(GENERAL) && s.users.iter().all(|u| u.channel == GENERAL)).unwrap();
    alice.engine.say("salut Bob").unwrap();
    let UiEvent::Chat(m) = bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Chat(_))).expect("Bob reçoit") else { unreachable!() };
    assert_eq!((m.nick.as_str(), m.text.as_str(), m.channel_name.as_str(), m.session), ("alice", "salut Bob", "Général", a0.me));
    assert!(m.at > 1_700_000_000);

    // Activité : Bob voit Alice partir, avec le salon concerné.
    alice.engine.join_channel(JEUX, "").unwrap();
    let sys = bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::System { text, .. } if text.contains("parti vers"))).expect("ligne d'activité");
    assert!(matches!(sys, UiEvent::System { channel: Some(GENERAL), .. }));
    assert!(alice.wait_state(|s| s.current_channel == Some(JEUX)).is_some());
    assert!(bob.wait(Duration::from_millis(500), |e| matches!(e, UiEvent::Chat(_))).is_none());

    // Muet / sourd : visibles par l'autre.
    alice.engine.set_muted(true).unwrap();
    let st = bob.wait_state(|s| s.users.iter().any(|u| u.nick == "alice" && u.muted)).expect("Bob voit Alice muette");
    assert!(!st.users.iter().find(|u| u.nick == "alice").unwrap().deafened);
    alice.engine.set_deafened(true).unwrap();
    bob.wait_state(|s| s.users.iter().any(|u| u.nick == "alice" && u.deafened && u.muted)).unwrap();
    let mine = alice.wait_state(|s| s.deafened).unwrap();
    assert!(mine.muted && mine.deafened);
    alice.engine.set_deafened(false).unwrap();
    let mine = alice.wait_state(|s| !s.deafened).unwrap();
    assert!(mine.muted, "le micro retrouve son état d'avant (coupé)");

    // Salon protégé : refus sans mot de passe (message), puis entrée avec.
    bob.engine.join_channel(STAFF, "").unwrap();
    let UiEvent::Notice(n) = bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Notice(_))).unwrap() else { unreachable!() };
    assert!(n.contains("incorrect"), "{n}");
    bob.engine.join_channel(STAFF, "sesame").unwrap();
    let st = bob.wait_state(|s| s.current_channel == Some(STAFF)).expect("Bob entre dans le salon protégé");
    assert_eq!(st.channels.iter().find(|c| c.id == STAFF).unwrap().bitrate_kbps, 96);
}

#[test]
fn local_volume_and_mute_are_per_user_and_listeners_hear_speakers() {
    let srv = start_server();
    let h = harness("prefs");
    h.connect_trusting(&srv, "david");

    // Un second client (sans le moteur) se connecte et parle.
    let conn = net::connect(&srv.addr, "zoe", 0, PASSWORD, &riftcom_protocol::Identity::generate(), "", &mut |_, _| true).unwrap();
    let zoe = Session::start(conn, false).unwrap();
    assert!(zoe.wait_synced(Duration::from_secs(3)));
    let zoe_id = zoe.id();
    let st = h.wait_state(|s| s.users.iter().any(|u| u.session == zoe_id)).unwrap();
    assert_eq!(st.users.iter().find(|u| u.session == zoe_id).unwrap().volume, 100);

    h.engine.set_user_volume(zoe_id, 150).unwrap();
    h.engine.set_user_muted(zoe_id, true).unwrap();
    let st = h.wait_state(|s| s.users.iter().any(|u| u.session == zoe_id && u.volume == 150 && u.local_muted)).expect("préférences visibles");
    assert!(!st.users.iter().find(|u| u.session == st.me).unwrap().local_muted);
    // Zoé est prévenue que David a coupé son son ; puis informée du rétablissement.
    let david = st.me;
    let wait_for = |want: bool| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(3) {
            if zoe.snapshot().muted_by.contains(&david) == want {
                return true;
            }
            thread::sleep(Duration::from_millis(30));
        }
        false
    };
    assert!(wait_for(true), "Zoé voit que David a coupé son son");
    h.engine.set_user_muted(zoe_id, false).unwrap();
    assert!(wait_for(false), "…et que le son est rétabli");
    h.engine.set_user_muted(zoe_id, true).unwrap();
    h.engine.set_master_volume(40);
    assert!(h.wait_state(|s| s.master_volume == 40).is_some());
    assert_eq!(h.engine.settings().master_volume, 40);

    // Zoé parle (un la) : David la voit « en train de parler », même si elle est coupée chez lui.
    let mut tx = zoe.transmitter(48_000, 0.0, false).unwrap();
    let talker = thread::spawn(move || {
        let start = Instant::now();
        for n in 0..60u64 {
            let frame: Vec<f32> = (0..960).map(|i| 0.2 * (2.0 * std::f32::consts::PI * 440.0 * (n * 960 + i) as f32 / 48_000.0).sin()).collect();
            tx.feed(&frame);
            thread::sleep((start + Duration::from_millis(20 * (n + 1))).saturating_duration_since(Instant::now()));
        }
        zoe
    });
    let st = h.wait_state(|s| s.users.iter().any(|u| u.session == zoe_id && u.speaking)).expect("indicateur « parle »");
    let zoe_dto = st.users.iter().find(|u| u.session == zoe_id).unwrap();
    assert!(zoe_dto.loss_percent.is_some());
    let _zoe = talker.join().unwrap();
}

#[test]
fn settings_are_saved_sanitized_and_survive_a_restart() {
    let h = harness("settings");
    let mut s = h.engine.settings();
    s.nick = "  David  ".into();
    s.vad = 7.0;
    s.input_device = Some("HyperX".into());
    s.master_volume = 70;
    h.engine.update_settings(s).unwrap();
    let cur = h.engine.settings();
    assert_eq!((cur.nick.as_str(), cur.vad, cur.master_volume), ("David", 1.0, 70));
    let dir = h.dir.clone();
    drop(h);
    let again = harness_in(dir);
    assert_eq!(again.engine.settings(), cur);
    assert_eq!(again.engine.state().master_volume, 70);
    assert!(!again.engine.state().connected);
    let _ = Settings::default();
}

#[test]
fn disconnect_resets_the_state() {
    let srv = start_server();
    let h = harness("disc");
    h.connect_trusting(&srv, "david");
    h.engine.disconnect();
    assert!(h.wait_status("disconnected").is_some());
    let st = h.wait_state(|s| !s.connected).expect("état vide après déconnexion");
    assert!(st.users.is_empty() && st.channels.is_empty());
    assert!(h.engine.say("x").is_err());
    let _ = Arc::new(());
}

#[test]
fn closing_the_app_during_a_fingerprint_question_does_not_hang() {
    let srv = start_server();
    let h = harness("shutdown");
    h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: PASSWORD.into(), token: String::new() });
    h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).unwrap();
    let start = Instant::now();
    h.engine.shutdown(); // l'utilisateur ferme la fenêtre sans répondre
    assert!(start.elapsed() < Duration::from_secs(3), "fermeture bloquée {:?}", start.elapsed());
}

// ------------------------------------------------------------------ reconnexion automatique

/// Attend, dans l'ordre d'arrivée, que tous les critères soient remplis ; renvoie ce qui manque (vide = succès).
fn wait_all(h: &Harness, timeout: Duration, mut checks: Vec<(&'static str, Box<dyn Fn(&UiEvent) -> bool>)>) -> Vec<&'static str> {
    let start = Instant::now();
    while !checks.is_empty() && start.elapsed() < timeout {
        if let Ok(e) = h.rx.recv_timeout(Duration::from_millis(50)) {
            checks.retain(|(_, f)| !f(&e));
        }
    }
    checks.iter().map(|(n, _)| *n).collect()
}

#[test]
fn the_engine_reconnects_by_itself_after_a_server_restart_and_restores_the_state() {
    let mut srv = start_server();
    let h = harness("reconnect");
    h.connect_trusting(&srv, "david");
    h.engine.join_channel(STAFF, "sesame").unwrap(); // salon protégé : le mot de passe doit être rejoué
    h.wait_state(|s| s.current_channel == Some(STAFF)).expect("dans le salon protégé");
    h.engine.set_muted(true).unwrap();
    h.wait_state(|s| s.muted).unwrap();

    let (addr, secret) = (srv.addr.clone(), srv.secret);
    srv.stop();
    // Le client s'en aperçoit (silence du serveur) et annonce qu'il va réessayer.
    let ev = h.wait(Duration::from_secs(25), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting")).expect("reconnexion annoncée");
    let UiEvent::Status(s) = ev else { unreachable!() };
    assert!(s.message.contains("Connexion perdue"), "{}", s.message);

    // Le « même » serveur revient (même adresse, même identité) : tout est rétabli sans intervention.
    let _srv2 = start_server_with(Some(secret), &addr, PASSWORD);
    let missing = wait_all(&h, Duration::from_secs(40), vec![
        ("connecté", Box::new(|e| matches!(e, UiEvent::Status(s) if s.phase == "connected"))),
        ("salon et muet rétablis", Box::new(|e| matches!(e, UiEvent::State(s) if s.current_channel == Some(STAFF) && s.muted && s.connected))),
        ("message d'activité", Box::new(|e| matches!(e, UiEvent::System { text, .. } if text.contains("rétablie")))),
    ]);
    assert!(missing.is_empty(), "non rétabli : {missing:?}");
}

#[test]
fn a_changed_password_stops_the_reconnection_with_a_clear_message() {
    let mut srv = start_server();
    let h = harness("reconnect-pw");
    h.connect_trusting(&srv, "david");
    let (addr, secret) = (srv.addr.clone(), srv.secret);
    srv.stop();
    h.wait(Duration::from_secs(25), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting")).expect("reconnexion annoncée");
    let _srv2 = start_server_with(Some(secret), &addr, "un-autre-mot-de-passe");
    let msg = match h.wait(Duration::from_secs(40), |e| matches!(e, UiEvent::Status(s) if s.phase == "disconnected")) {
        Some(UiEvent::Status(s)) => s.message,
        _ => panic!("l'arrêt définitif aurait dû être annoncé"),
    };
    assert!(msg.contains("mot de passe"), "{msg}");
    assert!(h.wait_state(|s| !s.connected).is_some());
}

#[test]
fn the_user_can_cancel_a_reconnection() {
    let mut srv = start_server();
    let h = harness("reconnect-cancel");
    h.connect_trusting(&srv, "david");
    let (addr, secret) = (srv.addr.clone(), srv.secret);
    srv.stop();
    h.wait(Duration::from_secs(25), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting")).expect("reconnexion annoncée");
    h.engine.disconnect();
    assert_eq!(h.wait_status("disconnected").as_deref(), Some("Déconnecté."));
    // Le serveur revient : plus rien ne doit se reconnecter.
    let _srv2 = start_server_with(Some(secret), &addr, PASSWORD);
    assert!(h.wait(Duration::from_secs(7), |e| matches!(e, UiEvent::Status(s) if s.phase == "connected" || s.phase == "reconnecting")).is_none());
}

#[test]
fn capturing_a_key_always_ends_with_an_answer() {
    // Sans clavier lisible (machine de test) : réponse immédiate avec un message ; avec clavier : délai de 10 s, rien pressé.
    let h = harness("capture");
    h.engine.capture_key();
    let ev = h.wait(Duration::from_secs(15), |e| matches!(e, UiEvent::KeyCaptured(_))).expect("réponse de capture");
    let UiEvent::KeyCaptured(k) = ev else { unreachable!() };
    assert_eq!(k.key, None);
    assert!(k.message.is_some());
}

// ------------------------------------------------------------------ identités et rôles

fn mint(srv: &Srv, group: &str) -> String {
    TokenStore::load(&srv.dir.join("tokens.json")).unwrap().create(group).unwrap()
}

#[test]
fn a_privilege_key_makes_an_admin_and_the_state_shows_roles_and_rights() {
    let srv = start_server();
    let h = harness("admin");
    let st = h.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    // Les droits arrivent juste après l'état initial.
    let st = h.wait_state(|s| s.permissions.contains(&"kick".to_string())).unwrap_or(st);
    assert_eq!(st.my_groups, vec!["admin".to_string()]);
    assert_eq!(st.my_priority, 100);
    assert!(["kick", "ban", "rename_users", "manage_groups", "manage_channels"].iter().all(|p| st.permissions.contains(&p.to_string())));
    let names: Vec<_> = st.groups.iter().map(|g| (g.name.as_str(), g.priority)).collect();
    assert_eq!(names, vec![("admin", 100), ("directeur", 80), ("commissaire", 60), ("api", 50)], "rôles du plus haut au plus bas");
    assert!(st.groups[0].color.starts_with('#') && !st.groups[0].display.is_empty());
    assert_eq!(st.users.iter().find(|u| u.session == st.me).unwrap().groups, vec!["admin".to_string()]);
    assert!(st.channels.iter().all(|c| !c.restricted));
    // Sans clé : aucun droit.
    let plain = harness("plain");
    let st = plain.connect_trusting(&srv, "bob");
    assert!(st.permissions.is_empty() && st.my_groups.is_empty() && st.my_priority == 0);
    // Une clé déjà utilisée est refusée avec un message clair.
    let copy = harness("copy");
    copy.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "copie".into(), password: PASSWORD.into(), token: "OVX-AAAA-BBBB-CCCC-DDDD".into() });
    copy.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Trust(_))).unwrap();
    copy.engine.trust_decision(true);
    let msg = copy.wait_status("disconnected").unwrap();
    assert!(msg.contains("clé de privilège"), "{msg}");
}

#[test]
fn an_excluded_user_is_disconnected_for_good_without_automatic_reconnection() {
    let srv = start_server();
    let (admin, bob) = (harness("kick-admin"), harness("kick-bob"));
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob_session = bob.connect_trusting(&srv, "bob").me;
    admin.wait_state(|s| s.users.len() == 2 && s.permissions.contains(&"kick".to_string())).unwrap();

    admin.engine.kick(bob_session, "Trop de bruit").unwrap();
    let msg = bob.wait_status("disconnected").expect("Bob est déconnecté");
    assert!(msg.contains("exclu") && msg.contains("Trop de bruit"), "{msg}");
    assert!(bob.wait_state(|s| !s.connected).is_some());
    // Pas de nouvelle tentative : l'exclusion est volontaire.
    assert!(bob.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting" || s.phase == "connecting" || s.phase == "connected")).is_none());
    assert!(admin.wait_state(|s| s.users.len() == 1).is_some());
}

#[test]
fn a_ban_follows_the_identity_file_even_after_the_app_is_reinstalled_in_the_same_profile() {
    let srv = start_server();
    let admin = harness("ban-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob_dir = std::env::temp_dir().join(format!("riftcom-app-banbob-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bob_dir);
    let bob = harness_in(bob_dir.clone());
    let bob_session = bob.connect_trusting(&srv, "bob").me;
    admin.wait_state(|s| s.users.len() == 2 && s.permissions.contains(&"ban".to_string())).unwrap();
    admin.engine.ban(bob_session, "Triche").unwrap();
    let msg = bob.wait_status("disconnected").unwrap();
    assert!(msg.contains("banni") && msg.contains("Triche"), "{msg}");

    // Bob relance l'application (même dossier de configuration = même identité) sous un autre pseudo : refusé.
    drop(bob);
    let bob2 = harness_in(bob_dir.clone());
    bob2.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "autre pseudo".into(), password: PASSWORD.into(), token: String::new() });
    let msg = bob2.wait_status("disconnected").unwrap();
    assert!(msg.contains("banni"), "{msg}");
    assert!(bob_dir.join("identity.key").exists());
    // Une autre installation (autre identité) passe.
    let fresh = harness("ban-fresh");
    fresh.connect_trusting(&srv, "bob");
}

#[test]
fn reconnection_keeps_the_role_and_never_resends_the_spent_privilege_key() {
    let dir = std::env::temp_dir().join(format!("riftcom-app-roleserver-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut srv = start_server_in(None, "127.0.0.1:0", PASSWORD, &dir);
    let h = harness("role-reconnect");
    h.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    h.wait_state(|s| s.permissions.contains(&"kick".to_string())).unwrap();
    let (addr, secret) = (srv.addr.clone(), srv.secret);
    srv.stop();
    h.wait(Duration::from_secs(25), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting")).expect("reconnexion annoncée");
    // Le même serveur revient avec son registre : la clé est consommée, le rôle est retrouvé tout seul.
    let _srv2 = start_server_in(Some(secret), &addr, PASSWORD, &dir);
    let missing = wait_all(&h, Duration::from_secs(40), vec![
        ("connecté", Box::new(|e| matches!(e, UiEvent::Status(s) if s.phase == "connected"))),
        ("rôle retrouvé", Box::new(|e| matches!(e, UiEvent::State(s) if s.connected && s.permissions.contains(&"kick".to_string()) && s.my_groups == vec!["admin".to_string()]))),
    ]);
    assert!(missing.is_empty(), "non rétabli : {missing:?}");
}

#[test]
fn renames_and_role_changes_reach_everyone_with_an_activity_line() {
    let srv = start_server();
    let (admin, bob) = (harness("ren-admin"), harness("ren-bob"));
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob_session = bob.connect_trusting(&srv, "bob").me;
    admin.wait_state(|s| s.users.len() == 2 && s.permissions.contains(&"rename_users".to_string())).unwrap();

    admin.engine.rename_user(bob_session, "Pilote 7").unwrap();
    let sys = bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::System { text, .. } if text.contains("s'appelle maintenant"))).expect("ligne d'activité");
    assert!(matches!(sys, UiEvent::System { text, .. } if text.contains("bob") && text.contains("Pilote 7")));
    assert!(admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session && u.nick == "Pilote 7")).is_some());

    admin.engine.set_group(bob_session, "commissaire", true).unwrap();
    let st = bob.wait_state(|s| s.permissions.contains(&"kick".to_string())).expect("Bob reçoit ses droits");
    assert_eq!((st.my_groups.clone(), st.my_priority), (vec!["commissaire".to_string()], 60));
    assert!(admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session && u.groups == vec!["commissaire".to_string()])).is_some());
    // Sans droit : le serveur répond par une notice, rien ne change.
    bob.engine.kick(admin.engine.state().me, "").unwrap();
    let UiEvent::Notice(n) = bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Notice(_))).unwrap() else { unreachable!() };
    assert!(n.contains("supérieur"), "{n}");
}

// ------------------------------------------------------------------ chuchotements

/// Profil à l'ancien format (destinataires désignés par leur nom) : il doit être converti tout seul.
fn profile(name: &str, forced: bool, targets: Vec<(TargetKind, &str)>) -> WhisperProfileCfg {
    WhisperProfileCfg {
        name: name.into(),
        key: None,
        forced,
        legacy: targets.into_iter().map(|(kind, v)| LegacyTarget { kind, value: v.into() }).collect(),
        ..Default::default()
    }
}

fn with_profiles(h: &Harness, profiles: Vec<WhisperProfileCfg>) {
    let mut s = h.engine.settings();
    s.whisper_profiles = profiles;
    h.engine.update_settings(s).unwrap();
}

#[test]
fn old_name_based_profiles_are_converted_to_ids_then_follow_who_is_online() {
    use TargetKind::*;
    let srv = start_server();
    let profiles = || {
        vec![
            profile("Annonce pilotes", true, vec![(Channel, "jeux")]), // nom de salon : casse sans importance
            profile("Zoé", false, vec![(User, "zoe")]),
            profile("Direction", false, vec![(Role, "commissaire")]),
            profile("Rôle inconnu", false, vec![(Role, "fantôme")]),
        ]
    };
    // Administrateur : tous les droits.
    let admin = harness("whisper-admin");
    with_profiles(&admin, profiles());
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let st = admin.wait_state(|s| s.whispers.len() == 4 && s.whispers[0].active).expect("profils enregistrés");
    let flags: Vec<(bool, bool)> = st.whispers.iter().map(|w| (w.active, w.forced)).collect();
    assert_eq!(flags, vec![(true, true), (false, false), (true, false), (false, false)], "{:?}", st.whispers);
    assert_eq!(st.whispers[0].name, "Annonce pilotes");
    assert_eq!(st.whispers[0].slot, 1);

    // Zoé se connecte : le profil qui la vise devient actif, tout seul.
    let conn = net::connect(&srv.addr, "Zoe", 0, PASSWORD, &riftcom_protocol::Identity::generate(), "", &mut |_, _| true).unwrap();
    let zoe = Session::start(conn, false).unwrap();
    assert!(zoe.wait_synced(Duration::from_secs(3)));
    assert!(admin.wait_state(|s| s.whispers[1].active).is_some(), "le destinataire est apparu");
    drop(zoe);
    assert!(admin.wait_state(|s| !s.whispers[1].active).is_some(), "puis reparti : le profil se désactive");

    // Simple membre : aucun droit de chuchoter, donc aucun profil actif (les réglages restent, eux).
    let member = harness("whisper-member");
    with_profiles(&member, profiles());
    member.connect_trusting(&srv, "membre");
    let st = member.wait_state(|s| s.connected && s.whispers.len() == 4).expect("état");
    assert!(st.whispers.iter().all(|w| !w.active && !w.forced));
}

#[test]
fn whisper_targets_are_kept_by_id_so_renames_and_reconnections_change_nothing() {
    let srv = start_server();
    let admin = harness("whisper-id-admin");
    with_profiles(&admin, vec![profile("Zoé", false, vec![(TargetKind::User, "zoe"), (TargetKind::Channel, "jeux")])]);
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    // Zoé a une identité fixe (comme une vraie installation) : elle revient sous le même identifiant.
    let zoe_identity = riftcom_protocol::Identity::generate();
    let connect_zoe = |nick: &str| {
        let conn = net::connect(&srv.addr, nick, 0, PASSWORD, &zoe_identity, "", &mut |_, _| true).unwrap();
        let s = Session::start(conn, false).unwrap();
        assert!(s.wait_synced(Duration::from_secs(3)));
        s
    };
    let zoe = connect_zoe("zoe");
    let st = admin.wait_state(|s| s.whispers.len() == 1 && s.whispers[0].active).expect("profil actif");
    let zoe_uid = st.users.iter().find(|u| u.nick == "zoe").unwrap().uid.clone();
    assert_eq!(zoe_uid.len(), 16);

    // Les réglages ont été convertis : identifiant + nom mémorisé, et plus rien à l'ancien format.
    let fp = st.server_fingerprint.clone();
    let cfg = admin.engine.settings();
    let targets = cfg.whisper_profiles[0].targets_on(&fp);
    assert_eq!(targets.len(), 2, "{targets:?}");
    assert_eq!((targets[0].kind, targets[0].id.as_str(), targets[0].label.as_str()), (TargetKind::User, zoe_uid.as_str(), "zoe"));
    assert_eq!((targets[1].kind, targets[1].id.as_str(), targets[1].label.as_str()), (TargetKind::Channel, "3", "Jeux"));
    assert!(cfg.whisper_profiles[0].legacy.is_empty());

    // Le pseudo de Zoé change : le profil la vise toujours, et son nom mémorisé suit.
    admin.engine.rename_user(st.users.iter().find(|u| u.nick == "zoe").unwrap().session, "Zoé R.").unwrap();
    admin.wait_state(|s| s.users.iter().any(|u| u.nick == "Zoé R.")).unwrap();
    let t0 = Instant::now();
    while admin.engine.settings().whisper_profiles[0].targets_on(&fp)[0].label != "Zoé R." && t0.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(admin.engine.settings().whisper_profiles[0].targets_on(&fp)[0].label, "Zoé R.");
    assert!(admin.wait_state(|s| s.whispers[0].active).is_some(), "toujours actif");

    // Elle part puis revient sous un tout autre pseudo : même personne, même identifiant, profil de nouveau actif.
    drop(zoe);
    assert!(admin.wait_state(|s| s.users.len() == 1).is_some(), "Zoé est partie");
    let _zoe2 = connect_zoe("Autre pseudo");
    let st = admin.wait_state(|s| s.users.iter().any(|u| u.uid == zoe_uid)).expect("même identifiant au retour");
    assert_eq!(st.users.len(), 2);
    assert!(admin.wait_state(|s| s.whispers[0].active).is_some(), "profil de nouveau actif sans rien retoucher");

    // Quelqu'un d'autre qui prend le pseudo « zoe » n'est pas Zoé : le profil ne le vise pas.
    let imposter = net::connect(&srv.addr, "zoe", 0, PASSWORD, &riftcom_protocol::Identity::generate(), "", &mut |_, _| true).unwrap();
    let imposter = Session::start(imposter, false).unwrap();
    assert!(imposter.wait_synced(Duration::from_secs(3)));
    let st = admin.wait_state(|s| s.users.iter().any(|u| u.nick == "zoe")).unwrap();
    let other = st.users.iter().find(|u| u.nick == "zoe").unwrap();
    assert_ne!(other.uid, zoe_uid);
    assert_eq!(admin.engine.settings().whisper_profiles[0].targets_on(&fp)[0].id, zoe_uid, "le profil n'a pas changé de cible");
}

#[test]
fn a_persons_volume_survives_their_return_a_new_nick_and_an_application_restart() {
    let srv = start_server();
    let h = harness("volume-kept");
    h.connect_trusting(&srv, "david");
    let identity = riftcom_protocol::Identity::generate();
    let connect = |nick: &str| {
        let s = Session::start(net::connect(&srv.addr, nick, 0, PASSWORD, &identity, "", &mut |_, _| true).unwrap(), false).unwrap();
        assert!(s.wait_synced(Duration::from_secs(3)));
        s
    };
    let volume = |s: &StateDto, id: u32| s.users.iter().find(|u| u.session == id).map(|u| u.volume);
    let zoe = connect("zoe");
    let id = zoe.id();
    h.wait_state(|s| volume(s, id) == Some(100)).expect("volume d'origine");
    h.engine.set_user_volume(id, 160).unwrap();
    h.wait_state(|s| volume(s, id) == Some(160)).expect("volume réglé");

    // Elle revient sous un autre pseudo : même volume. Une inconnue reste à 100 %.
    drop(zoe);
    h.wait_state(|s| s.users.len() == 1).expect("partie");
    let zoe = connect("autre pseudo");
    let id = zoe.id();
    h.wait_state(|s| volume(s, id) == Some(160)).expect("volume retrouvé à son retour");
    let other = Session::start(net::connect(&srv.addr, "zoe", 0, PASSWORD, &riftcom_protocol::Identity::generate(), "", &mut |_, _| true).unwrap(), false).unwrap();
    let other_id = other.id();
    h.wait_state(|s| volume(s, other_id) == Some(100)).expect("une autre personne n'hérite pas du volume");

    // Enregistrer les réglages depuis l'interface n'y touche pas, et l'application relancée s'en souvient.
    h.engine.update_settings(h.engine.settings()).unwrap();
    let dir = h.dir.clone();
    h.engine.shutdown();
    let again = harness_in(dir);
    again.connect_trusting(&srv, "david");
    again.wait_state(|s| volume(s, id) == Some(160)).expect("volume retrouvé après redémarrage");
}

#[test]
fn private_messages_go_to_one_person_by_id_and_are_not_echoed() {
    let srv = start_server();
    let (alice, bob, carl) = (harness("mp-alice"), harness("mp-bob"), harness("mp-carl"));
    alice.connect_trusting(&srv, "alice");
    bob.connect_trusting(&srv, "bob");
    carl.connect_trusting(&srv, "carl");
    let st = alice.wait_state(|s| s.users.len() == 3).unwrap();
    assert!(!st.server_version.is_empty(), "version du serveur annoncée");
    let bob_uid = st.users.iter().find(|u| u.nick == "bob").unwrap().uid.clone();
    let alice_uid = st.users.iter().find(|u| u.nick == "alice").unwrap().uid.clone();

    alice.engine.send_private(&bob_uid, "  Salut Bob, tu m'entends ?  ").unwrap();
    let ev = bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Private(_))).expect("Bob reçoit le MP");
    let UiEvent::Private(m) = ev else { unreachable!() };
    assert_eq!((m.nick.as_str(), m.uid.as_str(), m.text.as_str()), ("alice", alice_uid.as_str(), "Salut Bob, tu m'entends ?"));
    assert!(carl.wait(Duration::from_millis(500), |e| matches!(e, UiEvent::Private(_))).is_none(), "personne d'autre ne le reçoit");
    assert!(alice.wait(Duration::from_millis(300), |e| matches!(e, UiEvent::Private(_))).is_none(), "pas d'écho : l'interface garde sa propre copie");

    // Erreurs claires, sans rien envoyer.
    assert!(alice.engine.send_private("pas-un-id", "x").is_err());
    assert!(alice.engine.send_private(&bob_uid, "   ").is_err());
    assert!(alice.engine.send_private("00000000deadbeef", "x").unwrap_err().contains("plus connecté"));
    // Il répond par la même voie.
    bob.engine.send_private(&alice_uid, "Cinq sur cinq").unwrap();
    assert!(alice.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Private(m) if m.text == "Cinq sur cinq" && m.nick == "bob")).is_some());
}

#[test]
fn a_forced_announcement_shows_a_banner_with_the_sender_and_role_then_it_fades() {
    let srv = start_server();
    // Le pilote : application, casque coupé (il est sur Discord à côté).
    let pilot = harness("pilot");
    pilot.connect_trusting(&srv, "pilote");
    pilot.engine.set_deafened(true).unwrap();
    assert!(pilot.wait_state(|s| s.deafened).is_some());

    // La direction de course : administrateur, annonce forcée vers le salon du pilote (le salon d'arrivée, n° 1).
    let conn = net::connect(&srv.addr, "direction", 0, PASSWORD, &riftcom_protocol::Identity::generate(), &mint(&srv, "admin"), &mut |_, _| true).unwrap();
    let director = Session::start(conn, false).unwrap();
    assert!(director.wait_synced(Duration::from_secs(3)));
    let t0 = Instant::now();
    while !director.snapshot().can("whisper_forced") && t0.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(20));
    }
    director.set_whisper(1, true, vec![riftcom_protocol::WhisperTarget::Channel { id: 1 }]);
    thread::sleep(Duration::from_millis(400)); // le profil est un message fiable : il doit être arrivé
    let mut tx = director.transmitter(48_000, 0.01, false).unwrap();
    director.tx_controls().set_whisper_slot(1);
    let talker = thread::spawn(move || {
        let start = Instant::now();
        for n in 0..50u64 {
            let frame: Vec<f32> = (0..960).map(|i| 0.2 * (2.0 * std::f32::consts::PI * 440.0 * (n * 960 + i) as f32 / 48_000.0).sin()).collect();
            tx.feed(&frame);
            thread::sleep((start + Duration::from_millis(20 * (n + 1))).saturating_duration_since(Instant::now()));
        }
        director
    });
    let st = pilot.wait_state(|s| s.announcement.is_some()).expect("bandeau d'annonce");
    let a = st.announcement.as_ref().unwrap();
    assert_eq!(a.nick, "direction");
    assert_eq!(a.role.as_ref().map(|r| r.display.as_str()), Some("Administrateur"), "rôle de l'émetteur affiché");
    let marks = |s: &riftcom_app::StateDto| s.users.iter().map(|u| (u.nick.clone(), u.whisper)).filter(|(_, w)| !w.is_empty()).collect::<Vec<_>>();
    assert_eq!(marks(&st), vec![("direction".to_string(), "announce")], "l'émetteur est signalé dans la liste, et lui seul");
    let director = talker.join().unwrap();
    // L'annonce finie, le bandeau s'efface de lui-même.
    assert!(pilot.wait_state(|s| s.announcement.is_none()).is_some(), "le bandeau disparaît après l'annonce");
    assert!(pilot.wait_state(|s| marks(s).is_empty()).is_some(), "la marque disparaît aussi");
    let _ = director;
}

#[test]
fn a_server_of_another_version_is_explained_and_not_retried() {
    use riftcom_protocol::frame;
    // Faux serveur plus récent que le client : il répond à tout ClientHello par l'avis de version.
    let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = sock.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok((_, from)) = sock.recv_from(&mut buf) {
            let mut notice = frame::encode_version_notice();
            notice[2] = frame::VERSION + 1;
            let _ = sock.send_to(&notice, from);
        }
    });
    let h = harness("version");
    h.engine.connect(ConnectRequest { address: addr, nick: "x".into(), password: String::new(), token: String::new() });
    let msg = h.wait_status("disconnected").expect("l'échec doit être annoncé tout de suite");
    assert!(msg.contains("plus récent") && msg.contains("mets ton client à jour"), "{msg}");
}

#[test]
fn an_admin_edits_channels_and_roles_from_the_engine_and_the_state_follows() {
    let srv = start_server();
    let admin = harness("admin-edit");
    let st = admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    assert!(st.channels.iter().any(|c| c.is_default) && st.permissions.contains(&"manage_channels".to_string()));
    // Création d'un salon protégé et réservé, sous « Jeux » : le rang, le rôle admis et l'absence de mot de passe en clair.
    admin.engine.save_channel(0, Some(JEUX), "Stand C", 4, 64, Some("pw-stand"), vec!["directeur".into()]).unwrap();
    let st = admin.wait_state(|s| s.channels.iter().any(|c| c.name == "Stand C" && c.has_password && c.restricted && !c.access_groups.is_empty())).expect("salon créé");
    let c = st.channels.iter().find(|c| c.name == "Stand C").unwrap();
    assert_eq!((c.parent, c.max_users, c.access_groups.clone()), (Some(JEUX), 4, vec!["directeur".to_string()]));
    let id = c.id;
    // Salon d'arrivée, déplacement, suppression.
    admin.engine.set_default_channel(GENERAL).unwrap();
    admin.wait_state(|s| s.channels.iter().any(|c| c.id == GENERAL && c.is_default)).expect("salon d'arrivée changé");
    admin.engine.move_channel(id, None, 0).unwrap();
    admin.wait_state(|s| s.channels.iter().any(|c| c.id == id && c.parent.is_none() && c.position == 0)).expect("salon déplacé");
    admin.engine.delete_channel(id).unwrap();
    admin.wait_state(|s| s.channels.iter().all(|c| c.id != id)).expect("salon supprimé");
    // Rôles : création, permissions visibles dans l'état, suppression.
    admin.engine.save_group(true, "arbitre", "Arbitre", "#ff8800", 40, vec!["kick".into()]).unwrap();
    let st = admin.wait_state(|s| s.groups.iter().any(|g| g.name == "arbitre" && g.permissions == vec!["kick".to_string()])).expect("rôle créé");
    assert_eq!(st.groups.iter().find(|g| g.name == "arbitre").unwrap().color, "#ff8800");
    admin.engine.delete_group("arbitre").unwrap();
    admin.wait_state(|s| s.groups.iter().all(|g| g.name != "arbitre")).expect("rôle supprimé");
    // Un simple membre ne voit ni les accès des salons ni les permissions des rôles, et le serveur refuse ses demandes.
    let bob = harness("admin-edit-bob");
    let st = bob.connect_trusting(&srv, "bob");
    assert!(st.groups.iter().all(|g| g.permissions.is_empty()) && st.channels.iter().all(|c| c.access_groups.is_empty()));
    bob.engine.delete_channel(GENERAL).unwrap();
    assert!(bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Notice(t) if t.contains("permission"))).is_some());
}

#[test]
fn an_admin_moves_and_silences_people_from_the_engine() {
    let srv = start_server();
    let admin = harness("mod-admin");
    let st = admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    assert!(st.users.iter().all(|u| !u.silenced));
    let bob = harness("mod-bob");
    let bob_state = bob.connect_trusting(&srv, "bob");
    let bob_session = bob_state.me;
    // Déplacement forcé dans un salon protégé par mot de passe (STAFF), sans le connaître.
    admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session)).expect("bob visible");
    assert!(admin.engine.move_users(vec![], STAFF).is_err(), "aucune sélection : refusé tout de suite");
    admin.engine.move_users(vec![bob_session], STAFF).unwrap();
    bob.wait_state(|s| s.current_channel == Some(STAFF)).expect("Bob est dans le salon protégé");
    // Mise au silence : individu, puis salon.
    admin.engine.silence("user", &bob_session.to_string(), true).unwrap();
    admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session && u.silenced)).expect("silence visible");
    bob.wait_state(|s| s.users.iter().any(|u| u.session == s.me && u.silenced)).expect("Bob le sait");
    admin.engine.silence("user", &bob_session.to_string(), false).unwrap();
    admin.wait_state(|s| s.users.iter().all(|u| !u.silenced)).expect("parole rendue");
    admin.engine.silence("channel", &STAFF.to_string(), true).unwrap();
    admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session && u.silenced)).expect("salon réduit au silence");
    assert!(admin.engine.silence("nimporte", "1", true).is_err());
    // Un simple membre se fait refuser par le serveur.
    bob.engine.move_users(vec![admin.wait_state(|s| s.connected).unwrap().me], GENERAL).unwrap();
    assert!(bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Notice(t) if t.contains("permission"))).is_some());
}

#[test]
fn roles_nicknames_and_avatars_work_from_the_engine() {
    let srv = start_server();
    let admin = harness("prof-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob = harness("prof-bob");
    let bob_state = bob.connect_trusting_with(&srv, "bob", &mint(&srv, "commissaire"));
    let bob_session = bob_state.me;
    admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session)).expect("bob visible");

    // Déplacement d'un rôle entier, vers un salon protégé par mot de passe.
    assert!(admin.engine.move_group("commissaire", STAFF).is_ok());
    bob.wait_state(|s| s.current_channel == Some(STAFF)).expect("Bob a suivi son rôle");

    // Mon pseudo : refusé s'il est invalide ; accepté, il est retenu pour la prochaine connexion.
    assert!(bob.engine.set_nick("  ").is_err());
    bob.engine.set_nick("Bobby").unwrap();
    admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session && u.nick == "Bobby")).expect("renommage visible");
    assert!(bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::SettingsChanged)).is_some());
    assert_eq!(bob.engine.settings().nick, "Bobby");

    // Avatar : image invalide refusée avant tout envoi ; image valide, visible chez les autres, téléchargée une fois.
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend((0..20_000u32).map(|i| (i * 13 % 251) as u8));
    assert!(bob.engine.set_avatar("pas du base64 !").is_err());
    assert!(bob.engine.set_avatar(&riftcom_app::b64::encode(b"<svg xmlns='http://www.w3.org/2000/svg'/>")).is_err());
    assert!(bob.engine.set_avatar(&riftcom_app::b64::encode(&vec![0xFF; 60_000])).is_err(), "trop lourde");
    assert!(bob.engine.own_avatar().is_none());
    bob.engine.set_avatar(&riftcom_app::b64::encode(&png)).unwrap();
    let st = admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session && !u.avatar.is_empty())).expect("avatar annoncé");
    let hex = st.users.iter().find(|u| u.session == bob_session).unwrap().avatar.clone();
    // On attend l'image elle-même, pas l'événement : sur une machine rapide, il a pu passer pendant l'attente de l'état.
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while admin.engine.avatar_data(&hex).is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(admin.engine.avatar_data(&hex).is_some(), "image reçue et mise en cache");
    let url = admin.engine.avatar_data(&hex).expect("image en cache");
    assert!(url.starts_with("data:image/png;base64,"));
    assert_eq!(riftcom_app::b64::decode(url.split(',').nth(1).unwrap()).unwrap(), png);
    assert!(admin.engine.avatar_data("../../secret").is_none());

    // Reconnexion : l'avatar est renvoyé tout seul (le serveur ne garde rien).
    bob.engine.disconnect();
    admin.wait_state(|s| s.users.iter().all(|u| u.session != bob_session)).expect("Bob est parti");
    assert_eq!(bob.engine.own_avatar().as_ref(), Some(&url), "visible hors connexion");
    bob.connect_trusting(&srv, "Bob2");
    // Le pseudo de l'écran de connexion est prioritaire sur celui d'avant ; l'avatar, lui, est renvoyé tout seul.
    let st = admin.wait_state(|s| s.users.iter().any(|u| u.nick == "Bob2" && u.avatar == hex)).expect("avatar renvoyé à la reconnexion");
    let again_session = st.users.iter().find(|u| u.nick == "Bob2").unwrap().session;

    // Retrait par un administrateur ; puis par son propriétaire.
    admin.engine.remove_avatar(again_session).unwrap();
    admin.wait_state(|s| s.users.iter().any(|u| u.session == again_session && u.avatar.is_empty())).expect("avatar retiré");
    bob.engine.clear_avatar();
    assert!(!bob.dir.join("avatar.img").exists());
}

#[test]
fn an_admin_lists_and_lifts_bans_from_the_engine() {
    let srv = start_server();
    let admin = harness("unban-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob = harness("ban-bob");
    let bob_session = bob.connect_trusting(&srv, "bob").me;
    admin.wait_state(|s| s.users.iter().any(|u| u.session == bob_session)).expect("bob visible");
    assert!(admin.engine.unban("pas-un-id").is_err(), "identifiant invalide refusé tout de suite");
    admin.engine.ban(bob_session, "Insultes").unwrap();
    bob.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Status(s) if s.phase == "disconnected")).expect("Bob est déconnecté");
    admin.engine.request_bans().unwrap();
    let st = admin.wait_state(|s| s.bans.len() == 1).expect("liste des bannis");
    assert_eq!((st.bans[0].nick.as_str(), st.bans[0].reason.as_str(), st.bans[0].by.as_str()), ("bob", "Insultes", "root"));
    admin.engine.unban(&st.bans[0].uid).unwrap();
    admin.wait_state(|s| s.bans.is_empty()).expect("plus personne de banni");
}

#[test]
fn an_admin_creates_keys_and_exports_then_imports_channels_from_the_engine() {
    let srv = start_server();
    let admin = harness("api-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    admin.wait_state(|s| s.permissions.contains(&"manage_groups".to_string())).expect("droits reçus");

    // Clé de privilège demandée depuis le moteur.
    admin.engine.create_token("commissaire").unwrap();
    let Some(UiEvent::TokenCreated { group, token }) = admin.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::TokenCreated { .. })) else { panic!("clé attendue") };
    assert_eq!(group, "commissaire");
    assert!(token.starts_with("RFC-"));

    // Export, puis import (fusion) d'un nouveau salon.
    admin.engine.export_channels(false).unwrap();
    let Some(UiEvent::ChannelsExported { json }) = admin.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::ChannelsExported { .. })) else { panic!("export attendu") };
    assert!(json.contains("\"channels\""));
    assert!(admin.engine.import_channels("  ", false).is_err());
    admin.engine.import_channels(r#"{"version":1,"channels":[{"name":"Importé par API"}]}"#, false).unwrap();
    let Some(UiEvent::ChannelsImported { ok, text }) = admin.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::ChannelsImported { .. })) else { panic!("résultat attendu") };
    assert!(ok, "{text}");
    admin.wait_state(|s| s.channels.iter().any(|c| c.name == "Importé par API")).expect("le nouveau salon apparaît");
    // Refus : fichier invalide.
    admin.engine.import_channels("{pas du json", false).unwrap();
    let Some(UiEvent::ChannelsImported { ok, .. }) = admin.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::ChannelsImported { .. })) else { panic!() };
    assert!(!ok);
}

#[test]
fn the_name_and_images_of_the_server_reach_the_interface_and_stay_known_offline() {
    let srv = start_server();
    let admin = harness("profile-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    admin.wait_state(|s| s.server_profile.is_some() && s.permissions.contains(&"edit_server".to_string())).expect("modifiable");
    assert!(admin.engine.set_server_profile("Sprint", "file:///C:/", 10, 0).is_err());
    assert!(admin.engine.set_server_profile("Sprint", "", 10, 10).is_err());
    assert!(admin.engine.set_server_image("icon", &riftcom_app::b64::encode(b"<svg></svg>")).is_err());
    admin.engine.set_server_profile(" Courses sprint ", "https://exemple.org/", 32, 2).unwrap();
    let image = |seed: u8, n: usize| [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], &vec![seed; n]].concat();
    admin.engine.set_server_image("icon", &riftcom_app::b64::encode(&image(1, 20_000))).unwrap();
    admin.engine.set_server_image("banner", &riftcom_app::b64::encode(&image(2, 90_000))).unwrap();

    let bob = harness("profile-bob");
    bob.connect_trusting(&srv, "bob");
    let st = bob.wait_state(|s| s.server_profile.as_ref().is_some_and(|p| !p.icon.is_empty() && !p.banner.is_empty())).expect("présentation reçue");
    let p = st.server_profile.unwrap();
    assert_eq!((p.name.as_str(), p.slots, p.reserved, bob.engine.server_link().as_str()), ("Courses sprint", 32, 2, "https://exemple.org/"));
    let has = |h: &str| (0..300).any(|_| bob.engine.avatar_data(h).is_some() || { thread::sleep(Duration::from_millis(20)); false });
    assert!(has(&p.icon) && has(&p.banner), "images téléchargées");
    let known = bob.engine.known_servers();
    assert_eq!((known[&srv.addr].name.as_str(), &known[&srv.addr].icon), ("Courses sprint", &p.icon));

    // Nouvelle icône : elle remplace l'ancienne, y compris sur le disque.
    admin.engine.set_server_image("icon", &riftcom_app::b64::encode(&image(3, 500))).unwrap();
    let new = bob.wait_state(|s| s.server_profile.as_ref().is_some_and(|q| q.icon != p.icon)).unwrap().server_profile.unwrap();
    assert!(has(&new.icon));
    assert!(bob.engine.avatar_data(&p.icon).is_none(), "l'ancienne est supprimée");
}

#[test]
fn the_welcome_message_and_the_event_sounds_reach_the_interface() {
    use riftcom_app::sounds::SoundKind;
    let mut srv = start_server();
    let admin = harness("welcome-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    admin.wait_state(|s| s.welcome.is_some() && s.permissions.contains(&"edit_welcome".to_string())).expect("message modifiable");
    assert!(admin.engine.set_welcome(false, &"x".repeat(2000)).is_err());
    admin.engine.set_welcome(true, "Bienvenue {pseudo} !\nBon jeu.").unwrap();
    admin.wait_state(|s| s.welcome.as_ref().is_some_and(|w| w.popup && w.text.starts_with("Bienvenue"))).expect("message enregistré");

    let bob = harness("welcome-bob");
    bob.connect_trusting(&srv, "bob");
    let is_welcome = |e: &UiEvent| matches!(e, UiEvent::Welcome { popup: true, text, .. } if text == "Bienvenue bob !\nBon jeu.");
    // `connect_trusting` peut avoir déjà consommé l'événement : on se reconnecte pour l'observer.
    bob.wait(Duration::from_millis(400), |_| false); // le temps que le son d'arrivée soit joué
    bob.engine.disconnect();
    bob.wait_status("disconnected").expect("déconnecté");
    bob.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "bob".into(), password: PASSWORD.into(), token: String::new() });
    bob.wait(Duration::from_secs(6), is_welcome).expect("message montré, pseudo inséré");
    let st = bob.wait_state(|s| s.connected && s.users.len() == 2).unwrap();
    assert_eq!(st.welcome.unwrap().text, "", "le texte brut n'est pas donné à ceux qui ne peuvent pas le modifier");

    // Sons : le mien à l'entrée, un seul pour un groupe, aucun casque coupé.
    let played = |h: &Harness, k| { h.wait(Duration::from_millis(500), |_| false); h.engine.sounds_played(k) };
    assert_eq!(played(&bob, SoundKind::Enter), 2);
    assert_eq!(bob.engine.sounds_played(SoundKind::Disconnect), 1);
    thread::sleep(Duration::from_millis(1600));
    let before = admin.engine.sounds_played(SoundKind::Join);
    let crowd: Vec<Session> = (0..12)
        .map(|i| Session::start(net::connect(&srv.addr, &format!("p{i}"), 0, PASSWORD, &riftcom_protocol::Identity::generate(), "", &mut |_, _| true).unwrap(), false).unwrap())
        .collect();
    admin.wait_state(|s| s.users.len() == 14).expect("tout le monde est là");
    assert_eq!(played(&admin, SoundKind::Join), before + 1, "un seul son pour douze arrivées");
    thread::sleep(Duration::from_millis(1600));
    bob.engine.set_deafened(true).unwrap();
    let leaves = (admin.engine.sounds_played(SoundKind::Leave), bob.engine.sounds_played(SoundKind::Leave));
    drop(crowd);
    admin.wait_state(|s| s.users.len() == 2).expect("tout le monde est parti");
    assert_eq!(played(&admin, SoundKind::Leave), leaves.0 + 1);
    assert_eq!(bob.engine.sounds_played(SoundKind::Leave), leaves.1, "casque coupé : aucun son");

    // Reconnexion automatique : le message d'arrivée n'est pas remontré.
    let (addr, secret, dir) = (srv.addr.clone(), srv.secret, srv.dir.clone());
    srv.stop();
    admin.wait(Duration::from_secs(25), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting")).expect("connexion perdue");
    assert_eq!(admin.engine.sounds_played(SoundKind::Disconnect), 1);
    let _srv2 = start_server_in(Some(secret), &addr, PASSWORD, &dir);
    let mut shown = false;
    admin
        .wait(Duration::from_secs(25), |e| {
            shown |= matches!(e, UiEvent::Welcome { .. });
            matches!(e, UiEvent::State(s) if s.connected && s.welcome.as_ref().is_some_and(|w| !w.text.is_empty()))
        })
        .expect("reconnecté");
    assert!(!shown && admin.wait(Duration::from_millis(500), |e| matches!(e, UiEvent::Welcome { .. })).is_none(), "pas remontré");
}

#[test]
fn the_soundboard_needs_its_right_and_reaches_the_channel_or_a_whisper_profile() {
    use riftcom_app::{Board, Pad};
    let srv = start_server();
    let admin = harness("board-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob = harness("board-bob");
    bob.connect_trusting(&srv, "bob");
    let st = admin.wait_state(|s| s.users.len() == 2 && s.permissions.contains(&"soundboard".to_string())).expect("droit accordé à l'administrateur");
    assert!(!bob.engine.state().permissions.contains(&"soundboard".to_string()));

    // Une seconde de son ; la même grille des deux côtés.
    let pcm: Vec<u8> = (0..48_000).flat_map(|i| (((i as f32 * 0.06).sin() * 9000.0) as i16).to_le_bytes()).collect();
    let data = riftcom_app::b64::encode(&pcm);
    let board = |h: &Harness| {
        let sound = h.engine.add_board_sound(&data).unwrap();
        let pad = |col, dest| Pad { col, dest, name: format!("Son {col}"), sound: sound.clone(), ..Default::default() };
        h.engine.save_board(Board { pads: vec![pad(0, 0), pad(1, 1), pad(2, 255), Pad { col: 3, ..Default::default() }], ..Default::default() }).unwrap()
    };
    with_profiles(&admin, vec![profile("Bob", false, vec![(TargetKind::User, "absent")])]);
    let saved = board(&admin);
    board(&bob);
    assert!(bob.engine.play_pad(0, 0, false).unwrap_err().contains("permission"));
    assert!(bob.engine.play_pad(0, 0, true).is_err(), "même l'écoute seule fait partie du soundboard");

    let root = st.me;
    let hears = move |s: &riftcom_app::StateDto, whisper: &str| s.users.iter().any(|u| u.session == root && u.speaking && u.whisper == whisper);
    let ended = |h: &Harness| h.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Sound(None)));

    // Vers le salon : bob l'entend, puis le son se termine tout seul.
    admin.engine.play_pad(0, 0, false).unwrap();
    admin.wait(Duration::from_secs(2), |e| matches!(e, UiEvent::Sound(Some(p)) if p.col == 0 && !p.solo && (p.seconds - 1.0).abs() < 0.01)).expect("début signalé");
    bob.wait_state(|s| hears(s, "")).expect("bob entend le son");
    ended(&admin).expect("fin signalée");
    bob.wait_state(|s| !s.users.iter().any(|u| u.speaking)).expect("plus rien");

    // Pour moi seul : rien ne part.
    admin.engine.play_pad(0, 0, true).unwrap();
    assert!(bob.wait(Duration::from_millis(600), |e| matches!(e, UiEvent::State(s) if hears(s, ""))).is_none());
    admin.engine.stop_sound();
    ended(&admin).expect("arrêt signalé");

    // Vers un profil de chuchotement : refusé tant que personne n'est visé, puis reçu comme un chuchotement.
    assert!(admin.engine.play_pad(0, 1, false).is_err());
    with_profiles(&admin, vec![profile("Bob", false, vec![(TargetKind::User, "bob")])]);
    admin.wait_state(|s| s.whispers.first().is_some_and(|w| w.active)).expect("profil prêt");
    admin.engine.play_pad(0, 1, false).unwrap();
    bob.wait_state(|s| hears(s, "whisper")).expect("bob reçoit le son en chuchotement");
    admin.wait_state(|s| hears(s, "whisper") && s.whispering.as_deref() == Some("Bob")).expect("je me vois chuchoter, comme avec la touche");

    // Micro coupé : le son s'arrête, et on ne peut pas en lancer un autre.
    admin.engine.set_muted(true).unwrap();
    ended(&admin).expect("coupé avec le micro");
    assert!(admin.engine.play_pad(0, 0, false).unwrap_err().contains("micro"));
    admin.engine.set_muted(false).unwrap();
    for (col, why) in [(2, "destination"), (3, "son"), (7, "vide")] {
        assert!(admin.engine.play_pad(0, col, false).unwrap_err().contains(why), "case {col}");
    }

    // Partage : les sons suivent, et le profil inconnu chez bob est à choisir.
    let got = bob.engine.import_board(&admin.engine.export_board().unwrap()).unwrap();
    assert_eq!((got.pads[0].sound.clone(), got.pads[0].dest, got.pads[1].dest), (saved.pads[0].sound.clone(), 0, 255));
}

/// `secs` secondes de son dans la case (0, 0), vers le salon.
fn board_with(h: &Harness, secs: usize) {
    use riftcom_app::{Board, Pad};
    let pcm: Vec<u8> = (0..48_000 * secs).flat_map(|i| (((i as f32 * 0.06).sin() * 9000.0) as i16).to_le_bytes()).collect();
    let sound = h.engine.add_board_sound(&riftcom_app::b64::encode(&pcm)).unwrap();
    h.engine.save_board(Board { pads: vec![Pad { name: "Hymne".into(), sound, ..Default::default() }], ..Default::default() }).unwrap();
}

#[test]
fn a_long_sound_needs_its_own_right_even_while_it_plays() {
    let srv = start_server();
    let admin = harness("long-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    admin.engine.save_group(true, "dj", "DJ", "#ff8800", 40, vec!["soundboard".into()]).unwrap();
    admin.wait_state(|s| s.groups.iter().any(|g| g.name == "dj")).expect("rôle créé");
    let bob = harness("long-bob");
    let me = bob.connect_trusting(&srv, "bob").me;
    admin.wait_state(|s| s.users.iter().any(|u| u.session == me)).expect("bob visible");
    admin.engine.set_group(me, "dj", true).unwrap();
    bob.wait_state(|s| s.permissions.contains(&"soundboard".to_string())).expect("droit reçu");

    // Trente secondes pile : permis. Une de plus : refusé, sauf pour soi seul.
    board_with(&bob, 30);
    bob.engine.play_pad(0, 0, false).unwrap();
    bob.engine.stop_sound();
    board_with(&bob, 31);
    assert!(bob.engine.play_pad(0, 0, false).unwrap_err().contains("Sons longs"));
    bob.engine.play_pad(0, 0, true).unwrap();
    bob.engine.stop_sound();

    // Avec le droit : le son part. Droit retiré pendant le son : il s'arrête.
    admin.engine.save_group(false, "dj", "DJ", "#ff8800", 40, vec!["soundboard".into(), "long_sounds".into()]).unwrap();
    bob.wait_state(|s| s.permissions.contains(&"long_sounds".to_string())).expect("droit reçu");
    while bob.rx.try_recv().is_ok() {}
    bob.engine.play_pad(0, 0, false).unwrap();
    admin.wait_state(|s| s.users.iter().any(|u| u.session == me && u.speaking)).expect("le salon entend le son");
    admin.engine.save_group(false, "dj", "DJ", "#ff8800", 40, vec!["soundboard".into()]).unwrap();
    bob.wait(Duration::from_secs(4), |e| matches!(e, UiEvent::Sound(None))).expect("arrêté avec le droit");
    assert!(bob.engine.state().permissions.contains(&"soundboard".to_string()));
}

/// Trois minutes en vrai : `cargo test -p riftcom-app --test engine -- --ignored`.
#[test]
#[ignore = "dure trois minutes"]
fn a_three_minute_sound_goes_to_its_end() {
    let srv = start_server();
    let admin = harness("hymn-admin");
    admin.connect_trusting_with(&srv, "root", &mint(&srv, "admin"));
    let bob = harness("hymn-bob");
    bob.connect_trusting(&srv, "bob");
    board_with(&admin, 180);
    let start = Instant::now();
    admin.engine.play_pad(0, 0, false).unwrap();
    bob.wait_state(|s| s.users.iter().any(|u| u.speaking)).expect("bob entend le son");
    admin.wait(Duration::from_secs(190), |e| matches!(e, UiEvent::Sound(None))).expect("fin signalée");
    assert!((179.0..184.0).contains(&start.elapsed().as_secs_f32()), "{:?}", start.elapsed());
}

impl Harness {
    /// Attend un événement du deuxième onglet (les questions d'empreinte sont acceptées).
    fn wait1(&self, mut pred: impl FnMut(&UiEvent) -> bool) -> Option<UiEvent> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            match self.rx1.recv_timeout(Duration::from_millis(50)) {
                Ok(UiEvent::Trust(_)) => self.engine.trust_decision_for(1, true),
                Ok(e) if pred(&e) => return Some(e),
                _ => {}
            }
        }
        None
    }

    fn wait1_state(&self, pred: impl Fn(&StateDto) -> bool) -> Option<StateDto> {
        match self.wait1(|e| matches!(e, UiEvent::State(s) if pred(s))) {
            Some(UiEvent::State(s)) => Some(s),
            _ => None,
        }
    }

    fn connect_second_tab(&self, srv: &Srv, nick: &str) {
        self.engine.select_tab(1);
        self.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: nick.into(), password: srv.password.clone(), token: String::new() });
    }
}

fn synced(s: &StateDto) -> bool {
    s.connected && s.channels.len() >= 6 && s.users.iter().any(|u| u.session == s.me)
}

#[test]
fn two_servers_at_once_are_independent_and_the_mic_follows_the_tab() {
    let (mut one, two) = (start_server(), start_server());
    let h = harness("tabs");
    h.connect_trusting(&one, "david");
    let (bob, eve) = (harness("tabs-bob"), harness("tabs-eve"));
    bob.connect_trusting(&one, "bob");
    eve.connect_trusting(&two, "eve");

    // Un onglet vide ne prend pas le micro ; une fois connecté, si.
    h.engine.select_tab(1);
    assert_eq!(h.engine.active_tab(), 0);
    h.connect_second_tab(&two, "david");
    let st = h.wait1_state(synced).expect("deuxième serveur");
    assert_eq!((h.engine.active_tab(), st.server_fingerprint.as_str()), (1, fingerprint(&two.public).as_str()));

    // Les commandes vont à l'onglet affiché, et à lui seul.
    h.engine.say("bonjour deux").unwrap();
    eve.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Chat(m) if m.text == "bonjour deux")).expect("reçu par le deuxième serveur");
    assert!(bob.wait(Duration::from_millis(400), |e| matches!(e, UiEvent::Chat(_))).is_none());
    // Le raccourci déplace le micro et prévient l'interface ; les commandes restent à l'onglet affiché jusqu'à ce qu'elle suive.
    h.engine.switch_mic();
    assert_eq!(h.engine.active_tab(), 0);
    h.engine.join_channel(GENERAL, "").unwrap();
    h.wait1_state(|s| s.current_channel == Some(GENERAL)).expect("l'onglet affiché a changé de salon");
    h.wait(Duration::from_secs(2), |e| matches!(e, UiEvent::TabSwitched(0))).expect("interface prévenue");
    h.engine.select_tab(0);
    h.engine.say("bonjour un").unwrap();
    bob.wait(Duration::from_secs(3), |e| matches!(e, UiEvent::Chat(m) if m.text == "bonjour un")).expect("reçu par le premier serveur");

    // Le premier serveur tombe : son onglet se reconnecte, l'autre continue sans à-coup.
    one.stop();
    assert!(h.wait(Duration::from_secs(14), |e| matches!(e, UiEvent::Status(s) if s.phase == "reconnecting")).is_some());
    while h.rx1.try_recv().is_ok() {}
    let start = Instant::now();
    h.engine.select_tab(1);
    h.engine.join_channel(JEUX, "").unwrap();
    h.wait1_state(|s| s.current_channel == Some(JEUX)).expect("le deuxième onglet répond");
    assert!(start.elapsed() < Duration::from_secs(2), "sans attendre la reconnexion de l'autre");
}

#[test]
fn the_same_server_twice_needs_its_right() {
    let srv = start_server();
    let bob = harness("double-bob");
    bob.connect_trusting(&srv, "bob");
    // Sans le droit : refusé avant même de toucher à la première connexion.
    bob.connect_second_tab(&srv, "bob");
    let Some(UiEvent::Status(s)) = bob.wait1(|e| matches!(e, UiEvent::Status(s) if s.phase == "disconnected")) else { panic!("refus attendu") };
    assert!(s.message.contains("connexion en double"), "{}", s.message);
    assert_eq!(bob.engine.active_tab(), 0, "le micro n'a pas bougé");
    bob.engine.select_tab(0);
    assert!(bob.engine.state().connected);

    // Avec le droit : deux connexions de la même personne, chacune dans son salon.
    let h = harness("double");
    h.connect_trusting_with(&srv, "david", &mint(&srv, "admin"));
    h.engine.select_tab(1);
    h.engine.connect_twin(0).unwrap();
    let st = h.wait1_state(|s| synced(s) && s.users.len() == 3).expect("deuxième connexion");
    let mine: Vec<_> = st.users.iter().filter(|u| u.nick == "david").collect();
    assert!(mine.len() == 2 && mine[0].uid == mine[1].uid && mine[0].session != mine[1].session);
    h.engine.join_channel(GENERAL, "").unwrap();
    let first = h.wait_state(|s| s.users.iter().any(|u| u.nick == "david" && u.channel == GENERAL)).expect("vu depuis le premier onglet");
    assert_eq!(first.current_channel, Some(1), "la première connexion n'a pas bougé");
    // Une troisième connexion au même serveur est refusée, sans fermer aucune des deux autres.
    h.engine.select_tab(2);
    h.engine.connect_twin(0).unwrap();
    thread::sleep(Duration::from_millis(1500));
    assert!(!h.engine.state().connected);
    assert_eq!(h.engine.active_tab(), 1, "un refus ne déplace pas le micro");
    h.engine.disconnect_tab(2);
    // Fermer un onglet laisse l'autre en place.
    h.engine.select_tab(0);
    h.engine.disconnect_tab(1);
    bob.wait_state(|s| s.users.len() == 2).expect("une connexion de moins");
    assert!(h.engine.state().connected && h.engine.active_tab() == 0);
}

#[test]
fn five_servers_at_once_with_one_of_them_twice() {
    let servers: Vec<Srv> = (0..5).map(|_| start_server()).collect();
    let h = harness("many");
    let state_of = |tab: usize, until: &dyn Fn(&StateDto) -> bool| {
        h.engine.select_tab(tab);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            h.engine.trust_decision_for(tab, true);
            let s = h.engine.state();
            if until(&s) {
                return s;
            }
            thread::sleep(Duration::from_millis(30));
        }
        panic!("onglet {tab} : état attendu jamais reçu");
    };
    for (tab, srv) in servers.iter().enumerate() {
        h.engine.select_tab(tab);
        let token = if tab == 0 { mint(srv, "admin") } else { String::new() };
        h.engine.connect(ConnectRequest { address: srv.addr.clone(), nick: "david".into(), password: srv.password.clone(), token });
        let s = state_of(tab, &synced);
        assert_eq!(s.server_fingerprint, fingerprint(&srv.public));
        assert_eq!(h.engine.active_tab(), tab, "le micro suit");
    }
    // La deuxième connexion au premier serveur s'ouvre en plus des cinq autres.
    h.engine.select_tab(5);
    h.engine.connect_twin(0).unwrap();
    assert_eq!(state_of(5, &synced).users.len(), 2);
    // Le raccourci parcourt les onglets dans l'ordre d'ouverture, en sautant ceux qui sont fermés.
    h.engine.disconnect_tab(2);
    thread::sleep(Duration::from_millis(500));
    let seen: Vec<usize> = (0..5).map(|_| { h.engine.switch_mic(); h.engine.active_tab() }).collect();
    assert_eq!(seen, [0, 1, 3, 4, 5]);
    // Onglets triés à la souris : le raccourci suit. Un onglet inconnu ou répété est ignoré, un onglet oublié reste à la fin.
    h.engine.set_tab_order(&[5, 3, 99, 3, 0, 1]);
    let seen: Vec<usize> = (0..5).map(|_| { h.engine.switch_mic(); h.engine.active_tab() }).collect();
    assert_eq!(seen, [3, 0, 1, 4, 5]);
    for tab in [0, 1, 3, 4, 5] {
        state_of(tab, &synced);
    }
}

/// Micro ouvert depuis les Réglages, hors connexion. Le workflow « Client Linux » joue un son saturé dans le micro par défaut.
#[test]
#[ignore = "ouvre le micro de la machine, où un son saturé doit être joué"]
fn the_microphone_can_be_tried_before_connecting() {
    let dir = std::env::temp_dir().join(format!("riftcom-essai-micro-{}", std::process::id()));
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::start(EngineConfig { config_dir: dir.clone(), audio: true }, move |_, e| {
        if let UiEvent::Mic(m) = e {
            let _ = tx.lock().unwrap().send(m);
        }
    });
    let hear = |what: &str, cond: &dyn Fn(&riftcom_app::MicDto) -> bool| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) {
            if rx.recv_timeout(Duration::from_secs(1)).is_ok_and(|m| cond(&m)) {
                return;
            }
        }
        panic!("{what}");
    };
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "fermé tant qu'on ne demande rien");
    engine.start_mic_test(None, 100, false).unwrap();
    hear("niveau", &|m| m.level > 0.5);
    hear("saturation", &|m| m.clipping);
    engine.preview_mic_gain(0);
    hear("le niveau réglé agit tout de suite", &|m| m.level < 0.01);
    assert!(engine.start_mic_test(Some("aucun micro de ce nom".into()), 100, false).unwrap_err().starts_with("Micro indisponible : "));
    engine.start_mic_test(None, 100, false).unwrap();
    engine.stop_mic_test();
    while rx.try_recv().is_ok() {}
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "refermé");
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}
