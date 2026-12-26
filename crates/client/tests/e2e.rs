//! Tests de bout en bout sans carte son : vrai serveur, vraies sessions, vrai chiffrement.
//! On simule le callback de sortie audio en tirant le mix du `Playout` toutes les 10 ms.

use std::thread;
use std::time::{Duration, Instant};

use riftcom_client::net::{self, ConnectError};
use riftcom_client::session::Session;
use riftcom_client::state::Event;
use riftcom_protocol::{fingerprint, DenyReason, Identity, ServerIdentity};
use riftcom_server::store::TokenStore;
use riftcom_server::{Config, Server};

const PASSWORD: &str = "secret-de-test";
// Salons par défaut du serveur : 1 Lobby, 2 Général, 3 Jeux (> 4, 5), 6 AFK.
const GENERAL: u32 = 2;
const JEUX: u32 = 3;

/// Démarre un serveur protégé par mot de passe ; renvoie son adresse et sa clé d'identité publique.
fn start_server() -> (String, [u8; 32]) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let id = ServerIdentity::generate();
    let public = id.public();
    let cfg = Config { password: Some(PASSWORD.into()), ..Config::default() };
    let server = rt.block_on(Server::bind("127.0.0.1:0", id, cfg)).unwrap();
    let addr = server.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let _ = rt.block_on(server.run());
    });
    (addr, public)
}

fn trust_all(_: &str, _: &[u8; 32]) -> bool {
    true
}

fn connect(addr: &str, nick: &str, channel: u32) -> Session {
    let conn = net::connect(addr, nick, channel, PASSWORD, &Identity::generate(), "", &mut trust_all).unwrap();
    let s = Session::start(conn, false).unwrap();
    assert!(s.wait_synced(Duration::from_secs(3)), "état initial non reçu");
    s
}

fn wait_event(s: &Session, timeout: Duration, pred: impl Fn(&Event) -> bool) -> Option<Event> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(ev) = s.next_event(Duration::from_millis(50)) {
            if pred(&ev) {
                return Some(ev);
            }
        }
    }
    None
}

fn wait_until(timeout: Duration, f: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if f() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

fn zero_crossing_freq(samples: &[f32], rate: f32) -> f32 {
    let crossings = samples.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    crossings as f32 * rate / samples.len() as f32
}

#[test]
fn a_tone_travels_from_one_client_to_another() {
    let (addr, _) = start_server();
    let listener = connect(&addr, "listener", GENERAL);
    let speaker = connect(&addr, "speaker", GENERAL);
    let speaker_id = speaker.id();

    let rate = 44_100u32; // micro simulé à 44,1 kHz : teste aussi le rééchantillonnage
    let talker = thread::spawn(move || {
        let mut tx = speaker.transmitter(rate, 0.01, false).unwrap();
        let chunk = (rate / 50) as usize; // 20 ms
        let start = Instant::now();
        for n in 0..75u64 {
            let pcm: Vec<f32> = (0..chunk)
                .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * (n * chunk as u64 + i as u64) as f32 / rate as f32).sin())
                .collect();
            tx.feed(&pcm);
            thread::sleep((start + Duration::from_millis(20 * (n + 1))).saturating_duration_since(Instant::now()));
        }
        (tx.packets_sent, speaker)
    });

    let playout = listener.playout();
    let mut heard = Vec::new();
    let mut saw_speaking = false;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(2200) {
        thread::sleep(Duration::from_millis(10));
        let mut chunk = vec![0f32; 480];
        playout.lock().unwrap().mix(&mut chunk);
        heard.extend(chunk);
        saw_speaking |= listener.speaking().contains(&speaker_id);
    }
    let (sent, _speaker) = talker.join().unwrap();

    assert!(sent >= 70, "paquets émis : {sent}");
    assert!(saw_speaking, "l'indicateur « en train de parler » doit s'allumer pour le locuteur");
    let loud: Vec<f32> = heard.iter().copied().skip_while(|v| v.abs() < 0.05).collect();
    assert!(loud.len() > 48_000, "trop peu de son reçu : {} échantillons", loud.len());
    let body = &loud[4_800..loud.len().min(4_800 + 48_000)];
    let rms = (body.iter().map(|x| x * x).sum::<f32>() / body.len() as f32).sqrt();
    assert!((rms - 0.21).abs() < 0.06, "RMS {rms}");
    let f = zero_crossing_freq(body, 48_000.0);
    assert!((f - 440.0).abs() < 15.0, "fréquence {f} Hz");
}

#[test]
fn other_channel_hears_nothing() {
    let (addr, _) = start_server();
    let listener = connect(&addr, "listener", JEUX);
    let speaker = connect(&addr, "speaker", GENERAL);
    let mut tx = speaker.transmitter(48_000, 0.0, false).unwrap();
    for _ in 0..20 {
        tx.feed(&vec![0.3; 960]);
        thread::sleep(Duration::from_millis(20));
    }
    thread::sleep(Duration::from_millis(200));
    assert_eq!(listener.playout().lock().unwrap().active_streams(), 0);
}

#[test]
fn users_see_each_other_and_chat() {
    let (addr, _) = start_server();
    let alice = connect(&addr, "alice", GENERAL);
    let bob = connect(&addr, "bob", GENERAL);
    let carol = connect(&addr, "carol", JEUX);

    // Chacun connaît les salons et tous les utilisateurs (même dans d'autres salons).
    assert!(wait_until(Duration::from_secs(2), || alice.snapshot().users.len() == 3));
    let st = alice.snapshot();
    assert_eq!(st.channels.len(), 6);
    assert_eq!(st.me, alice.id());
    assert_eq!(st.current_channel(), Some(GENERAL));
    assert_eq!(st.nick_of(carol.id()), "carol");
    assert!(st.render_tree(&Default::default()).contains("alice"));

    alice.say("salut Bob");
    let ev = wait_event(&bob, Duration::from_secs(2), |e| matches!(e, Event::Chat(_))).expect("Bob reçoit le message");
    match ev {
        Event::Chat(m) => assert_eq!((m.nick.as_str(), m.text.as_str(), m.channel), ("alice", "salut Bob", GENERAL)),
        _ => unreachable!(),
    }
    // Carol, dans un autre salon, ne le reçoit pas.
    assert!(wait_event(&carol, Duration::from_millis(600), |e| matches!(e, Event::Chat(_))).is_none());
}

#[test]
fn moving_and_state_changes_are_seen_by_everyone() {
    let (addr, _) = start_server();
    let alice = connect(&addr, "alice", GENERAL);
    let bob = connect(&addr, "bob", GENERAL);

    bob.join_channel(JEUX);
    let ev = wait_event(&alice, Duration::from_secs(2), |e| matches!(e, Event::UserMoved { .. })).unwrap();
    assert_eq!(ev, Event::UserMoved { session: bob.id(), nick: "bob".into(), channel: JEUX });
    assert!(wait_until(Duration::from_secs(1), || bob.snapshot().current_channel() == Some(JEUX)));

    bob.join_channel(9999); // salon inexistant
    let ev = wait_event(&bob, Duration::from_secs(2), |e| matches!(e, Event::Notice(_))).unwrap();
    assert!(matches!(ev, Event::Notice(t) if t.contains("existe")));
}

#[test]
fn mute_deafen_and_restore() {
    let (addr, _) = start_server();
    let alice = connect(&addr, "alice", GENERAL);
    let bob = connect(&addr, "bob", GENERAL);

    // Micro coupé : l'émetteur n'envoie plus rien, et Bob le voit.
    let mut tx = alice.transmitter(48_000, 0.0, false).unwrap();
    alice.set_muted(true);
    let ev = wait_event(&bob, Duration::from_secs(2), |e| matches!(e, Event::UserState { .. })).unwrap();
    assert_eq!(ev, Event::UserState { session: alice.id(), nick: "alice".into(), muted: true, deafened: false });
    tx.feed(&vec![0.3; 960 * 5]);
    assert_eq!(tx.packets_sent, 0);

    // Se rendre sourd, puis revenir : le micro retrouve son état d'avant (ici : coupé).
    alice.set_deafened(true);
    alice.set_deafened(false);
    assert!(alice.is_muted() && !alice.is_deafened());
    alice.set_muted(false);
    assert!(wait_event(&bob, Duration::from_secs(2), |e| matches!(e, Event::UserState { muted: false, deafened: false, .. })).is_some());
    tx.feed(&vec![0.3; 960 * 2]);
    assert!(tx.packets_sent >= 1, "le micro rétabli doit de nouveau émettre");
}

#[test]
fn leaving_is_announced() {
    let (addr, _) = start_server();
    let alice = connect(&addr, "alice", GENERAL);
    let bob = connect(&addr, "bob", GENERAL);
    let bob_id = bob.id();
    bob.shutdown();
    let ev = wait_event(&alice, Duration::from_secs(2), |e| matches!(e, Event::UserLeft { .. })).unwrap();
    assert_eq!(ev, Event::UserLeft { session: bob_id, nick: "bob".into() });
    assert!(wait_until(Duration::from_secs(1), || !alice.snapshot().users.contains_key(&bob_id)));
}

// ------------------------------------------------------------------ connexion

#[test]
fn wrong_password_is_reported_clearly() {
    let (addr, _) = start_server();
    match net::connect(&addr, "x", 0, "pas-le-bon", &Identity::generate(), "", &mut trust_all) {
        Err(ConnectError::Denied(DenyReason::BadPassword)) => {}
        other => panic!("attendu : mot de passe refusé, obtenu {:?}", other.err()),
    }
}

#[test]
fn untrusted_server_gets_nothing_sent() {
    let (addr, public) = start_server();
    let mut seen = None;
    let res = net::connect(&addr, "x", 0, PASSWORD, &Identity::generate(), "", &mut |_, key| {
        seen = Some(*key);
        false
    });
    assert!(matches!(res, Err(ConnectError::Untrusted)));
    assert_eq!(seen, Some(public));
}

#[test]
fn pinned_fingerprint_is_checked_against_the_real_key() {
    let (addr, public) = start_server();
    let expected = fingerprint(&public);
    assert!(net::connect(&addr, "x", 0, PASSWORD, &Identity::generate(), "", &mut |_, key| fingerprint(key) == expected).is_ok());
    let (addr2, _) = start_server();
    let bad = net::connect(&addr2, "x", 0, PASSWORD, &Identity::generate(), "", &mut |_, key| fingerprint(key) == expected);
    assert!(matches!(bad, Err(ConnectError::Untrusted)));
}

#[test]
fn server_that_is_down_times_out() {
    let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = sock.local_addr().unwrap().to_string();
    let res = net::connect(&addr, "x", 0, PASSWORD, &Identity::generate(), "", &mut trust_all);
    assert!(matches!(res, Err(ConnectError::Timeout(_)) | Err(ConnectError::Io(_))));
}

// ------------------------------------------------------------------ identités et rôles

/// Serveur avec registre sur disque : permet de créer des clés de privilège comme `riftcom-server token`.
fn start_server_with_registry() -> (String, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("riftcom-client-e2e-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tokens = dir.join("tokens.json");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cfg = Config {
        password: Some(PASSWORD.into()),
        identities_path: Some(dir.join("identities.json")),
        tokens_path: Some(tokens.clone()),
        ..Config::default()
    };
    let server = rt.block_on(Server::bind("127.0.0.1:0", ServerIdentity::generate(), cfg)).unwrap();
    let addr = server.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let _ = rt.block_on(server.run());
    });
    (addr, tokens)
}

fn connect_with(addr: &str, nick: &str, id: &Identity, token: &str) -> Session {
    let conn = net::connect(addr, nick, 0, PASSWORD, id, token, &mut trust_all).unwrap();
    let s = Session::start(conn, false).unwrap();
    assert!(s.wait_synced(Duration::from_secs(3)), "état initial non reçu");
    s
}

#[test]
fn roles_kick_rename_and_ban_work_through_the_session_api() {
    let (addr, tokens) = start_server_with_registry();
    let token = TokenStore::load(&tokens).unwrap().create("admin").unwrap();
    let admin = connect_with(&addr, "root", &Identity::from_bytes([1; 32]), &token);
    assert!(wait_until(Duration::from_secs(2), || admin.snapshot().can("kick") && admin.snapshot().can("manage_groups")));
    assert_eq!(admin.snapshot().my_groups, vec!["admin".to_string()]);
    assert!(admin.snapshot().groups.contains_key("commissaire"), "les rôles du serveur sont connus");

    let bob = connect_with(&addr, "bob", &Identity::generate(), "");
    let carol_id = Identity::from_bytes([3; 32]);
    let carol = connect_with(&addr, "carol", &carol_id, "");
    assert!(!bob.snapshot().can("kick"));
    assert!(wait_until(Duration::from_secs(2), || admin.snapshot().users.len() == 3));

    // Rôle donné en direct : Carol devient commissaire et le sait tout de suite.
    admin.set_group(carol.id(), "commissaire", true);
    assert!(wait_until(Duration::from_secs(2), || carol.snapshot().can("kick") && carol.snapshot().my_priority() == 60));
    assert!(wait_until(Duration::from_secs(2), || bob.snapshot().users[&carol.id()].groups == vec!["commissaire".to_string()]));

    // Renommage imposé, vu par tous.
    admin.rename_user(bob.id(), "Pilote 7");
    let ev = wait_event(&bob, Duration::from_secs(2), |e| matches!(e, Event::UserRenamed { .. })).expect("Bob est renommé");
    assert_eq!(ev, Event::UserRenamed { session: bob.id(), old: "bob".into(), nick: "Pilote 7".into() });
    assert!(wait_until(Duration::from_secs(2), || admin.snapshot().nick_of(bob.id()) == "Pilote 7"), "l'administrateur voit aussi le nouveau pseudo");

    // Exclusion puis bannissement (la commissaire n'a pas le droit de bannir).
    carol.ban(bob.id(), "essai");
    assert!(wait_event(&carol, Duration::from_secs(2), |e| matches!(e, Event::Notice(t) if t.contains("permission"))).is_some());
    carol.kick(bob.id(), "Trop de bruit");
    let ev = wait_event(&bob, Duration::from_secs(2), |e| matches!(e, Event::Kicked { .. })).expect("Bob est exclu");
    assert_eq!(ev, Event::Kicked { reason: "Trop de bruit".into(), banned: false });
    admin.ban(carol.id(), "Test de ban");
    let ev = wait_event(&carol, Duration::from_secs(2), |e| matches!(e, Event::Kicked { .. })).expect("Carol est bannie");
    assert!(matches!(ev, Event::Kicked { banned: true, .. }));
    match net::connect(&addr, "carol", 0, PASSWORD, &carol_id, "", &mut trust_all) {
        Err(ConnectError::Denied(DenyReason::Banned)) => {}
        other => panic!("attendu : banni, obtenu {:?}", other.err()),
    }
}

#[test]
fn an_invalid_privilege_key_is_reported_clearly() {
    let (addr, _) = start_server_with_registry();
    match net::connect(&addr, "x", 0, PASSWORD, &Identity::generate(), "OVX-AAAA-BBBB-CCCC-DDDD", &mut trust_all) {
        Err(e @ ConnectError::Denied(DenyReason::BadToken)) => assert!(e.to_string().contains("clé de privilège")),
        other => panic!("attendu : clé refusée, obtenu {:?}", other.err()),
    }
}

#[test]
fn a_server_listening_on_ipv6_only_is_still_reached_through_localhost() {
    use std::net::ToSocketAddrs;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cfg = Config { password: Some(PASSWORD.into()), ..Config::default() };
    let Ok(server) = rt.block_on(Server::bind("[::1]:0", ServerIdentity::generate(), cfg)) else {
        return; // pas d'IPv6 sur cette machine : rien à vérifier
    };
    let port = server.local_addr().unwrap().port();
    if !("localhost", port).to_socket_addrs().map(|mut a| a.any(|x| x.is_ipv6())).unwrap_or(false) {
        return; // « localhost » ne désigne que l'IPv4 ici
    }
    thread::spawn(move || {
        let _ = rt.block_on(server.run());
    });
    // Le nom a une adresse IPv4 (sans serveur) puis une IPv6 (le serveur) : les deux sont essayées.
    let conn = net::connect(&format!("localhost:{port}"), "v6", 0, PASSWORD, &Identity::generate(), "", &mut trust_all).expect("connexion via ::1");
    assert!(conn.session > 0);
}

#[test]
fn a_server_of_another_version_is_reported_clearly() {
    use riftcom_protocol::frame;
    // Faux serveur : répond à tout ClientHello par l'avis de version (ici : un serveur plus récent que le client).
    let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = sock.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok((_, from)) = sock.recv_from(&mut buf) {
            let mut notice = frame::encode_version_notice();
            notice[2] = frame::VERSION + 1;
            let _ = sock.send_to(&notice, from);
        }
    });
    let err = net::connect(&addr, "alice", 0, "", &Identity::generate(), "", &mut trust_all).err().expect("doit échouer");
    match err {
        ConnectError::VersionMismatch { server, client } => {
            assert_eq!((server, client), (frame::VERSION + 1, frame::VERSION));
        }
        e => panic!("mauvaise erreur : {e}"),
    }
    let msg = ConnectError::VersionMismatch { server: 2, client: 3 }.to_string();
    assert!(msg.contains("trop ancien"), "{msg}");
    let msg = ConnectError::VersionMismatch { server: 4, client: 3 }.to_string();
    assert!(msg.contains("plus récent"), "{msg}");
}
