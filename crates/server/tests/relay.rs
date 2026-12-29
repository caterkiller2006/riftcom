use std::collections::VecDeque;
use std::path::PathBuf;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riftcom_protocol::frame::{self, Kind};
use riftcom_protocol::reliable::{ReliableRx, ReliableTx};
use riftcom_protocol::{Channel, ClientHandshake, Control, DenyReason, Identity, Message, Secret, ServerIdentity};
use riftcom_server::channels::{default_channels, ChannelSpec};
use riftcom_server::store::TokenStore;
use riftcom_server::{Config, Server};
use tokio::net::UdpSocket;
use tokio::time::timeout;

// Salons par défaut : 1 Lobby (arrivée), 2 Général, 3 Jeux (> 4 Équipe A, 5 Équipe B), 6 AFK.
fn setch(channel: u32) -> Control {
    Control::SetChannel { channel, password: Secret(String::new()) }
}

fn setch_pw(channel: u32, password: &str) -> Control {
    Control::SetChannel { channel, password: Secret(password.into()) }
}

const LOBBY: u32 = 1;
const GENERAL: u32 = 2;
const JEUX: u32 = 3;
const AFK: u32 = 6;

struct Started {
    addr: SocketAddr,
    server_pub: [u8; 32],
    connected: Arc<AtomicUsize>,
    /// Fichiers du registre (identités, clés de privilège) de ce serveur.
    identities: PathBuf,
    tokens: PathBuf,
}

fn temp_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("riftcom-relay-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

async fn start_with(cfg: Config) -> Started {
    start_with_identity(cfg, ServerIdentity::generate()).await
}

/// Démarre un serveur ; sans chemins fournis, le registre est écrit dans un dossier temporaire propre au test.
async fn start_with_identity(mut cfg: Config, id: ServerIdentity) -> Started {
    let dir = temp_dir("srv");
    let identities = cfg.identities_path.clone().unwrap_or_else(|| dir.join("identities.json"));
    let tokens = cfg.tokens_path.clone().unwrap_or_else(|| dir.join("tokens.json"));
    cfg.identities_path = Some(identities.clone());
    cfg.tokens_path = Some(tokens.clone());
    let server_pub = id.public();
    let server = Server::bind("127.0.0.1:0", id, cfg).await.unwrap();
    let addr = server.local_addr().unwrap();
    let connected = server.connected_counter();
    tokio::spawn(server.run());
    Started { addr, server_pub, connected, identities, tokens }
}

/// Crée une clé de privilège pour ce serveur (comme `riftcom-server token <groupe>`).
fn mint_token(srv: &Started, group: &str) -> String {
    TokenStore::load(&srv.tokens).unwrap().create(group).unwrap()
}

fn with_password(p: &str) -> Config {
    Config { password: Some(p.into()), ..Config::default() }
}

async fn recv_raw(sock: &UdpSocket) -> Option<Vec<u8>> {
    let mut buf = [0u8; 2048];
    let n = timeout(Duration::from_millis(300), sock.recv(&mut buf)).await.ok()?.ok()?;
    Some(buf[..n].to_vec())
}

struct Client {
    sock: UdpSocket,
    chan: Channel,
    session: u32,
    tx: ReliableTx,
    rx: ReliableRx,
    inbox: VecDeque<Control>,
    snapshot: Vec<Control>,
}

enum JoinResult {
    Ok(Box<Client>),
    Denied(DenyReason),
    NoServerHello,
    NoAnswer,
}

async fn try_join(srv: &Started, nick: &str, channel: u32, password: &str) -> JoinResult {
    try_join_with(srv, &Identity::generate(), nick, channel, password, "").await
}

async fn try_join_with(srv: &Started, id: &Identity, nick: &str, channel: u32, password: &str, token: &str) -> JoinResult {
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let hs = ClientHandshake::new();
    sock.send(&hs.hello()).await.unwrap();
    let Some(reply) = recv_raw(&sock).await else { return JoinResult::NoServerHello };
    let info = hs.finish(&reply).expect("ServerHello valide");
    assert_eq!(info.static_pub, srv.server_pub, "le serveur doit présenter sa clé d'identité");
    let chan = Channel::client(&info.keys, info.session);
    let join = signed_join(id, &chan, nick, channel, password, token);
    sock.send(&chan.sealer.seal(&join)).await.unwrap();
    let Some(raw) = recv_raw(&sock).await else { return JoinResult::NoAnswer };
    match chan.opener.open(&raw) {
        Ok(Message::JoinAck { session }) => JoinResult::Ok(Box::new(Client {
            sock,
            chan,
            session,
            tx: ReliableTx::new(),
            rx: ReliableRx::new(),
            inbox: VecDeque::new(),
            snapshot: Vec::new(),
        })),
        Ok(Message::Denied { reason }) => JoinResult::Denied(reason),
        other => panic!("réponse inattendue : {other:?}"),
    }
}

fn signed_join(id: &Identity, chan: &Channel, nick: &str, channel: u32, password: &str, token: &str) -> Message {
    Message::Join {
        nick: nick.into(),
        channel,
        password: Secret(password.into()),
        identity: id.public(),
        signature: id.sign_join(&chan.transcript),
        token: Secret(token.into()),
    }
}

/// Se connecte avec le bon mot de passe et lit l'état initial jusqu'à `Synced`.
async fn join(srv: &Started, nick: &str, channel: u32) -> Client {
    join_as(srv, &Identity::generate(), nick, channel, "").await
}

/// Comme `join`, avec une identité donnée (pour se reconnecter « en tant que la même personne ») et une clé de privilège.
async fn join_as(srv: &Started, id: &Identity, nick: &str, channel: u32, token: &str) -> Client {
    let mut c = match try_join_with(srv, id, nick, channel, "pw", token).await {
        JoinResult::Ok(c) => *c,
        JoinResult::Denied(r) => panic!("connexion refusée : {r:?}"),
        JoinResult::NoServerHello => panic!("pas de ServerHello"),
        JoinResult::NoAnswer => panic!("pas de réponse"),
    };
    loop {
        let ctl = c.next_ctl().await.expect("état initial incomplet");
        let done = matches!(ctl, Control::Synced { .. });
        c.snapshot.push(ctl);
        if done {
            return c;
        }
    }
}

impl Client {
    async fn send(&self, m: &Message) {
        self.sock.send(&self.chan.sealer.seal(m)).await.unwrap();
    }

    async fn send_ctl(&mut self, c: Control) {
        self.tx.push(c.encode());
        for (seq, body) in self.tx.due(std::time::Instant::now()) {
            self.send(&Message::Reliable { seq, body }).await;
        }
    }

    /// Envoie de nombreux messages fiables (plus que la fenêtre d'émission) en traitant les accusés au fil de l'eau.
    async fn send_ctl_burst(&mut self, list: Vec<Control>) {
        for c in list {
            self.tx.push(c.encode());
        }
        for _ in 0..400 {
            for (seq, body) in self.tx.due(std::time::Instant::now()) {
                self.send(&Message::Reliable { seq, body }).await;
            }
            if self.tx.in_flight() == 0 {
                return;
            }
            if let Some(raw) = recv_raw(&self.sock).await {
                match self.chan.opener.open(&raw) {
                    Ok(Message::Ack { next }) => self.tx.on_ack(next),
                    Ok(Message::Reliable { seq, body }) => self.absorb(seq, body).await,
                    _ => {}
                }
            }
        }
        panic!("envoi en rafale jamais acquitté");
    }

    async fn say(&mut self, text: &str) {
        self.send_ctl(Control::Say { text: text.into() }).await;
    }

    async fn voice(&self, seq: u32, data: &[u8]) {
        // On ment volontairement sur `speaker` : le serveur doit le corriger.
        self.send(&Message::Voice { speaker: 9999, seq, payload: data.to_vec() }).await;
    }

    /// Prochain message NON fiable ; les messages de contrôle reçus entre-temps sont acquittés et rangés.
    async fn recv(&mut self) -> Option<Message> {
        loop {
            let raw = recv_raw(&self.sock).await?;
            match self.chan.opener.open(&raw) {
                Ok(Message::Reliable { seq, body }) => self.absorb(seq, body).await,
                Ok(Message::Ack { .. }) => {}
                Ok(m) => return Some(m),
                Err(_) => {}
            }
        }
    }

    async fn absorb(&mut self, seq: u32, body: Vec<u8>) {
        for b in self.rx.on_packet(seq, body) {
            self.inbox.push_back(Control::decode(&b).expect("contrôle valide"));
        }
        let next = self.rx.ack_next();
        self.send(&Message::Ack { next }).await;
    }

    /// Prochain message de contrôle (la voix reçue entre-temps est ignorée).
    async fn next_ctl(&mut self) -> Option<Control> {
        loop {
            if let Some(c) = self.inbox.pop_front() {
                return Some(c);
            }
            let raw = recv_raw(&self.sock).await?;
            if let Ok(Message::Reliable { seq, body }) = self.chan.opener.open(&raw) {
                self.absorb(seq, body).await;
            }
        }
    }

    /// Attend un contrôle qui vérifie `pred`, en laissant passer les autres.
    async fn expect_ctl(&mut self, pred: impl Fn(&Control) -> bool) -> Option<Control> {
        while let Some(c) = self.next_ctl().await {
            if pred(&c) {
                return Some(c);
            }
        }
        None
    }

    /// Vrai si, pendant un instant, aucun contrôle satisfaisant `pred` n'arrive.
    async fn no_ctl(&mut self, pred: impl Fn(&Control) -> bool) -> bool {
        self.expect_ctl(pred).await.is_none()
    }
}

// ------------------------------------------------------------------ voix

#[tokio::test]
async fn voice_is_relayed_within_channel_only() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;
    let mut c = join(&srv, "carol", JEUX).await;
    assert_ne!(a.session, b.session);

    a.voice(7, b"opus-frame").await;

    assert_eq!(b.recv().await, Some(Message::Voice { speaker: a.session, seq: 7, payload: b"opus-frame".to_vec() }));
    assert_eq!(c.recv().await, None);
    assert_eq!(a.recv().await, None);
}

#[tokio::test]
async fn muted_users_cannot_speak_and_deafened_users_do_not_hear() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;

    // Alice se coupe le micro : sa voix n'est plus relayée, même avec un client qui continue d'émettre.
    a.send_ctl(Control::SetState { muted: true, deafened: false }).await;
    let st = b.expect_ctl(|c| matches!(c, Control::UserState { .. })).await.unwrap();
    assert_eq!(st, Control::UserState { session: a.session, muted: true, deafened: false });
    a.voice(1, b"x").await;
    assert_eq!(b.recv().await, None);

    // Bob se rend sourd : cela coupe aussi son micro, et il ne reçoit plus rien.
    a.send_ctl(Control::SetState { muted: false, deafened: false }).await;
    b.send_ctl(Control::SetState { muted: false, deafened: true }).await;
    let st = a.expect_ctl(|c| matches!(c, Control::UserState { session, .. } if *session == b.session)).await.unwrap();
    assert_eq!(st, Control::UserState { session: b.session, muted: true, deafened: true });
    a.voice(2, b"y").await;
    assert_eq!(b.recv().await, None);
}

// ------------------------------------------------------------------ authentification (inchangé)

#[tokio::test]
async fn the_connected_counter_follows_arrivals_and_departures_but_ignores_refusals() {
    let srv = start_with(Config { client_timeout: Duration::from_secs(2), ..with_password("secret") }).await;
    let reaches = |n: usize| {
        let c = srv.connected.clone();
        async move {
            timeout(Duration::from_secs(6), async {
                while c.load(Ordering::Relaxed) != n {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .is_ok()
        }
    };
    assert_eq!(srv.connected.load(Ordering::Relaxed), 0);
    assert!(matches!(try_join(&srv, "intrus", LOBBY, "faux").await, JoinResult::Denied(_)));
    assert!(matches!(try_join(&srv, "alice", LOBBY, "secret").await, JoinResult::Ok(_)));
    assert!(matches!(try_join(&srv, "bob", LOBBY, "secret").await, JoinResult::Ok(_)));
    assert!(reaches(2).await, "deux personnes connectées, le refus ne compte pas");
    assert!(reaches(0).await, "plus de nouvelles des clients : ils ne comptent plus");
}

#[tokio::test]
async fn wrong_password_is_denied_and_right_one_accepted() {
    let srv = start_with(with_password("pw")).await;
    assert!(matches!(try_join(&srv, "mallory", 0, "mauvais").await, JoinResult::Denied(DenyReason::BadPassword)));
    assert!(matches!(try_join(&srv, "mallory", 0, "").await, JoinResult::Denied(DenyReason::BadPassword)));
    assert!(matches!(try_join(&srv, "alice", 0, "pw").await, JoinResult::Ok(_)));
}

#[tokio::test]
async fn open_server_accepts_any_password() {
    let srv = start_with(Config::default()).await;
    assert!(matches!(try_join(&srv, "alice", 0, "").await, JoinResult::Ok(_)));
}

#[tokio::test]
async fn denied_client_cannot_use_its_session() {
    let srv = start_with(with_password("pw")).await;
    let mut b = join(&srv, "bob", GENERAL).await;

    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let hs = ClientHandshake::new();
    sock.send(&hs.hello()).await.unwrap();
    let info = hs.finish(&recv_raw(&sock).await.unwrap()).unwrap();
    let chan = Channel::client(&info.keys, info.session);
    let join = signed_join(&Identity::generate(), &chan, "mal", GENERAL, "nope", "");
    sock.send(&chan.sealer.seal(&join)).await.unwrap();
    assert!(matches!(chan.opener.open(&recv_raw(&sock).await.unwrap()), Ok(Message::Denied { .. })));
    sock.send(&chan.sealer.seal(&Message::Voice { speaker: 0, seq: 1, payload: vec![1] })).await.unwrap();
    sock.send(&chan.sealer.seal(&Message::Reliable { seq: 0, body: Control::Say { text: "spam".into() }.encode() })).await.unwrap();
    assert_eq!(b.recv().await, None);
    assert!(b.no_ctl(|c| matches!(c, Control::Chat { .. })).await);
}

#[tokio::test]
async fn unauthenticated_pending_session_cannot_send_voice_or_chat() {
    let srv = start_with(with_password("pw")).await;
    let mut b = join(&srv, "bob", GENERAL).await;
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let hs = ClientHandshake::new();
    sock.send(&hs.hello()).await.unwrap();
    let info = hs.finish(&recv_raw(&sock).await.unwrap()).unwrap();
    let chan = Channel::client(&info.keys, info.session);
    sock.send(&chan.sealer.seal(&Message::Voice { speaker: 0, seq: 1, payload: vec![1] })).await.unwrap();
    sock.send(&chan.sealer.seal(&Message::Reliable { seq: 0, body: Control::Say { text: "spam".into() }.encode() })).await.unwrap();
    assert_eq!(b.recv().await, None);
    assert!(b.no_ctl(|c| matches!(c, Control::Chat { .. })).await);
    assert!(recv_raw(&sock).await.is_none(), "aucun accusé ni réponse pour une session non authentifiée");
}

#[tokio::test]
async fn forged_replayed_and_foreign_packets_are_ignored() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;

    let mut forged = a.chan.sealer.seal(&Message::Voice { speaker: 0, seq: 1, payload: vec![1] });
    let last = forged.len() - 1;
    forged[last] ^= 1;
    a.sock.send(&forged).await.unwrap();
    assert_eq!(b.recv().await, None);

    let genuine = a.chan.sealer.seal(&Message::Voice { speaker: 0, seq: 2, payload: vec![2] });
    a.sock.send(&genuine).await.unwrap();
    assert!(matches!(b.recv().await, Some(Message::Voice { seq: 2, .. })));
    a.sock.send(&genuine).await.unwrap();
    let attacker = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    attacker.send_to(&genuine, srv.addr).await.unwrap();
    assert_eq!(b.recv().await, None);

    let other = Channel::client(&riftcom_protocol::SessionKeys { c2s: [9; 32], s2c: [8; 32], transcript: [0; 32] }, a.session);
    attacker.send_to(&other.sealer.seal(&Message::Voice { speaker: 0, seq: 3, payload: vec![3] }), srv.addr).await.unwrap();
    assert_eq!(b.recv().await, None);
    let _ = &mut a;
}

#[tokio::test]
async fn client_can_roam_to_a_new_address() {
    let srv = start_with(with_password("pw")).await;
    let a = join(&srv, "alice", GENERAL).await;
    let b = join(&srv, "bob", GENERAL).await;
    let roam = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    roam.connect(srv.addr).await.unwrap();
    roam.send(&a.chan.sealer.seal(&Message::Ping { nonce: 1 })).await.unwrap();
    let raw = recv_raw(&roam).await.expect("Pong à la nouvelle adresse");
    assert_eq!(a.chan.opener.open(&raw), Ok(Message::Pong { nonce: 1 }));
    b.voice(1, b"x").await;
    loop {
        let raw = recv_raw(&roam).await.expect("voix à la nouvelle adresse");
        if matches!(a.chan.opener.open(&raw), Ok(Message::Voice { .. })) {
            break;
        }
    }
}

#[tokio::test]
async fn hello_must_be_padded() {
    let srv = start_with(Config::default()).await;
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let hello = ClientHandshake::new().hello();
    sock.send(&hello[..100]).await.unwrap();
    assert_eq!(recv_raw(&sock).await, None);
    sock.send(&hello).await.unwrap();
    let reply = recv_raw(&sock).await.unwrap();
    assert!(reply.len() < hello.len());
    assert_eq!(frame::kind(&reply), Ok(Kind::ServerHello));
}

#[tokio::test]
async fn a_client_of_another_protocol_version_gets_a_small_notice() {
    let srv = start_with(Config::default()).await;
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let mut hello = ClientHandshake::new().hello();
    hello[2] = frame::VERSION.wrapping_add(1); // un client plus récent que le serveur
    sock.send(&hello).await.unwrap();
    let reply = recv_raw(&sock).await.expect("le serveur doit répondre à une version étrangère");
    assert!(reply.len() < hello.len(), "jamais d'amplification");
    assert_eq!(frame::parse_version_notice(&reply), Some(frame::VERSION));
    // Une requête trop courte reste ignorée en silence, même avec une mauvaise version.
    sock.send(&hello[..100]).await.unwrap();
    assert_eq!(recv_raw(&sock).await, None);
}

#[tokio::test]
async fn too_many_bad_passwords_get_the_address_blocked() {
    let srv = start_with(with_password("pw")).await;
    for _ in 0..5 {
        assert!(matches!(try_join(&srv, "mal", 0, "x").await, JoinResult::Denied(_)));
    }
    assert!(matches!(try_join(&srv, "alice", 0, "pw").await, JoinResult::NoServerHello));
}

// ------------------------------------------------------------------ salons et utilisateurs

#[tokio::test]
async fn newcomer_gets_the_full_state_and_others_are_told() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    // Alice voit les 6 salons par défaut, elle-même, puis Synced.
    let n_channels = a.snapshot.iter().filter(|c| matches!(c, Control::ChannelAdded(_))).count();
    assert_eq!(n_channels, default_channels().len());
    assert!(a.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == a.session && u.nick == "alice" && u.channel == GENERAL)));
    assert!(matches!(a.snapshot.last(), Some(Control::Synced { session }) if *session == a.session));

    let b = join(&srv, "bob", JEUX).await;
    // Bob voit Alice ET lui-même.
    let users: Vec<_> = b.snapshot.iter().filter_map(|c| if let Control::UserJoined(u) = c { Some((u.nick.clone(), u.channel)) } else { None }).collect();
    assert!(users.contains(&("alice".into(), GENERAL)) && users.contains(&("bob".into(), JEUX)));
    // Alice est prévenue de l'arrivée de Bob.
    let joined = a.expect_ctl(|c| matches!(c, Control::UserJoined(u) if u.nick == "bob")).await.unwrap();
    assert!(matches!(joined, Control::UserJoined(u) if u.session == b.session && u.channel == JEUX));
}

#[tokio::test]
async fn unknown_or_full_requested_channel_falls_back_to_the_default() {
    let mut chans = default_channels();
    chans.push(ChannelSpec { id: 7, parent: None, max_users: 1, bitrate_kbps: 64, name: "Duo".into(), password: None, allowed_groups: vec![] });
    let srv = start_with(Config { channels: chans, ..with_password("pw") }).await;

    let a = join(&srv, "alice", 999).await; // salon inconnu
    assert!(a.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == a.session && u.channel == LOBBY)));

    let b = join(&srv, "bob", 7).await; // salon à une place : Bob la prend
    assert!(b.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == b.session && u.channel == 7)));
    let c = join(&srv, "carol", 7).await; // plein : retombe sur le salon d'arrivée
    assert!(c.snapshot.iter().any(|x| matches!(x, Control::UserJoined(u) if u.session == c.session && u.channel == LOBBY)));
}

#[tokio::test]
async fn moving_changes_who_hears_you_and_is_broadcast() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;
    let mut c = join(&srv, "carol", JEUX).await;

    let a_session = a.session;
    a.send_ctl(setch(JEUX)).await;
    for who in [&mut b, &mut c, &mut a] {
        let m = who.expect_ctl(|x| matches!(x, Control::UserMoved { .. })).await.unwrap();
        assert_eq!(m, Control::UserMoved { session: a_session, channel: JEUX });
    }
    a.voice(1, b"z").await;
    assert!(matches!(c.recv().await, Some(Message::Voice { .. })));
    assert_eq!(b.recv().await, None);
}

#[tokio::test]
async fn moving_to_a_full_or_unknown_channel_is_refused_with_a_notice() {
    let mut chans = default_channels();
    chans.push(ChannelSpec { id: 7, parent: None, max_users: 1, bitrate_kbps: 64, name: "Duo".into(), password: None, allowed_groups: vec![] });
    let srv = start_with(Config { channels: chans, ..with_password("pw") }).await;
    let _occupant = join(&srv, "bob", 7).await;
    let mut a = join(&srv, "alice", GENERAL).await;

    a.send_ctl(setch(7)).await;
    let n = a.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
    assert!(matches!(n, Control::Notice { text } if text.contains("plein")));
    a.send_ctl(setch(12345)).await;
    let n = a.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
    assert!(matches!(n, Control::Notice { text } if text.contains("existe")));
    assert!(a.no_ctl(|c| matches!(c, Control::UserMoved { .. })).await);
}

#[tokio::test]
async fn chat_reaches_the_same_channel_only_and_is_validated() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;
    let mut c = join(&srv, "carol", JEUX).await;

    let a_session = a.session;
    a.say("  salut tout le monde  ").await;
    for who in [&mut a, &mut b] {
        let m = who.expect_ctl(|x| matches!(x, Control::Chat { .. })).await.unwrap();
        match m {
            Control::Chat { session, channel, text, at } => {
                assert_eq!((session, channel, text.as_str()), (a_session, GENERAL, "salut tout le monde"));
                assert!(at > 1_700_000_000);
            }
            _ => unreachable!(),
        }
    }
    assert!(c.no_ctl(|x| matches!(x, Control::Chat { .. })).await);

    // Messages vides ou avec caractères de contrôle : ignorés.
    a.say("   ").await;
    a.say("a\u{0007}b").await;
    assert!(b.no_ctl(|x| matches!(x, Control::Chat { .. })).await);
}

#[tokio::test]
async fn chat_is_rate_limited() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    for i in 0..8 {
        a.say(&format!("message {i}")).await;
    }
    let mut chats = 0;
    let mut notices = 0;
    while let Some(c) = a.next_ctl().await {
        match c {
            Control::Chat { .. } => chats += 1,
            Control::Notice { .. } => notices += 1,
            _ => {}
        }
    }
    assert_eq!(chats, 5, "5 messages passent");
    assert_eq!(notices, 3, "les 3 suivants reçoivent un avertissement");
}

#[tokio::test]
async fn leave_and_timeout_are_announced_and_stop_delivery() {
    let srv = start_with(Config { client_timeout: Duration::from_millis(1200), ..with_password("pw") }).await;
    let a = join(&srv, "alice", GENERAL).await;
    let b = join(&srv, "bob", GENERAL).await;
    let mut c = join(&srv, "carol", GENERAL).await;

    b.send(&Message::Leave).await;
    let left = c.expect_ctl(|x| matches!(x, Control::UserLeft { .. })).await.unwrap();
    assert_eq!(left, Control::UserLeft { session: b.session });
    a.voice(1, b"x").await;
    assert!(matches!(c.recv().await, Some(Message::Voice { .. })));

    // Carol reste vivante (elle envoie un Ping) ; Alice se tait : timeout, et Carol en est informée.
    for _ in 0..8 {
        c.send(&Message::Ping { nonce: 1 }).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let left = c.expect_ctl(|x| matches!(x, Control::UserLeft { session } if *session == a.session)).await;
    assert_eq!(left, Some(Control::UserLeft { session: a.session }));
    a.voice(2, b"y").await; // Alice a expiré : ignorée
    while let Some(m) = c.recv().await {
        assert!(!matches!(m, Message::Voice { .. }), "la voix d'un client expiré ne doit pas être relayée");
    }
}

// ------------------------------------------------------------------ fiabilité du flux de contrôle

#[tokio::test]
async fn server_retransmits_control_messages_until_acknowledged() {
    let srv = start_with(with_password("pw")).await;
    // Client « sourd » : il lit les datagrammes sans jamais acquitter.
    let c = match try_join(&srv, "mute-ack", GENERAL, "pw").await {
        JoinResult::Ok(c) => *c,
        _ => panic!("connexion impossible"),
    };
    let mut seen_seq0 = 0;
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(1500) {
        let Some(raw) = recv_raw(&c.sock).await else { continue };
        if let Ok(Message::Reliable { seq: 0, .. }) = c.chan.opener.open(&raw) {
            seen_seq0 += 1;
        }
    }
    assert!(seen_seq0 >= 3, "le message 0 doit être retransmis tant qu'il n'est pas acquitté (vu {seen_seq0} fois)");

    // Après un accusé cumulatif, plus aucune retransmission.
    c.send(&Message::Ack { next: 1000 }).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    while recv_raw(&c.sock).await.is_some() {}
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(1200) {
        if let Some(raw) = recv_raw(&c.sock).await {
            assert!(!matches!(c.chan.opener.open(&raw), Ok(Message::Reliable { .. })), "retransmission après accusé");
        }
    }
}

// ------------------------------------------------------------------ salons protégés par mot de passe

const STAFF: u32 = 8; // protégé, illimité
const COFFRE: u32 = 9; // protégé, une seule place

fn config_with_protected_channels() -> Config {
    let mut chans = default_channels();
    for (id, max_users, name) in [(STAFF, 0, "Staff"), (COFFRE, 1, "Coffre")] {
        chans.push(ChannelSpec { id, parent: None, max_users, bitrate_kbps: 64, name: name.into(), password: Some(Secret("sesame".into())), allowed_groups: vec![] });
    }
    Config { channels: chans, ..with_password("pw") }
}

#[tokio::test]
async fn protected_channel_requires_its_password() {
    let srv = start_with(config_with_protected_channels()).await;
    let mut bob = join(&srv, "bob", LOBBY).await;
    // Alice demande directement le salon protégé à la connexion : elle arrive dans le salon par défaut.
    let mut alice = join(&srv, "alice", STAFF).await;
    assert!(alice.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == alice.session && u.channel == LOBBY)));
    // Le cadenas est annoncé, jamais le mot de passe.
    assert!(alice.snapshot.iter().any(|c| matches!(c, Control::ChannelAdded(ch) if ch.id == STAFF && ch.has_password)));
    assert!(alice.snapshot.iter().any(|c| matches!(c, Control::ChannelAdded(ch) if ch.id == GENERAL && !ch.has_password)));

    // Sans mot de passe, ou avec un mauvais : refusé, personne ne la voit bouger.
    for attempt in [setch(STAFF), setch_pw(STAFF, "faux")] {
        alice.send_ctl(attempt).await;
        let n = alice.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
        assert!(matches!(n, Control::Notice { text } if text.contains("incorrect")));
    }
    assert!(bob.no_ctl(|c| matches!(c, Control::UserMoved { .. })).await);

    // Avec le bon : elle entre, tout le monde le voit, et la voix suit.
    alice.send_ctl(setch_pw(STAFF, "sesame")).await;
    let m = bob.expect_ctl(|c| matches!(c, Control::UserMoved { .. })).await.unwrap();
    assert_eq!(m, Control::UserMoved { session: alice.session, channel: STAFF });
    bob.send_ctl(setch_pw(STAFF, "sesame")).await;
    alice.expect_ctl(|c| matches!(c, Control::UserMoved { session, .. } if *session == bob.session)).await.unwrap();
    bob.voice(1, b"v").await;
    assert!(matches!(alice.recv().await, Some(Message::Voice { .. })));
}

#[tokio::test]
async fn a_protected_channel_does_not_reveal_whether_it_is_full() {
    let srv = start_with(config_with_protected_channels()).await;
    let mut occupant = join(&srv, "occupant", LOBBY).await;
    occupant.send_ctl(setch_pw(COFFRE, "sesame")).await;
    occupant.expect_ctl(|c| matches!(c, Control::UserMoved { .. })).await.unwrap();

    let mut visitor = join(&srv, "visiteur", LOBBY).await;
    // Mauvais mot de passe : « incorrect », pas « plein » (on n'apprend rien sur un salon qu'on n'a pas le droit de voir).
    visitor.send_ctl(setch_pw(COFFRE, "faux")).await;
    let n = visitor.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
    assert!(matches!(n, Control::Notice { text } if text.contains("incorrect")));
    // Bon mot de passe : on apprend alors qu'il est plein.
    visitor.send_ctl(setch_pw(COFFRE, "sesame")).await;
    let n = visitor.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
    assert!(matches!(n, Control::Notice { text } if text.contains("plein")));
}

#[tokio::test]
async fn guessing_channel_passwords_gets_blocked() {
    let srv = start_with(config_with_protected_channels()).await;
    let mut alice = join(&srv, "alice", LOBBY).await;
    for i in 0..5 {
        alice.send_ctl(setch_pw(STAFF, &format!("essai{i}"))).await;
        alice.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
    }
    // Même avec le bon mot de passe, les essais sont suspendus un moment.
    alice.send_ctl(setch_pw(STAFF, "sesame")).await;
    let n = alice.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.unwrap();
    assert!(matches!(n, Control::Notice { text } if text.contains("Trop d'essais")));
}

// ------------------------------------------------------------------ identités, rôles, exclusions

const DIRECTION: u32 = 10; // réservé aux rôles « directeur » et « admin »

fn config_with_roles() -> Config {
    let mut chans = default_channels();
    chans.push(ChannelSpec {
        id: DIRECTION,
        parent: None,
        max_users: 0,
        bitrate_kbps: 64,
        name: "Direction de course".into(),
        password: None,
        allowed_groups: vec!["directeur".into(), "admin".into()],
    });
    Config { channels: chans, ..with_password("pw") }
}

fn id(n: u8) -> Identity {
    Identity::from_bytes([n; 32])
}

async fn expect_notice(c: &mut Client, fragment: &str) {
    let n = c.expect_ctl(|x| matches!(x, Control::Notice { .. })).await.expect("une notice était attendue");
    match n {
        Control::Notice { text } => assert!(text.contains(fragment), "notice « {text} » sans « {fragment} »"),
        _ => unreachable!(),
    }
}

fn kick(session: u32, reason: &str) -> Control {
    Control::Kick { session, reason: reason.into() }
}

#[tokio::test]
async fn a_forged_identity_proof_is_refused() {
    let srv = start_with(with_password("pw")).await;
    let (victim, attacker) = (id(1), id(2));
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let hs = ClientHandshake::new();
    sock.send(&hs.hello()).await.unwrap();
    let info = hs.finish(&recv_raw(&sock).await.unwrap()).unwrap();
    let chan = Channel::client(&info.keys, info.session);
    // L'attaquant se présente avec la clé publique de la victime, mais signe avec la sienne.
    let join = Message::Join {
        nick: "usurpateur".into(),
        channel: GENERAL,
        password: Secret("pw".into()),
        identity: victim.public(),
        signature: attacker.sign_join(&chan.transcript),
        token: Secret(String::new()),
    };
    sock.send(&chan.sealer.seal(&join)).await.unwrap();
    assert_eq!(chan.opener.open(&recv_raw(&sock).await.unwrap()), Ok(Message::Denied { reason: DenyReason::BadIdentity }));
    // Une signature valable pour UNE autre session ne sert à rien ici non plus (rejeu).
    let hs2 = ClientHandshake::new();
    let sock2 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock2.connect(srv.addr).await.unwrap();
    sock2.send(&hs2.hello()).await.unwrap();
    let info2 = hs2.finish(&recv_raw(&sock2).await.unwrap()).unwrap();
    let chan2 = Channel::client(&info2.keys, info2.session);
    let replay = Message::Join {
        nick: "rejeu".into(),
        channel: GENERAL,
        password: Secret("pw".into()),
        identity: victim.public(),
        signature: victim.sign_join(&chan.transcript), // signature de la session précédente
        token: Secret(String::new()),
    };
    sock2.send(&chan2.sealer.seal(&replay)).await.unwrap();
    assert_eq!(chan2.opener.open(&recv_raw(&sock2).await.unwrap()), Ok(Message::Denied { reason: DenyReason::BadIdentity }));
}

#[tokio::test]
async fn a_privilege_key_gives_a_role_once_and_the_role_is_remembered() {
    let srv = start_with(config_with_roles()).await;
    let token = mint_token(&srv, "admin");
    let root = id(1);
    let r = join_as(&srv, &root, "root", GENERAL, &token).await;
    let groups: Vec<_> = r.snapshot.iter().filter_map(|c| if let Control::GroupAdded(g) = c { Some(g.name.clone()) } else { None }).collect();
    assert_eq!(groups, vec!["admin", "directeur", "commissaire", "api"]);
    let you = r.snapshot.iter().find_map(|c| if let Control::YouAre { groups, permissions } = c { Some((groups.clone(), permissions.clone())) } else { None }).unwrap();
    assert_eq!(you.0, vec!["admin".to_string()]);
    assert_eq!(you.1.len(), riftcom_protocol::perm::ALL.len(), "l'administrateur a toutes les permissions");
    assert!(r.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == r.session && u.groups == vec!["admin".to_string()])));
    assert!(r.snapshot.iter().any(|c| matches!(c, Control::ChannelAdded(ch) if ch.id == DIRECTION && ch.restricted)));

    // Usage unique, et une clé inventée est refusée (on n'ouvre pas la porte en silence).
    assert!(matches!(try_join_with(&srv, &id(2), "copieur", GENERAL, "pw", &token).await, JoinResult::Denied(DenyReason::BadToken)));
    assert!(matches!(try_join_with(&srv, &id(3), "devin", GENERAL, "pw", "OVX-AAAA-BBBB-CCCC-DDDD").await, JoinResult::Denied(DenyReason::BadToken)));
    // Le rôle est lié à l'identité : il est retrouvé à la reconnexion, sans clé.
    let again = join_as(&srv, &root, "root", GENERAL, "").await;
    assert!(again.snapshot.iter().any(|c| matches!(c, Control::YouAre { groups, .. } if groups == &vec!["admin".to_string()])));
}

#[tokio::test]
async fn roles_and_bans_survive_a_server_restart() {
    let dir = temp_dir("restart");
    let cfg = || Config { identities_path: Some(dir.join("identities.json")), tokens_path: Some(dir.join("tokens.json")), ..config_with_roles() };
    let srv_id = [9u8; 32];
    let s1 = start_with_identity(cfg(), ServerIdentity::from_bytes(srv_id)).await;
    let (root, victim) = (id(1), id(2));
    let mut r = join_as(&s1, &root, "root", GENERAL, &mint_token(&s1, "admin")).await;
    let v = join_as(&s1, &victim, "victime", GENERAL, "").await;
    r.send_ctl(Control::Ban { session: v.session, reason: "Triche".into() }).await;
    r.expect_ctl(|c| matches!(c, Control::UserLeft { .. })).await.expect("le banni disparaît");

    // « Redémarrage » : un nouveau serveur relit les mêmes fichiers.
    let s2 = start_with_identity(cfg(), ServerIdentity::from_bytes(srv_id)).await;
    let r2 = join_as(&s2, &root, "root", GENERAL, "").await;
    assert!(r2.snapshot.iter().any(|c| matches!(c, Control::YouAre { groups, .. } if groups == &vec!["admin".to_string()])), "rôle conservé");
    assert!(matches!(try_join_with(&s2, &victim, "victime", GENERAL, "pw", "").await, JoinResult::Denied(DenyReason::Banned)), "ban conservé");
}

#[tokio::test]
async fn kick_needs_the_permission_and_a_strictly_higher_role() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut commissaire = join_as(&srv, &id(2), "marcel", GENERAL, &mint_token(&srv, "commissaire")).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let mut carol = join(&srv, "carol", GENERAL).await;

    bob.send_ctl(kick(admin.session, "")).await;
    expect_notice(&mut bob, "permission").await;
    commissaire.send_ctl(kick(admin.session, "")).await;
    expect_notice(&mut commissaire, "supérieur").await;
    commissaire.send_ctl(kick(commissaire.session, "")).await;
    expect_notice(&mut commissaire, "toi-même").await;
    commissaire.send_ctl(Control::Ban { session: carol.session, reason: String::new() }).await;
    expect_notice(&mut commissaire, "permission").await; // le commissaire peut exclure, pas bannir

    // L'administrateur exclut Bob : Bob est prévenu, les autres le voient partir, et sa session ne sert plus à rien.
    admin.send_ctl(kick(bob.session, "  Trop de bruit \u{0007}")).await;
    let k = bob.expect_ctl(|c| matches!(c, Control::Kicked { .. })).await.expect("Bob est prévenu");
    assert_eq!(k, Control::Kicked { reason: "Trop de bruit".into(), banned: false });
    let left = carol.expect_ctl(|c| matches!(c, Control::UserLeft { .. })).await.unwrap();
    assert_eq!(left, Control::UserLeft { session: bob.session });
    expect_notice(&mut admin, "exclu").await;
    bob.say("je parle encore ?").await;
    bob.voice(1, b"x").await;
    assert!(carol.no_ctl(|c| matches!(c, Control::Chat { .. })).await);
    assert_eq!(carol.recv().await, None);

    // Le commissaire peut exclure un membre sans rôle.
    commissaire.send_ctl(kick(carol.session, "")).await;
    assert!(carol.expect_ctl(|c| matches!(c, Control::Kicked { .. })).await.is_some());
}

#[tokio::test]
async fn a_ban_follows_the_identity_not_the_nick_or_the_address() {
    let srv = start_with(config_with_roles()).await;
    let mut director = join_as(&srv, &id(1), "directeur", GENERAL, &mint_token(&srv, "directeur")).await;
    let victim = id(2);
    let mut v = join_as(&srv, &victim, "victime", GENERAL, "").await;
    director.send_ctl(Control::Ban { session: v.session, reason: "Insultes".into() }).await;
    let k = v.expect_ctl(|c| matches!(c, Control::Kicked { .. })).await.unwrap();
    assert_eq!(k, Control::Kicked { reason: "Insultes".into(), banned: true });
    expect_notice(&mut director, "banni").await;

    // Même identité : refusée, quel que soit le pseudo. Autre identité : acceptée.
    for nick in ["victime", "autre pseudo"] {
        assert!(matches!(try_join_with(&srv, &victim, nick, GENERAL, "pw", "").await, JoinResult::Denied(DenyReason::Banned)));
    }
    assert!(matches!(try_join_with(&srv, &id(3), "victime", GENERAL, "pw", "").await, JoinResult::Ok(_)));
}

#[tokio::test]
async fn rename_is_forced_sticks_across_reconnections_and_can_be_released() {
    let srv = start_with(config_with_roles()).await;
    let mut marcel = join_as(&srv, &id(1), "marcel", GENERAL, &mint_token(&srv, "commissaire")).await;
    let bob_id = id(2);
    let mut bob = join_as(&srv, &bob_id, "bob", GENERAL, "").await;
    let mut other = join(&srv, "autre", GENERAL).await;

    // Un membre ne peut renommer personne.
    other.send_ctl(Control::Rename { session: bob.session, nick: "Zorro".into() }).await;
    expect_notice(&mut other, "permission").await;

    let bob_session = bob.session;
    marcel.send_ctl(Control::Rename { session: bob_session, nick: "Pilote 42".into() }).await;
    for who in [&mut marcel, &mut bob, &mut other] {
        let r = who.expect_ctl(|c| matches!(c, Control::UserRenamed { .. })).await.unwrap();
        assert_eq!(r, Control::UserRenamed { session: bob_session, nick: "Pilote 42".into() });
    }
    // Pseudo invalide : refusé.
    marcel.send_ctl(Control::Rename { session: bob.session, nick: "mauvais\u{0007}".into() }).await;
    expect_notice(&mut marcel, "invalide").await;

    // Bob se reconnecte en demandant « bob » : le pseudo imposé reste.
    let bob2 = join_as(&srv, &bob_id, "bob", GENERAL, "").await;
    assert!(bob2.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == bob2.session && u.nick == "Pilote 42")));
    // Pseudo vide : l'imposition est levée, Bob retrouve celui qu'il demande.
    marcel.send_ctl(Control::Rename { session: bob2.session, nick: String::new() }).await;
    let r = marcel.expect_ctl(|c| matches!(c, Control::UserRenamed { session, .. } if *session == bob2.session)).await.unwrap();
    assert_eq!(r, Control::UserRenamed { session: bob2.session, nick: "bob".into() });
}

#[tokio::test]
async fn roles_are_granted_and_removed_live_within_priority_limits() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let set = |s: u32, g: &str, m: bool| Control::SetGroup { session: s, group: g.into(), member: m };

    admin.send_ctl(set(bob.session, "commissaire", true)).await;
    let you = bob.expect_ctl(|c| matches!(c, Control::YouAre { .. })).await.expect("Bob apprend ses nouveaux droits");
    match you {
        Control::YouAre { groups, permissions } => {
            assert_eq!(groups, vec!["commissaire".to_string()]);
            assert!(permissions.contains(&"kick".to_string()) && !permissions.contains(&"manage_groups".to_string()));
        }
        _ => unreachable!(),
    }
    let g = admin.expect_ctl(|c| matches!(c, Control::UserGroups { .. })).await.unwrap();
    assert_eq!(g, Control::UserGroups { session: bob.session, groups: vec!["commissaire".to_string()] });

    // Pas de rôle égal ou supérieur au sien, ni de rôle inconnu ; un commissaire ne gère pas les rôles.
    admin.send_ctl(set(bob.session, "admin", true)).await;
    expect_notice(&mut admin, "inférieurs").await;
    admin.send_ctl(set(bob.session, "fantôme", true)).await;
    expect_notice(&mut admin, "n'existe pas").await;
    bob.send_ctl(set(admin.session, "commissaire", false)).await;
    expect_notice(&mut bob, "permission").await;

    // Retrait : Bob perd ses droits immédiatement.
    admin.send_ctl(set(bob.session, "commissaire", false)).await;
    let you = bob.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups.is_empty())).await.unwrap();
    assert!(matches!(you, Control::YouAre { permissions, .. } if permissions.is_empty()));
    bob.send_ctl(kick(admin.session, "")).await;
    expect_notice(&mut bob, "permission").await;
}

#[tokio::test]
async fn an_admin_can_add_roles_to_another_admin_but_never_take_any_away() {
    let srv = start_with(config_with_roles()).await;
    let mut a1 = join_as(&srv, &id(1), "root1", GENERAL, &mint_token(&srv, "admin")).await;
    let mut a2 = join_as(&srv, &id(2), "root2", GENERAL, &mint_token(&srv, "admin")).await;
    let set = |s: u32, g: &str, m: bool| Control::SetGroup { session: s, group: g.into(), member: m };

    // Ajout d'un rôle plus bas que le sien à un autre administrateur : permis, il garde ce qu'il avait.
    a1.send_ctl(set(a2.session, "commissaire", true)).await;
    let you = a2.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups.len() == 2)).await.expect("le second admin reçoit le rôle en plus");
    assert!(matches!(you, Control::YouAre { groups, .. } if groups.contains(&"admin".to_string()) && groups.contains(&"commissaire".to_string())));
    // Mais on n'attribue toujours pas un rôle égal ou supérieur au sien.
    a1.send_ctl(set(a2.session, "admin", true)).await;
    expect_notice(&mut a1, "inférieurs").await;
    // Sur soi-même : un administrateur peut s'ajouter un rôle plus bas que le sien (pilote, équipe…), et le retirer ;
    // son rang ne change pas, il ne peut ni se retirer son propre rôle ni s'en donner un plus haut.
    a1.send_ctl(set(a1.session, "commissaire", true)).await;
    let me = a1.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups.len() == 2)).await.expect("l'administrateur s'ajoute un rôle");
    assert!(matches!(me, Control::YouAre { groups, permissions } if groups.contains(&"admin".to_string()) && groups.contains(&"commissaire".to_string()) && !permissions.is_empty()));
    a1.send_ctl(set(a1.session, "commissaire", false)).await;
    a1.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups == &vec!["admin".to_string()])).await.expect("et se le retire");
    a1.send_ctl(set(a1.session, "admin", false)).await;
    expect_notice(&mut a1, "inférieurs").await;
    // Retirer un rôle à un administrateur reste interdit (dans les deux sens).
    a1.send_ctl(set(a2.session, "commissaire", false)).await;
    expect_notice(&mut a1, "égal ou supérieur").await;
    a2.send_ctl(set(a1.session, "commissaire", false)).await;
    expect_notice(&mut a2, "égal ou supérieur").await;
}

#[tokio::test]
async fn editing_the_identities_file_by_hand_takes_effect_without_restarting() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut bob = join_as(&srv, &id(2), "bob", GENERAL, &mint_token(&srv, "commissaire")).await;
    let _ = admin.expect_ctl(|c| matches!(c, Control::UserGroups { session, .. } if *session == bob.session)).await;

    // On retire le rôle de Bob dans le fichier : il le perd tout de suite (il est connecté), tout le monde le voit.
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await; // date de modification distincte de notre dernière écriture
    let text = std::fs::read_to_string(&srv.identities).unwrap();
    assert!(text.contains("commissaire"));
    std::fs::write(&srv.identities, text.replace("\"commissaire\"", "\"retire\"")).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(1300)).await; // le serveur relit le fichier chaque seconde
    let you = bob.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups.is_empty())).await.expect("Bob perd ses droits sans redémarrage");
    assert!(matches!(you, Control::YouAre { permissions, .. } if permissions.is_empty()));
    let g = admin.expect_ctl(|c| matches!(c, Control::UserGroups { session, .. } if *session == bob.session)).await.unwrap();
    assert_eq!(g, Control::UserGroups { session: bob.session, groups: vec![] });

    // À la reconnexion, c'est bien le contenu du fichier qui fait foi (et non une copie gardée en mémoire).
    let bob2 = join_as(&srv, &id(2), "bob", GENERAL, "").await;
    assert!(bob2.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == bob2.session && u.groups.is_empty())));
}

#[tokio::test]
async fn the_person_whose_sound_is_cut_is_told_by_whom_and_only_on_change() {
    let srv = start_with(with_password("pw")).await;
    let mut alice = join(&srv, "alice", GENERAL).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let mut carol = join(&srv, "carol", GENERAL).await;
    let alice_session = alice.session;

    alice.send_ctl(Control::MuteUser { session: bob.session, on: true }).await;
    let n = bob.expect_ctl(|c| matches!(c, Control::MutedBy { .. })).await.expect("Bob apprend qu'Alice a coupé son son");
    assert_eq!(n, Control::MutedBy { session: alice_session, on: true });
    // Rien pour les autres, et pas de doublon si Alice répète.
    assert!(carol.no_ctl(|c| matches!(c, Control::MutedBy { .. })).await);
    alice.send_ctl(Control::MuteUser { session: bob.session, on: true }).await;
    assert!(bob.no_ctl(|c| matches!(c, Control::MutedBy { .. })).await, "inchangé : pas de nouvel avis");
    // Se couper soi-même ou viser une session inconnue : sans effet.
    alice.send_ctl(Control::MuteUser { session: alice_session, on: true }).await;
    alice.send_ctl(Control::MuteUser { session: 4242, on: true }).await;
    assert!(alice.no_ctl(|c| matches!(c, Control::MutedBy { .. })).await);
    // Rétablissement.
    alice.send_ctl(Control::MuteUser { session: bob.session, on: false }).await;
    let n = bob.expect_ctl(|c| matches!(c, Control::MutedBy { .. })).await.unwrap();
    assert_eq!(n, Control::MutedBy { session: alice_session, on: false });
}

#[tokio::test]
async fn role_restricted_channels_admit_the_right_roles_only() {
    let srv = start_with(config_with_roles()).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let mut director = join_as(&srv, &id(1), "dir", GENERAL, &mint_token(&srv, "directeur")).await;
    let mut commissaire = join_as(&srv, &id(2), "com", GENERAL, &mint_token(&srv, "commissaire")).await;

    bob.send_ctl(setch(DIRECTION)).await;
    expect_notice(&mut bob, "réservé à : Directeur de course, Administrateur").await;
    assert!(bob.no_ctl(|c| matches!(c, Control::UserMoved { .. })).await);
    director.send_ctl(setch(DIRECTION)).await;
    assert!(director.expect_ctl(|c| matches!(c, Control::UserMoved { .. })).await.is_some());
    // Le commissaire n'est pas dans la liste, mais sa permission « bypass_channel_access » le fait entrer.
    commissaire.send_ctl(setch(DIRECTION)).await;
    let com_session = commissaire.session;
    let m = commissaire.expect_ctl(|c| matches!(c, Control::UserMoved { session, .. } if *session == com_session)).await;
    assert!(m.is_some());

    // Demander ce salon dès la connexion n'est pas un moyen d'y entrer : on arrive dans le salon par défaut.
    let b2 = join(&srv, "bob2", DIRECTION).await;
    assert!(b2.snapshot.iter().any(|c| matches!(c, Control::UserJoined(u) if u.session == b2.session && u.channel == LOBBY)));
}

#[tokio::test]
async fn the_same_identity_replaces_its_previous_session() {
    let srv = start_with(config_with_roles()).await;
    let me = id(7);
    let mut observer = join(&srv, "obs", GENERAL).await;
    let mut first = join_as(&srv, &me, "moi", GENERAL, "").await;
    let second = join_as(&srv, &me, "moi", GENERAL, "").await;
    let k = first.expect_ctl(|c| matches!(c, Control::Kicked { .. })).await.expect("l'ancienne session est prévenue");
    assert!(matches!(k, Control::Kicked { reason, banned: false } if reason.contains("autre endroit")));
    let left = observer.expect_ctl(|c| matches!(c, Control::UserLeft { session } if *session == first.session)).await;
    assert!(left.is_some(), "l'observateur voit l'ancienne session partir");
    let joined = observer.expect_ctl(|c| matches!(c, Control::UserJoined(u) if u.session == second.session)).await;
    assert!(joined.is_some());
}

#[tokio::test]
async fn the_kick_notice_is_retransmitted_until_acknowledged() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    // Victime « sourde » : elle ne renvoie jamais d'accusé de réception.
    let victim = match try_join(&srv, "bob", GENERAL, "pw").await {
        JoinResult::Ok(c) => *c,
        _ => panic!("connexion impossible"),
    };
    admin.expect_ctl(|c| matches!(c, Control::UserJoined(u) if u.session == victim.session)).await.unwrap();
    admin.send_ctl(kick(victim.session, "test")).await;
    let mut seen = 0;
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(1400) {
        let Some(raw) = recv_raw(&victim.sock).await else { continue };
        if let Ok(Message::Reliable { body, .. }) = victim.chan.opener.open(&raw) {
            if matches!(Control::decode(&body), Ok(Control::Kicked { .. })) {
                seen += 1;
            }
        }
    }
    assert!(seen >= 2, "le message d'exclusion doit être renvoyé tant qu'il n'est pas acquitté (vu {seen} fois)");
}

#[tokio::test]
async fn the_first_start_creates_one_admin_key_only() {
    let dir = temp_dir("boot");
    let cfg = Config { identities_path: Some(dir.join("i.json")), tokens_path: Some(dir.join("t.json")), ..Config::default() };
    let mut server = Server::bind("127.0.0.1:0", ServerIdentity::generate(), cfg).await.unwrap();
    let token = server.bootstrap_admin_token().unwrap().expect("première clé administrateur");
    assert!(token.starts_with("RFC-"));
    assert!(server.bootstrap_admin_token().unwrap().is_none(), "pas de seconde clé tant que la première n'est pas utilisée");
}

// ------------------------------------------------------------------ chuchotements

use riftcom_protocol::WhisperTarget;

fn whisper(slot: u8, forced: bool, targets: Vec<WhisperTarget>) -> Control {
    Control::SetWhisper { slot, forced, targets }
}

impl Client {
    async fn whisper_voice(&self, slot: u8, seq: u32) {
        self.send(&Message::WhisperVoice { slot, seq, payload: vec![seq as u8] }).await;
    }

    /// Prochain chuchotement reçu (le reste est ignoré).
    async fn recv_whisper(&mut self) -> Option<(u32, bool)> {
        while let Some(m) = self.recv().await {
            if let Message::WhisperedVoice { speaker, forced, .. } = m {
                return Some((speaker, forced));
            }
        }
        None
    }
}

/// Rôle « relais » : peut chuchoter, mais pas envoyer d'annonces forcées.
fn config_with_whisper_roles() -> Config {
    let groups = riftcom_server::groups::parse(
        r##"{ "version": 1, "groups": [
            { "name": "admin", "display": "Admin", "color": "#ef4444", "priority": 100, "permissions": ["*"] },
            { "name": "relais", "display": "Relais", "color": "#22c55e", "priority": 40, "permissions": ["whisper"] },
            { "name": "pilote", "display": "Pilote", "color": "#38bdf8", "priority": 10, "permissions": [] } ] }"##,
    )
    .unwrap();
    Config { groups, ..with_password("pw") }
}

#[tokio::test]
async fn a_whisper_reaches_the_listed_users_channels_and_roles_only() {
    let srv = start_with(config_with_whisper_roles()).await;
    let mut alice = join_as(&srv, &id(1), "alice", GENERAL, &mint_token(&srv, "admin")).await;
    let mut bob = join(&srv, "bob", GENERAL).await; // même salon qu'Alice, jamais ciblé
    let mut carol = join(&srv, "carol", JEUX).await;
    let mut dave = join_as(&srv, &id(4), "dave", LOBBY, &mint_token(&srv, "pilote")).await;
    let mut eve = join(&srv, "eve", LOBBY).await;

    // Un utilisateur précis.
    alice.send_ctl(whisper(1, false, vec![WhisperTarget::User { session: carol.session }])).await;
    alice.whisper_voice(1, 1).await;
    assert_eq!(carol.recv_whisper().await, Some((alice.session, false)));
    assert_eq!(bob.recv_whisper().await, None, "Bob est dans le salon d'Alice mais n'est pas visé");
    assert_eq!(eve.recv_whisper().await, None);

    // Un salon entier.
    alice.send_ctl(whisper(2, false, vec![WhisperTarget::Channel { id: LOBBY }])).await;
    alice.whisper_voice(2, 2).await;
    assert_eq!(dave.recv_whisper().await, Some((alice.session, false)));
    assert_eq!(eve.recv_whisper().await, Some((alice.session, false)));
    assert_eq!(carol.recv_whisper().await, None);

    // Un rôle (évalué au moment de parler : Dave a le rôle « pilote », Eve non).
    alice.send_ctl(whisper(3, false, vec![WhisperTarget::Role { name: "pilote".into() }])).await;
    alice.whisper_voice(3, 3).await;
    assert_eq!(dave.recv_whisper().await, Some((alice.session, false)));
    assert_eq!(eve.recv_whisper().await, None);

    // Plusieurs critères qui désignent la même personne : un seul paquet.
    alice.send_ctl(whisper(4, false, vec![WhisperTarget::User { session: carol.session }, WhisperTarget::Channel { id: JEUX }])).await;
    alice.whisper_voice(4, 4).await;
    let mut got = 0;
    while let Some(m) = carol.recv().await {
        if matches!(m, Message::WhisperedVoice { .. }) {
            got += 1;
        }
    }
    assert_eq!(got, 1);
    // Un profil jamais défini ne fait rien, et l'émetteur ne s'entend pas.
    alice.whisper_voice(7, 5).await;
    assert_eq!(carol.recv_whisper().await, None);
    assert_eq!(alice.recv_whisper().await, None);
}

#[tokio::test]
async fn whispering_needs_the_permission_and_forced_needs_its_own() {
    let srv = start_with(config_with_whisper_roles()).await;
    let mut member = join(&srv, "membre", GENERAL).await;
    let mut relais = join_as(&srv, &id(2), "relais", GENERAL, &mint_token(&srv, "relais")).await;
    let mut target = join(&srv, "cible", JEUX).await;
    let t = vec![WhisperTarget::User { session: target.session }];

    member.send_ctl(whisper(1, false, t.clone())).await;
    expect_notice(&mut member, "chuchoter").await;
    member.whisper_voice(1, 1).await;
    assert_eq!(target.recv_whisper().await, None);

    relais.send_ctl(whisper(1, true, t.clone())).await;
    expect_notice(&mut relais, "annonces forcées").await;
    relais.send_ctl(whisper(2, false, t.clone())).await;
    relais.whisper_voice(2, 2).await;
    assert_eq!(target.recv_whisper().await, Some((relais.session, false)), "chuchotement ordinaire autorisé");
    relais.whisper_voice(1, 3).await;
    assert_eq!(target.recv_whisper().await, None, "le profil forcé refusé n'existe pas");
}

#[tokio::test]
async fn a_forced_announcement_reaches_deafened_listeners_but_a_normal_whisper_does_not() {
    let srv = start_with(config_with_whisper_roles()).await;
    let mut director = join_as(&srv, &id(1), "direction", GENERAL, &mint_token(&srv, "admin")).await;
    let mut pilot = join(&srv, "pilote", JEUX).await;
    pilot.send_ctl(Control::SetState { muted: false, deafened: true }).await; // casque coupé (Discord à côté)
    director.expect_ctl(|c| matches!(c, Control::UserState { deafened: true, .. })).await.unwrap();

    let t = vec![WhisperTarget::Channel { id: JEUX }];
    director.send_ctl(whisper(1, false, t.clone())).await;
    director.send_ctl(whisper(2, true, t)).await;
    director.whisper_voice(1, 1).await;
    assert_eq!(pilot.recv_whisper().await, None, "un chuchotement ordinaire respecte le casque coupé");
    director.whisper_voice(2, 2).await;
    assert_eq!(pilot.recv_whisper().await, Some((director.session, true)), "l'annonce forcée passe, marquée comme telle");
    // La voix normale, elle, reste coupée pour un casque coupé.
    director.voice(3, b"x").await;
    director.send_ctl(setch(JEUX)).await;
    director.expect_ctl(|c| matches!(c, Control::UserMoved { .. })).await.unwrap();
    director.voice(4, b"y").await;
    assert_eq!(pilot.recv().await, None);
}

#[tokio::test]
async fn muting_clearing_or_losing_the_role_stops_the_whisper() {
    let srv = start_with(config_with_whisper_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut speaker = join_as(&srv, &id(2), "relais", GENERAL, &mint_token(&srv, "relais")).await;
    let mut target = join(&srv, "cible", JEUX).await;
    target.send_ctl(Control::SetState { muted: false, deafened: true }).await;
    admin.expect_ctl(|c| matches!(c, Control::UserState { deafened: true, .. })).await.unwrap();
    let t = vec![WhisperTarget::User { session: target.session }];
    // Le chef lui donne le rôle admin... non : il est « relais » ; on teste d'abord le micro coupé.
    speaker.send_ctl(whisper(1, false, t.clone())).await;
    target.send_ctl(Control::SetState { muted: false, deafened: false }).await;
    admin.expect_ctl(|c| matches!(c, Control::UserState { deafened: false, .. })).await.unwrap();

    speaker.send_ctl(Control::SetState { muted: true, deafened: false }).await;
    admin.expect_ctl(|c| matches!(c, Control::UserState { muted: true, .. })).await.unwrap();
    speaker.whisper_voice(1, 1).await;
    assert_eq!(target.recv_whisper().await, None, "micro coupé : rien ne part");
    speaker.send_ctl(Control::SetState { muted: false, deafened: false }).await;
    admin.expect_ctl(|c| matches!(c, Control::UserState { muted: false, .. })).await.unwrap();
    speaker.whisper_voice(1, 2).await;
    assert!(target.recv_whisper().await.is_some());

    // Profil effacé (liste vide : aucun droit requis).
    speaker.send_ctl(whisper(1, false, vec![])).await;
    speaker.whisper_voice(1, 3).await;
    assert_eq!(target.recv_whisper().await, None);
    // Rôle retiré : plus de droit de chuchoter, même avec un profil déjà enregistré.
    speaker.send_ctl(whisper(1, false, t)).await;
    speaker.whisper_voice(1, 4).await;
    assert!(target.recv_whisper().await.is_some());
    admin.send_ctl(Control::SetGroup { session: speaker.session, group: "relais".into(), member: false }).await;
    speaker.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups.is_empty())).await.unwrap();
    speaker.whisper_voice(1, 5).await;
    assert_eq!(target.recv_whisper().await, None);
}

// ------------------------------------------------------------------ identifiants stables, version, messages privés

fn user_uid(c: &Client, nick: &str) -> u64 {
    c.snapshot.iter().find_map(|x| if let Control::UserJoined(u) = x { (u.nick == nick).then_some(u.uid) } else { None }).expect("utilisateur dans l'état initial")
}

async fn private(c: &mut Client, to: u32, text: &str) {
    c.send_ctl(Control::Private { session: to, text: text.into() }).await;
}

#[tokio::test]
async fn a_user_keeps_the_same_id_across_reconnections_and_nicks_but_not_across_people() {
    let srv = start_with(config_with_roles()).await;
    let (me, other) = (id(7), id(8));
    let first = join_as(&srv, &me, "moi", GENERAL, "").await;
    let uid_first = user_uid(&first, "moi");
    drop(first);
    let again = join_as(&srv, &me, "autrePseudo", GENERAL, "").await;
    assert_eq!(user_uid(&again, "autrePseudo"), uid_first, "même personne, même identifiant, quel que soit le pseudo");
    let someone = join_as(&srv, &other, "bob", GENERAL, "").await;
    assert_ne!(user_uid(&someone, "bob"), uid_first, "deux personnes ne partagent pas d'identifiant");
    // Les autres voient le même identifiant que celui que la personne voit pour elle-même.
    let seen_by_someone = user_uid(&someone, "autrePseudo");
    assert_eq!(seen_by_someone, uid_first);
}

#[tokio::test]
async fn the_server_announces_its_version_first() {
    let srv = start_with(with_password("pw")).await;
    let a = join(&srv, "alice", GENERAL).await;
    assert!(matches!(a.snapshot.first(), Some(Control::ServerInfo { version }) if version == env!("CARGO_PKG_VERSION")), "{:?}", a.snapshot.first());
}

#[tokio::test]
async fn a_private_message_reaches_only_its_recipient_whatever_the_channel() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", JEUX).await; // un autre salon : sans importance
    let mut c = join(&srv, "carol", GENERAL).await;
    private(&mut a, b.session, "  psst, tu viens ?  ").await;
    match b.expect_ctl(|x| matches!(x, Control::PrivateFrom { .. })).await.unwrap() {
        Control::PrivateFrom { session, at, text } => {
            assert_eq!((session, text.as_str()), (a.session, "psst, tu viens ?"));
            assert!(at > 1_700_000_000);
        }
        _ => unreachable!(),
    }
    assert!(c.no_ctl(|x| matches!(x, Control::PrivateFrom { .. } | Control::Chat { .. })).await, "les autres n'entendent rien");
    assert!(a.no_ctl(|x| matches!(x, Control::PrivateFrom { .. } | Control::Chat { .. })).await, "pas d'écho chez l'expéditeur : c'est son client qui garde sa copie");
}

#[tokio::test]
async fn private_messages_are_validated_and_refuse_unknown_or_own_sessions() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;
    private(&mut a, b.session, "   ").await;
    private(&mut a, b.session, "a\u{0007}b").await;
    assert!(b.no_ctl(|x| matches!(x, Control::PrivateFrom { .. })).await, "vides ou à caractères de contrôle : ignorés");
    let own = a.session;
    private(&mut a, own, "moi à moi").await;
    expect_notice(&mut a, "t'envoyer").await;
    private(&mut a, 424242, "personne").await;
    expect_notice(&mut a, "n'est plus connecté").await;
    // Une session qui n'a pas fini de se connecter n'est pas un destinataire.
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    sock.connect(srv.addr).await.unwrap();
    let hs = ClientHandshake::new();
    sock.send(&hs.hello()).await.unwrap();
    let reply = recv_raw(&sock).await.expect("ServerHello");
    let info = hs.finish(&reply).unwrap();
    private(&mut a, info.session, "tu es là ?").await;
    expect_notice(&mut a, "n'est plus connecté").await;
}

#[tokio::test]
async fn private_messages_share_the_chat_rate_limit_so_it_cannot_be_dodged() {
    let srv = start_with(with_password("pw")).await;
    let mut a = join(&srv, "alice", GENERAL).await;
    let mut b = join(&srv, "bob", GENERAL).await;
    for i in 0..3 {
        a.say(&format!("salon {i}")).await;
    }
    for i in 0..5 {
        private(&mut a, b.session, &format!("mp {i}")).await;
    }
    let mut delivered = 0;
    while let Some(c) = b.next_ctl().await {
        if matches!(c, Control::PrivateFrom { .. }) {
            delivered += 1;
        }
    }
    assert_eq!(delivered, 2, "5 messages au total par fenêtre, salon et messages privés confondus : 3 + 2");
    expect_notice(&mut a, "Doucement").await;
}

#[tokio::test]
async fn a_new_session_of_the_same_person_receives_messages_under_the_same_uid() {
    let srv = start_with(config_with_roles()).await;
    let (me, other) = (id(7), id(8));
    let mut a = join_as(&srv, &other, "alice", GENERAL, "").await;
    let first = join_as(&srv, &me, "moi", GENERAL, "").await;
    let uid = user_uid(&first, "moi");
    drop(first);
    let mut second = join_as(&srv, &me, "moi", GENERAL, "").await;
    // Alice répond à l'identifiant connu : elle retrouve la nouvelle session par uid.
    let seen = a.expect_ctl(|c| matches!(c, Control::UserJoined(u) if u.uid == uid && u.session == second.session)).await;
    assert!(seen.is_some(), "Alice voit la nouvelle session sous le même identifiant");
    private(&mut a, second.session, "re-bonjour").await;
    assert!(second.expect_ctl(|x| matches!(x, Control::PrivateFrom { text, .. } if text == "re-bonjour")).await.is_some());
}

// ------------------------------------------------------------------ administration des salons et des rôles

use riftcom_protocol::{ChannelInfo, PasswordChange, NO_PARENT};
use riftcom_server::groups::{self, Group};

struct AdminSrv {
    srv: Started,
    channels_file: PathBuf,
    groups_file: PathBuf,
}

async fn admin_server(extra_groups: Vec<Group>, with_chans: impl FnOnce(&mut Vec<ChannelSpec>)) -> AdminSrv {
    let dir = temp_dir("adm");
    let (channels_file, groups_file) = (dir.join("channels.json"), dir.join("groups.json"));
    let mut cfg = with_password("pw");
    cfg.groups.groups.extend(extra_groups);
    with_chans(&mut cfg.channels);
    cfg.channels_path = Some(channels_file.clone());
    cfg.groups_path = Some(groups_file.clone());
    let srv = start_with(cfg).await;
    AdminSrv { srv, channels_file, groups_file }
}

fn chief() -> Group {
    Group {
        name: "chef".into(),
        display: "Chef".into(),
        color: "#22c55e".into(),
        priority: 70,
        permissions: ["manage_groups", "kick"].iter().map(|s| s.to_string()).collect(),
    }
}

fn save_channel(id: u32, parent: u32, name: &str, max_users: u16, password: PasswordChange, groups: &[&str]) -> Control {
    Control::ChannelSave { id, parent, name: name.into(), max_users, bitrate_kbps: 64, password, groups: groups.iter().map(|g| g.to_string()).collect() }
}

fn channel_added(name: &'static str) -> impl Fn(&Control) -> bool {
    move |c| matches!(c, Control::ChannelAdded(ChannelInfo { name: n, .. }) if n == name)
}

#[tokio::test]
async fn only_channel_managers_can_edit_channels_and_every_edit_reaches_everyone_and_the_file() {
    let a = admin_server(vec![], |_| {}).await;
    let mut admin = join_as(&a.srv, &id(1), "root", GENERAL, &mint_token(&a.srv, "admin")).await;
    let mut bob = join(&a.srv, "bob", GENERAL).await;

    // Un simple membre n'a aucun pouvoir.
    bob.send_ctl(save_channel(0, NO_PARENT, "Pirate", 0, PasswordChange::Keep, &[])).await;
    expect_notice(&mut bob, "permission").await;
    bob.send_ctl(Control::ChannelDelete { id: 2 }).await;
    expect_notice(&mut bob, "permission").await;
    assert!(admin.no_ctl(channel_added("Pirate")).await);

    // L'administrateur crée un salon protégé, sous « Jeux » : tout le monde le voit, avec son rang.
    admin.send_ctl(save_channel(0, 3, "Stand C", 3, PasswordChange::Set(Secret("secret".into())), &["directeur"])).await;
    let Some(Control::ChannelAdded(info)) = bob.expect_ctl(channel_added("Stand C")).await else { panic!("salon non annoncé") };
    assert_eq!((info.parent, info.max_users, info.has_password, info.restricted, info.position), (3, 3, true, true, 2), "dernier des enfants de Jeux (A, B, puis C)");
    let new_id = info.id;
    assert!(new_id > 6, "numéro neuf : {new_id}");
    // Seul l'administrateur apprend quels rôles y entrent.
    let access = admin.expect_ctl(|c| matches!(c, Control::ChannelAccess { id, .. } if *id == new_id)).await;
    assert_eq!(access, Some(Control::ChannelAccess { id: new_id, groups: vec!["directeur".into()] }));
    assert!(bob.no_ctl(|c| matches!(c, Control::ChannelAccess { .. })).await);

    // Le fichier est à jour et le mot de passe n'y est QUE haché.
    let json = std::fs::read_to_string(&a.channels_file).unwrap();
    assert!(json.contains("Stand C") && json.contains("pbkdf2-sha256$") && !json.contains("secret"), "{json}");
    let reread = riftcom_server::channels::parse(&json).unwrap();
    assert_eq!(reread.channels.iter().find(|c| c.id == new_id).unwrap().parent, Some(3));

    // Le mot de passe haché fonctionne bel et bien (l'administrateur contourne le rôle, pas le mot de passe… sauf permission).
    let mut carl = join(&a.srv, "carl", GENERAL).await;
    carl.send_ctl(setch_pw(new_id, "secret")).await;
    expect_notice(&mut carl, "réservé").await; // 1. le rôle d'abord
    // Modifier sans toucher au mot de passe : il est conservé ; le retirer : le salon devient accessible.
    admin.send_ctl(save_channel(new_id, 0, "Stand C2", 0, PasswordChange::Keep, &[])).await;
    bob.expect_ctl(channel_added("Stand C2")).await.expect("renommé");
    carl.send_ctl(setch_pw(new_id, "faux")).await;
    expect_notice(&mut carl, "incorrect").await;
    carl.send_ctl(setch_pw(new_id, "secret")).await;
    assert!(carl.expect_ctl(|c| matches!(c, Control::UserMoved { channel, .. } if *channel == new_id)).await.is_some(), "le mot de passe conservé est toujours valable");
    admin.send_ctl(save_channel(new_id, 0, "Stand C2", 0, PasswordChange::Clear, &[])).await;
    bob.expect_ctl(|c| matches!(c, Control::ChannelAdded(ChannelInfo { id, has_password: false, restricted: false, .. }) if *id == new_id)).await.expect("protection retirée");

    // Entrées invalides refusées, rien n'est créé.
    for bad in [
        save_channel(0, NO_PARENT, "   ", 0, PasswordChange::Keep, &[]),
        save_channel(0, NO_PARENT, "x", 0, PasswordChange::Keep, &["inconnu"]),
        save_channel(0, 999, "x", 0, PasswordChange::Keep, &[]),
        save_channel(0, NO_PARENT, "x\u{7}y", 0, PasswordChange::Keep, &[]),
        Control::ChannelSave { id: 0, parent: NO_PARENT, name: "x".into(), max_users: 0, bitrate_kbps: 2, password: PasswordChange::Keep, groups: vec![] },
        save_channel(0, NO_PARENT, "x", 0, PasswordChange::Set(Secret(String::new())), &[]),
        // Le salon d'arrivée ne peut pas être protégé.
        save_channel(LOBBY, 0, "Lobby", 0, PasswordChange::Set(Secret("non".into())), &[]),
    ] {
        admin.send_ctl(bad).await;
        let _ = admin.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.expect("refus expliqué");
    }
}

#[tokio::test]
async fn channels_can_be_reordered_moved_and_deleted_safely() {
    let a = admin_server(vec![], |_| {}).await;
    let mut admin = join_as(&a.srv, &id(1), "root", GENERAL, &mint_token(&a.srv, "admin")).await;
    let mut bob = join(&a.srv, "bob", AFK).await;
    // Passer « AFK » (racine, dernier) en tête.
    admin.send_ctl(Control::ChannelMove { id: AFK, parent: NO_PARENT, index: 0 }).await;
    let Some(Control::ChannelAdded(info)) = bob.expect_ctl(|c| matches!(c, Control::ChannelAdded(ChannelInfo { id, .. }) if *id == AFK)).await else { panic!() };
    assert_eq!((info.position, info.parent), (0, NO_PARENT));
    let Some(Control::ChannelAdded(lobby)) = bob.expect_ctl(|c| matches!(c, Control::ChannelAdded(ChannelInfo { id, .. }) if *id == LOBBY)).await else { panic!() };
    assert_eq!(lobby.position, 1, "les autres salons sont décalés");
    // Déplacer « Équipe A » (4) sous « Général » (2).
    admin.send_ctl(Control::ChannelMove { id: 4, parent: GENERAL, index: 0 }).await;
    let Some(Control::ChannelAdded(moved)) = bob.expect_ctl(|c| matches!(c, Control::ChannelAdded(ChannelInfo { id: 4, parent, .. }) if *parent == GENERAL)).await else { panic!("déplacement non annoncé") };
    assert_eq!(moved.position, 0);
    // Cycles et cibles invalides refusés.
    for bad in [
        Control::ChannelMove { id: 3, parent: 3, index: 0 },
        Control::ChannelMove { id: GENERAL, parent: 4, index: 0 }, // 4 est maintenant sous Général
        Control::ChannelMove { id: 3, parent: 999, index: 0 },
        Control::ChannelMove { id: 999, parent: NO_PARENT, index: 0 },
    ] {
        admin.send_ctl(bad).await;
        let _ = admin.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.expect("refus expliqué");
    }
    // Suppressions : salon d'arrivée et salon à enfants refusés ; le reste part, ses occupants au salon d'arrivée.
    admin.send_ctl(Control::ChannelDelete { id: LOBBY }).await;
    expect_notice(&mut admin, "arrivée").await;
    admin.send_ctl(Control::ChannelDelete { id: 3 }).await;
    expect_notice(&mut admin, "sous-salons").await;
    admin.send_ctl(Control::ChannelDelete { id: AFK }).await;
    let moved = bob.expect_ctl(|c| matches!(c, Control::UserMoved { channel, .. } if *channel == LOBBY)).await;
    assert!(moved.is_some(), "Bob, qui était dans AFK, est renvoyé au salon d'arrivée");
    assert!(bob.expect_ctl(|c| matches!(c, Control::ChannelRemoved { id } if *id == AFK)).await.is_some());
    // Un numéro supprimé n'est jamais réutilisé, même après redémarrage (il est écrit dans le fichier).
    admin.send_ctl(save_channel(0, NO_PARENT, "Neuf", 0, PasswordChange::Keep, &[])).await;
    let Some(Control::ChannelAdded(fresh)) = bob.expect_ctl(channel_added("Neuf")).await else { panic!() };
    assert!(fresh.id > AFK && fresh.id > 6, "numéro {}", fresh.id);
    admin.send_ctl(Control::ChannelDelete { id: fresh.id }).await;
    admin.expect_ctl(|c| matches!(c, Control::ChannelRemoved { id } if *id == fresh.id)).await.unwrap();
    let json = std::fs::read_to_string(&a.channels_file).unwrap();
    let cfg = riftcom_server::channels::parse(&json).unwrap();
    assert!(cfg.next_id > fresh.id, "next_id {} doit dépasser {}", cfg.next_id, fresh.id);
    assert!(cfg.channels.iter().all(|c| c.id != fresh.id && c.id != AFK));
    assert_eq!(cfg.channels.iter().find(|c| c.id == 4).unwrap().parent, Some(GENERAL), "déplacement enregistré");
    // Salon d'arrivée modifiable, mais pas vers un salon protégé.
    admin.send_ctl(save_channel(GENERAL, 0, "Général", 0, PasswordChange::Set(Secret("x".into())), &[])).await;
    admin.expect_ctl(|c| matches!(c, Control::ChannelAdded(ChannelInfo { has_password: true, .. }))).await.unwrap();
    admin.send_ctl(Control::SetDefaultChannel { id: GENERAL }).await;
    expect_notice(&mut admin, "protégé").await;
}

#[tokio::test]
async fn role_editing_cannot_escalate_privileges() {
    let a = admin_server(vec![chief()], |_| {}).await;
    let mut admin = join_as(&a.srv, &id(1), "root", GENERAL, &mint_token(&a.srv, "admin")).await;
    let mut chef = join_as(&a.srv, &id(2), "chef", GENERAL, &mint_token(&a.srv, "chef")).await;
    // Le chef reçoit les permissions des rôles (il gère les rôles) mais pas les accès aux salons (il ne les gère pas).
    assert!(chef.snapshot.iter().any(|c| matches!(c, Control::GroupPerms { name, .. } if name == "admin")), "{:?}", chef.snapshot);
    assert!(!chef.snapshot.iter().any(|c| matches!(c, Control::ChannelAccess { .. })));
    let save = |is_new, name: &str, priority, perms: &[&str]| Control::GroupSave {
        is_new,
        name: name.into(),
        display: name.to_uppercase(),
        color: "#aabbcc".into(),
        priority,
        permissions: perms.iter().map(|p| p.to_string()).collect(),
    };
    // Permission qu'il n'a pas, priorité égale/supérieure, rôle plus haut que lui, « * » : tout est refusé.
    for (bad, why) in [
        (save(true, "stagiaire", 10, &["ban"]), "ban"),
        (save(true, "boss", 70, &["kick"]), "priorité"),
        (save(true, "boss", 90, &["kick"]), "priorité"),
        (save(true, "root2", 10, &["*"]), "permission"),
        (save(false, "admin", 10, &["kick"]), "supérieur"),
        (save(false, "chef", 10, &["kick"]), "supérieur"), // son propre rôle
        (save(true, "Mauvais Nom", 10, &[]), "invalide"),
        (save(true, "x", 10, &["inconnue"]), "inconnue"),
        (save(true, "x", 0, &[]), "priorité"),
    ] {
        chef.send_ctl(bad).await;
        let n = chef.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.expect("refus expliqué");
        let Control::Notice { text } = n else { unreachable!() };
        assert!(text.contains(why), "« {text} » devrait mentionner « {why} »");
    }
    assert!(admin.no_ctl(|c| matches!(c, Control::GroupAdded(g) if g.name == "stagiaire" || g.name == "boss")).await);
    // Ce qu'il a le droit de faire : un rôle plus bas, avec une permission qu'il possède.
    chef.send_ctl(save(true, "stagiaire", 10, &["kick"])).await;
    admin.expect_ctl(|c| matches!(c, Control::GroupAdded(g) if g.name == "stagiaire" && g.priority == 10 && g.color == "#aabbcc")).await.expect("rôle créé");
    assert!(admin.expect_ctl(|c| matches!(c, Control::GroupPerms { name, permissions } if name == "stagiaire" && permissions == &vec!["kick".to_string()])).await.is_some());
    let file = groups::parse(&std::fs::read_to_string(&a.groups_file).unwrap()).unwrap();
    assert_eq!(file.get("stagiaire").unwrap().priority, 10, "rôle enregistré dans le fichier");
    assert!(file.get("admin").is_some() && file.get("chef").is_some());
    // Doublon de nom interne refusé ; il ne peut retirer une permission qu'il n'a pas à un rôle qui l'a.
    chef.send_ctl(save(true, "stagiaire", 10, &[])).await;
    expect_notice(&mut chef, "déjà").await;
    admin.send_ctl(save(false, "stagiaire", 10, &["kick", "ban"])).await;
    admin.expect_ctl(|c| matches!(c, Control::GroupPerms { name, permissions } if name == "stagiaire" && permissions.len() == 2)).await.unwrap();
    chef.send_ctl(save(false, "stagiaire", 10, &["kick"])).await; // retirerait « ban »
    expect_notice(&mut chef, "ban").await;
    chef.send_ctl(save(false, "stagiaire", 20, &["kick", "ban"])).await; // change seulement la priorité : permis
    chef.expect_ctl(|c| matches!(c, Control::GroupAdded(g) if g.name == "stagiaire" && g.priority == 20)).await.expect("priorité modifiée");
}

#[tokio::test]
async fn a_full_rights_admin_can_rename_and_recolor_any_role_but_not_change_its_powers() {
    let a = admin_server(vec![chief()], |_| {}).await;
    let mut admin = join_as(&a.srv, &id(1), "root", GENERAL, &mint_token(&a.srv, "admin")).await;
    let mut chef = join_as(&a.srv, &id(2), "chef", GENERAL, &mint_token(&a.srv, "chef")).await;
    let save = |name: &str, display: &str, color: &str, priority, perms: &[&str]| Control::GroupSave {
        is_new: false,
        name: name.into(),
        display: display.into(),
        color: color.into(),
        priority,
        permissions: perms.iter().map(|p| p.to_string()).collect(),
    };
    // Le rôle administrateur (priorité 100, toutes les permissions) : nom et couleur modifiables par un administrateur.
    admin.send_ctl(save("admin", "Amiral", "#123456", 100, &["*"])).await;
    admin.expect_ctl(|c| matches!(c, Control::GroupAdded(g) if g.name == "admin" && g.display == "Amiral" && g.color == "#123456" && g.priority == 100)).await.expect("renommé et recoloré");
    assert!(chef.expect_ctl(|c| matches!(c, Control::GroupAdded(g) if g.name == "admin" && g.display == "Amiral")).await.is_some(), "tout le monde le voit");
    let file = groups::parse(&std::fs::read_to_string(&a.groups_file).unwrap()).unwrap();
    assert_eq!(file.get("admin").unwrap().display, "Amiral", "enregistré dans le fichier");
    // Mais pas ses pouvoirs ni sa priorité : refus, comme avant.
    admin.send_ctl(save("admin", "Amiral", "#123456", 100, &["kick"])).await;
    expect_notice(&mut admin, "inférieure").await;
    admin.send_ctl(save("admin", "Amiral", "#123456", 99, &["*"])).await;
    expect_notice(&mut admin, "égal ou supérieur").await;
    // Un rôle sans toutes les permissions ne peut pas le faire sur un rôle supérieur ou égal au sien.
    chef.send_ctl(save("admin", "Pirate", "#ff0000", 100, &["*"])).await;
    chef.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.expect("refusé");
    chef.send_ctl(save("chef", "Patron", "#ff0000", 70, &["manage_groups"])).await;
    chef.expect_ctl(|c| matches!(c, Control::Notice { .. })).await.expect("son propre rôle : refusé");
    let file = groups::parse(&std::fs::read_to_string(&a.groups_file).unwrap()).unwrap();
    assert_eq!(file.get("admin").unwrap().display, "Amiral");
}

#[tokio::test]
async fn deleting_a_role_removes_it_from_members_and_never_makes_a_restricted_channel_public() {
    let a = admin_server(vec![chief()], |chans| {
        chans.push(ChannelSpec { id: 20, parent: None, max_users: 0, bitrate_kbps: 64, name: "Chefs".into(), password: None, allowed_groups: vec!["chef".into()] });
    })
    .await;
    let mut admin = join_as(&a.srv, &id(1), "root", GENERAL, &mint_token(&a.srv, "admin")).await;
    let mut chef = join_as(&a.srv, &id(2), "patron", GENERAL, &mint_token(&a.srv, "chef")).await;
    // Le rôle réserve encore un salon : refus.
    admin.send_ctl(Control::GroupDelete { name: "chef".into() }).await;
    expect_notice(&mut admin, "Chefs").await;
    // Après avoir levé la restriction, la suppression passe.
    admin.send_ctl(save_channel(20, 0, "Chefs", 0, PasswordChange::Keep, &[])).await;
    admin.expect_ctl(|c| matches!(c, Control::ChannelAdded(ChannelInfo { id: 20, restricted: false, .. }))).await.unwrap();
    admin.send_ctl(Control::GroupDelete { name: "chef".into() }).await;
    assert!(chef.expect_ctl(|c| matches!(c, Control::GroupRemoved { name } if name == "chef")).await.is_some());
    let you = chef.expect_ctl(|c| matches!(c, Control::YouAre { .. })).await;
    assert_eq!(you, Some(Control::YouAre { groups: vec![], permissions: vec![] }), "il perd rôle et permissions tout de suite");
    // Il ne peut plus rien administrer.
    chef.send_ctl(Control::GroupDelete { name: "admin".into() }).await;
    expect_notice(&mut chef, "permission").await;
    // Le rôle supprimé n'est plus attribué dans le registre des identités.
    let reg = std::fs::read_to_string(&a.srv.identities).unwrap();
    assert!(!reg.contains("\"chef\""), "{reg}");
    // Le dernier rôle administrateur est intouchable, comme tout rôle égal au sien.
    admin.send_ctl(Control::GroupDelete { name: "admin".into() }).await;
    expect_notice(&mut admin, "égal").await;
}

#[tokio::test]
async fn hand_written_plain_passwords_keep_working_and_are_hashed_on_the_next_admin_save() {
    let a = admin_server(vec![], |chans| {
        chans.push(ChannelSpec { id: 30, parent: None, max_users: 0, bitrate_kbps: 64, name: "Ancien".into(), password: Some(Secret("en-clair".into())), allowed_groups: vec![] });
    })
    .await;
    let mut admin = join_as(&a.srv, &id(1), "root", GENERAL, &mint_token(&a.srv, "admin")).await;
    let mut bob = join(&a.srv, "bob", GENERAL).await;
    bob.send_ctl(setch_pw(30, "en-clair")).await;
    assert!(bob.expect_ctl(|c| matches!(c, Control::UserMoved { channel: 30, .. })).await.is_some(), "mot de passe en clair accepté");
    bob.send_ctl(setch(GENERAL)).await;
    // Une modification (n'importe laquelle) réécrit le fichier : plus aucun mot de passe en clair.
    admin.send_ctl(save_channel(0, NO_PARENT, "Autre", 0, PasswordChange::Keep, &[])).await;
    admin.expect_ctl(channel_added("Autre")).await.unwrap();
    let json = std::fs::read_to_string(&a.channels_file).unwrap();
    assert!(!json.contains("en-clair") && json.contains("pbkdf2-sha256$"), "{json}");
    bob.send_ctl(setch_pw(30, "en-clair")).await;
    assert!(bob.expect_ctl(|c| matches!(c, Control::UserMoved { channel: 30, .. })).await.is_some(), "toujours valable une fois haché");
    bob.send_ctl(setch_pw(GENERAL, "")).await;
    bob.send_ctl(setch_pw(30, "mauvais")).await;
    expect_notice(&mut bob, "incorrect").await;
}

// ------------------------------------------------------------------ déplacements forcés et mise en silence

use riftcom_protocol::SilenceTarget;

fn moved_to(session: u32, channel: u32) -> impl Fn(&Control) -> bool {
    move |c| matches!(c, Control::UserMoved { session: s, channel: ch } if *s == session && *ch == channel)
}

#[tokio::test]
async fn an_admin_moves_several_people_at_once_even_into_closed_channels() {
    let srv = start_with(Config { channels: { let mut c = config_with_roles().channels; c.push(ChannelSpec { id: STAFF, parent: None, max_users: 0, bitrate_kbps: 64, name: "Staff".into(), password: Some(Secret("sesame".into())), allowed_groups: vec![] }); c.push(ChannelSpec { id: COFFRE, parent: None, max_users: 1, bitrate_kbps: 64, name: "Coffre".into(), password: None, allowed_groups: vec![] }); c }, ..config_with_roles() }).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut directeur = join_as(&srv, &id(2), "dir", GENERAL, &mint_token(&srv, "directeur")).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let mut carl = join(&srv, "carl", GENERAL).await;

    // Sans permission : refusé, et rien ne bouge.
    bob.send_ctl(Control::MoveUsers { sessions: vec![carl.session], channel: STAFF }).await;
    expect_notice(&mut bob, "permission").await;
    assert!(carl.no_ctl(|c| matches!(c, Control::UserMoved { .. })).await);

    // Bob essaie lui-même d'entrer dans la direction (réservée) : refusé ; l'admin l'y envoie avec Carl.
    bob.send_ctl(Control::SetChannel { channel: DIRECTION, password: Secret(String::new()) }).await;
    expect_notice(&mut bob, "réservé").await;
    admin.send_ctl(Control::MoveUsers { sessions: vec![bob.session, carl.session, carl.session, 99_999], channel: DIRECTION }).await;
    assert!(carl.expect_ctl(moved_to(bob.session, DIRECTION)).await.is_some());
    assert!(carl.expect_ctl(moved_to(carl.session, DIRECTION)).await.is_some(), "les deux sont déplacés, une seule fois chacun");
    expect_notice(&mut bob, "root t'a déplacé").await;
    expect_notice(&mut admin, "2 personnes déplacées").await;
    // Même chose vers un salon à mot de passe, et vers un salon déjà « plein » (1 place) : l'admin décide.
    admin.send_ctl(Control::MoveUsers { sessions: vec![bob.session, carl.session], channel: STAFF }).await;
    assert!(bob.expect_ctl(moved_to(carl.session, STAFF)).await.is_some());
    expect_notice(&mut admin, "« Staff »").await;
    admin.send_ctl(Control::MoveUsers { sessions: vec![bob.session, carl.session], channel: COFFRE }).await;
    assert!(bob.expect_ctl(moved_to(carl.session, COFFRE)).await.is_some());
    expect_notice(&mut admin, "« Coffre »").await;
    // Déjà sur place : signalé.
    admin.send_ctl(Control::MoveUsers { sessions: vec![bob.session], channel: COFFRE }).await;
    expect_notice(&mut admin, "0 personnes déplacées").await;

    // Le directeur peut déplacer un simple membre, mais pas l'administrateur (rang supérieur) ; salon inconnu : refusé.
    directeur.send_ctl(Control::MoveUsers { sessions: vec![admin.session, bob.session], channel: GENERAL }).await;
    let admin_session = admin.session;
    assert!(admin.no_ctl(move |c| matches!(c, Control::UserMoved { session, .. } if *session == admin_session)).await);
    expect_notice(&mut directeur, "1 ignorée").await;
    directeur.send_ctl(Control::MoveUsers { sessions: vec![bob.session], channel: 4242 }).await;
    expect_notice(&mut directeur, "n'existe pas").await;
    // On peut toujours se déplacer soi-même, même là où l'on n'a pas accès.
    directeur.send_ctl(Control::MoveUsers { sessions: vec![directeur.session], channel: STAFF }).await;
    assert!(admin.expect_ctl(moved_to(directeur.session, STAFF)).await.is_some());
}

#[tokio::test]
async fn silencing_stops_voice_and_whispers_and_survives_a_reconnection() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut dir = join_as(&srv, &id(2), "dir", GENERAL, &mint_token(&srv, "directeur")).await;
    let bob_id = id(3);
    let mut bob = join_as(&srv, &bob_id, "bob", GENERAL, "").await;
    let mut carl = join(&srv, "carl", GENERAL).await;
    let mut dana = join(&srv, "dana", JEUX).await;

    // Sans permission, ou contre plus haut que soi : refusé.
    carl.send_ctl(Control::Silence { target: SilenceTarget::User(bob.session), on: true }).await;
    expect_notice(&mut carl, "permission").await;
    dir.send_ctl(Control::Silence { target: SilenceTarget::User(admin.session), on: true }).await;
    expect_notice(&mut dir, "égal ou supérieur").await;
    admin.send_ctl(Control::Silence { target: SilenceTarget::User(admin.session), on: true }).await;
    expect_notice(&mut admin, "toi-même").await;

    // Avant : la voix de Bob passe. Après : elle ne passe plus, tout le monde le sait.
    bob.voice(1, b"a").await;
    assert!(matches!(carl.recv().await, Some(Message::Voice { .. })));
    admin.send_ctl(Control::Silence { target: SilenceTarget::User(bob.session), on: true }).await;
    assert_eq!(carl.expect_ctl(|c| matches!(c, Control::Silenced { .. })).await, Some(Control::Silenced { session: bob.session, on: true }));
    expect_notice(&mut bob, "réduit au silence").await;
    bob.voice(2, b"b").await;
    assert!(carl.recv().await.is_none(), "voix bloquée par le serveur");
    // Il entend toujours les autres.
    carl.voice(1, b"c").await;
    assert!(matches!(bob.recv().await, Some(Message::Voice { .. })));

    // Reconnexion de la même personne : toujours réduite au silence, et l'état initial le dit.
    drop(bob);
    let mut bob = join_as(&srv, &bob_id, "bob", GENERAL, "").await;
    assert!(bob.snapshot.contains(&Control::Silenced { session: bob.session, on: true }), "{:?}", bob.snapshot);
    bob.voice(3, b"d").await;
    assert!(carl.recv().await.is_none());
    // Un nouvel arrivant apprend qui est silencieux.
    let late = join(&srv, "late", GENERAL).await;
    assert!(late.snapshot.contains(&Control::Silenced { session: bob.session, on: true }));

    // Rendre la parole.
    expect_notice(&mut bob, "réduit au silence").await; // l'avis reçu à la reconnexion
    admin.send_ctl(Control::Silence { target: SilenceTarget::User(bob.session), on: false }).await;
    expect_notice(&mut bob, "rendu la parole").await;
    bob.voice(4, b"e").await;
    assert!(matches!(carl.recv().await, Some(Message::Voice { .. })));

    // Un salon entier : les occupants de rang inférieur, pas l'administrateur ; Dana (autre salon) n'est pas touchée.
    let _ = carl.no_ctl(|_| false).await; // vide ce qui est arrivé jusque-là
    let _ = admin.no_ctl(|_| false).await;
    admin.send_ctl(Control::Silence { target: SilenceTarget::Channel(GENERAL), on: true }).await;
    let mut silenced = std::collections::BTreeSet::new();
    for _ in 0..4 {
        if let Some(Control::Silenced { session, on: true }) = carl.expect_ctl(|c| matches!(c, Control::Silenced { on: true, .. })).await {
            silenced.insert(session);
        }
    }
    assert_eq!(silenced, [bob.session, carl.session, dir.session, late.session].into_iter().collect(), "tous sauf l'administrateur");
    expect_notice(&mut admin, "personnes").await;
    let (dana_s, admin_s) = (dana.session, admin.session);
    assert!(dana.no_ctl(move |c| matches!(c, Control::Silenced { session, .. } if *session == dana_s || *session == admin_s)).await);
    admin.voice(1, b"annonce").await;
    assert!(matches!(bob.recv().await, Some(Message::Voice { .. })), "l'administrateur garde la parole");
    // Le directeur (rang 80) a été réduit au silence par l'admin (rang 100) : il ne peut pas se libérer lui-même.
    expect_notice(&mut dir, "réduit au silence").await;
    dir.send_ctl(Control::Silence { target: SilenceTarget::Channel(GENERAL), on: false }).await;
    expect_notice(&mut dir, "personnes").await;
    carl.voice(2, b"f").await;
    assert!(bob.recv().await.is_some(), "carl est libéré par le directeur (rang supérieur au sien)");
    // Un rôle : tous ses membres connectés.
    admin.send_ctl(Control::Silence { target: SilenceTarget::Group("directeur".into()), on: false }).await;
    expect_notice(&mut admin, "Directeur de course").await;
    admin.send_ctl(Control::Silence { target: SilenceTarget::Group("inconnu".into()), on: true }).await;
    expect_notice(&mut admin, "n'existe pas").await;
}

#[tokio::test]
async fn an_admin_moves_a_whole_role_into_a_channel() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut dir = join_as(&srv, &id(2), "dir", GENERAL, &mint_token(&srv, "directeur")).await;
    let mut c1 = join_as(&srv, &id(3), "com1", GENERAL, &mint_token(&srv, "commissaire")).await;
    let c2 = join_as(&srv, &id(4), "com2", JEUX, &mint_token(&srv, "commissaire")).await;
    let c3 = join_as(&srv, &id(5), "com3", AFK, &mint_token(&srv, "commissaire")).await;
    let mut bob = join(&srv, "bob", GENERAL).await;

    // Sans permission, ou rôle inconnu : rien ne bouge.
    bob.send_ctl(Control::MoveGroup { group: "commissaire".into(), channel: JEUX }).await;
    expect_notice(&mut bob, "permission").await;
    admin.send_ctl(Control::MoveGroup { group: "fantome".into(), channel: JEUX }).await;
    expect_notice(&mut admin, "n'existe pas").await;
    assert!(c1.no_ctl(|c| matches!(c, Control::UserMoved { .. })).await);

    // L'administrateur envoie tout le rôle dans un salon : ceux qui y sont déjà ne sont pas comptés ; Bob (sans rôle) reste.
    admin.send_ctl(Control::MoveGroup { group: "commissaire".into(), channel: JEUX }).await;
    let mut seen = std::collections::BTreeSet::new();
    while seen.len() < 2 {
        match bob.expect_ctl(|c| matches!(c, Control::UserMoved { channel: JEUX, .. })).await {
            Some(Control::UserMoved { session, .. }) => seen.insert(session),
            _ => panic!("deux déplacements attendus, vus : {seen:?}"),
        };
    }
    assert_eq!(seen, [c1.session, c3.session].into_iter().collect());
    expect_notice(&mut c1, "root t'a déplacé").await;
    expect_notice(&mut admin, "2 personnes déplacées").await;
    let (c1s, c2s, c3s, bobs) = (c1.session, c2.session, c3.session, bob.session);
    assert!(bob.no_ctl(move |c| matches!(c, Control::UserMoved { session, .. } if *session == c2s || *session == bobs)).await, "c2 était déjà là, Bob n'a pas de rôle");

    // Même vers un salon réservé (« Direction de course ») : un administrateur décide.
    admin.send_ctl(Control::MoveGroup { group: "commissaire".into(), channel: DIRECTION }).await;
    let mut seen = std::collections::BTreeSet::new();
    while seen.len() < 3 {
        match bob.expect_ctl(|c| matches!(c, Control::UserMoved { channel: DIRECTION, .. })).await {
            Some(Control::UserMoved { session, .. }) => seen.insert(session),
            _ => panic!("trois déplacements attendus, vus : {seen:?}"),
        };
    }
    assert_eq!(seen, [c1s, c2s, c3s].into_iter().collect(), "même vers un salon réservé");

    // Un directeur peut déplacer ce rôle (rang inférieur), mais pas un rôle de rang supérieur ou égal.
    dir.send_ctl(Control::MoveGroup { group: "commissaire".into(), channel: GENERAL }).await;
    expect_notice(&mut dir, "3 personnes déplacées").await;
    dir.send_ctl(Control::MoveGroup { group: "admin".into(), channel: JEUX }).await;
    expect_notice(&mut dir, "ignorée").await;
    let admin_session = admin.session;
    assert!(bob.no_ctl(move |c| matches!(c, Control::UserMoved { session, .. } if *session == admin_session)).await);

    // Rôle sans personne en ligne : message clair.
    admin.send_ctl(Control::MoveGroup { group: "directeur".into(), channel: JEUX }).await;
    assert!(bob.expect_ctl(moved_to(dir.session, JEUX)).await.is_some());
    let lone = start_with(config_with_roles()).await;
    let mut lone_admin = join_as(&lone, &id(1), "root", GENERAL, &mint_token(&lone, "admin")).await;
    lone_admin.send_ctl(Control::MoveGroup { group: "commissaire".into(), channel: JEUX }).await;
    expect_notice(&mut lone_admin, "Personne").await;
}

#[tokio::test]
async fn a_user_can_rename_himself_unless_an_admin_imposed_the_name() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut bob = join_as(&srv, &id(2), "bob", GENERAL, "").await;
    let bob_s = bob.session;
    let renamed = |s: u32, n: &'static str| move |c: &Control| matches!(c, Control::UserRenamed { session, nick } if *session == s && nick == n);

    bob.send_ctl(Control::SetNick { nick: "Bobby".into() }).await;
    assert!(admin.expect_ctl(renamed(bob_s, "Bobby")).await.is_some());
    // Nom invalide ou inchangé : rien de diffusé.
    bob.send_ctl(Control::SetNick { nick: "   ".into() }).await;
    expect_notice(&mut bob, "invalide").await;
    bob.send_ctl(Control::SetNick { nick: "Bobby".into() }).await;
    assert!(admin.no_ctl(|c| matches!(c, Control::UserRenamed { .. })).await);

    // Trop de changements d'affilée : limité (3 par minute ; le premier compte déjà).
    bob.send_ctl(Control::SetNick { nick: "B2".into() }).await;
    bob.send_ctl(Control::SetNick { nick: "B3".into() }).await;
    bob.send_ctl(Control::SetNick { nick: "B4".into() }).await;
    expect_notice(&mut bob, "trop souvent").await;
    assert!(admin.expect_ctl(renamed(bob_s, "B3")).await.is_some());

    // Le nouveau pseudo est retenu pour la prochaine connexion... sauf si un administrateur en a imposé un.
    admin.send_ctl(Control::Rename { session: bob_s, nick: "Imposé".into() }).await;
    assert!(bob.expect_ctl(renamed(bob_s, "Imposé")).await.is_some());
    bob.send_ctl(Control::SetNick { nick: "Libre".into() }).await;
    expect_notice(&mut bob, "imposé").await;
}

#[tokio::test]
async fn avatars_travel_in_chunks_are_checked_and_vanish_with_their_owner() {
    use riftcom_protocol::{avatar_hash, AVATAR_CHUNK, MAX_AVATAR, NO_AVATAR};
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut dir = join_as(&srv, &id(2), "dir", GENERAL, &mint_token(&srv, "directeur")).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let bob_s = bob.session;

    // Une « image » PNG de 30 Ko : bien plus de morceaux que la fenêtre d'envoi (32).
    let mut img = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    img.extend((0..30_000u32).map(|i| (i * 7 % 251) as u8));
    assert!(img.len() / AVATAR_CHUNK > 32);
    let hash = avatar_hash(&img);
    let mut burst = vec![Control::AvatarUpload { size: img.len() as u32 }];
    burst.extend(img.chunks(AVATAR_CHUNK).map(|ch| Control::AvatarChunk { data: ch.to_vec() }));
    bob.send_ctl_burst(burst).await;
    assert!(admin.expect_ctl(|c| matches!(c, Control::UserAvatar { session, hash: h } if *session == bob_s && *h == hash)).await.is_some());

    // Les autres demandent l'image, reçoivent en-tête puis morceaux, et retrouvent exactement les mêmes octets.
    admin.send_ctl(Control::AvatarRequest { hash }).await;
    let Some(Control::AvatarData { hash: h, size }) = admin.expect_ctl(|c| matches!(c, Control::AvatarData { .. })).await else { panic!("en-tête attendu") };
    assert_eq!((h, size as usize), (hash, img.len()));
    let mut got = Vec::new();
    while got.len() < img.len() {
        match admin.expect_ctl(|c| matches!(c, Control::AvatarChunk { .. })).await {
            Some(Control::AvatarChunk { data }) => got.extend(data),
            _ => panic!("morceau manquant après {} octets", got.len()),
        }
    }
    assert_eq!(got, img);

    // Quelqu'un qui arrive ensuite apprend l'avatar existant dès l'état initial.
    let late = join(&srv, "late", GENERAL).await;
    assert!(late.snapshot.iter().any(|c| matches!(c, Control::UserAvatar { session, hash: h } if *session == bob_s && *h == hash)));

    // Refus : trop gros, mauvais format (SVG), trop de données ; et une demande d'empreinte inconnue ne donne rien.
    let mut carl = join(&srv, "carl", GENERAL).await;
    carl.send_ctl(Control::AvatarUpload { size: (MAX_AVATAR + 1) as u32 }).await;
    expect_notice(&mut carl, "refusé").await;
    carl.send_ctl(Control::AvatarUpload { size: 200 }).await;
    carl.send_ctl(Control::AvatarChunk { data: b"<svg xmlns='http://www.w3.org/2000/svg'>".iter().chain([b' '; 200].iter()).take(200).copied().collect() }).await;
    expect_notice(&mut carl, "PNG, JPEG et WebP").await;
    admin.send_ctl(Control::AvatarRequest { hash: [5; 16] }).await;
    assert!(admin.no_ctl(|c| matches!(c, Control::AvatarData { .. })).await);

    // Modération : un directeur (rename_users, rang supérieur à Bob) retire l'avatar ; il ne peut pas toucher un admin.
    dir.send_ctl(Control::AvatarRemove { session: bob_s }).await;
    assert!(admin.expect_ctl(|c| matches!(c, Control::UserAvatar { session, hash } if *session == bob_s && *hash == NO_AVATAR)).await.is_some());
    expect_notice(&mut bob, "retiré ton avatar").await;
    bob.send_ctl(Control::AvatarRemove { session: admin.session }).await;
    expect_notice(&mut bob, "permission").await;

    // Après le retrait, l'image n'est plus servie ; un avatar disparaît aussi quand son propriétaire part.
    admin.send_ctl(Control::AvatarRequest { hash }).await;
    assert!(admin.no_ctl(|c| matches!(c, Control::AvatarData { .. })).await);
}

#[tokio::test]
async fn banned_people_are_listed_and_can_be_unbanned() {
    let srv = start_with(config_with_roles()).await;
    let mut director = join_as(&srv, &id(1), "directeur", GENERAL, &mint_token(&srv, "directeur")).await;
    let mut plain = join(&srv, "simple", GENERAL).await;
    let victim = id(2);
    let mut v = join_as(&srv, &victim, "victime", GENERAL, "").await;
    director.send_ctl(Control::Ban { session: v.session, reason: "Insultes".into() }).await;
    assert!(v.expect_ctl(|c| matches!(c, Control::Kicked { .. })).await.is_some());
    expect_notice(&mut director, "banni").await;

    // Sans la permission « ban » : refusé, rien n'est envoyé.
    plain.send_ctl(Control::BanListRequest).await;
    expect_notice(&mut plain, "permission").await;
    plain.send_ctl(Control::Unban { uid: 1 }).await;
    expect_notice(&mut plain, "permission").await;

    // La liste contient la personne, son motif et l'auteur.
    director.send_ctl(Control::BanListRequest).await;
    let Some(Control::BanEntry(e)) = director.expect_ctl(|c| matches!(c, Control::BanEntry(_))).await else { panic!("entrée attendue") };
    assert_eq!((e.nick.as_str(), e.reason.as_str(), e.by.as_str()), ("victime", "Insultes", "directeur"));
    assert!(director.expect_ctl(|c| matches!(c, Control::BanListEnd)).await.is_some());

    // Mauvais identifiant : message clair. Bon identifiant : débanni, liste vide renvoyée, la personne peut revenir.
    director.send_ctl(Control::Unban { uid: e.uid ^ 1 }).await;
    expect_notice(&mut director, "pas (ou plus) bannie").await;
    assert!(director.expect_ctl(|c| matches!(c, Control::BanListEnd)).await.is_some());
    director.send_ctl(Control::Unban { uid: e.uid }).await;
    expect_notice(&mut director, "n'est plus banni").await;
    assert!(director.no_ctl(|c| matches!(c, Control::BanEntry(_))).await, "plus personne dans la liste");
    assert!(matches!(try_join_with(&srv, &victim, "victime", GENERAL, "pw", "").await, JoinResult::Ok(_)));
}

// ------------------------------------------------------------------ API : clés de privilège, export / import des salons

async fn receive_doc(c: &mut Client) -> String {
    let Some(Control::DocBegin { kind, size }) = c.expect_ctl(|x| matches!(x, Control::DocBegin { .. })).await else { panic!("DocBegin attendu") };
    assert_eq!(kind, riftcom_protocol::DOC_CHANNELS);
    let mut buf = Vec::new();
    while buf.len() < size as usize {
        let Some(Control::DocChunk { data }) = c.expect_ctl(|x| matches!(x, Control::DocChunk { .. })).await else { panic!("morceau manquant") };
        buf.extend(data);
    }
    assert_eq!(buf.len(), size as usize);
    String::from_utf8(buf).unwrap()
}

async fn send_doc(c: &mut Client, text: &str, replace: bool) {
    c.send_ctl(Control::ChannelsImportBegin { size: text.len() as u32, replace }).await;
    let chunks: Vec<Control> = text.as_bytes().chunks(riftcom_protocol::DOC_CHUNK).map(|ch| Control::DocChunk { data: ch.to_vec() }).collect();
    c.send_ctl_burst(chunks).await;
}

async fn import_result(c: &mut Client) -> (bool, String) {
    match c.expect_ctl(|x| matches!(x, Control::ChannelsImportResult { .. })).await {
        Some(Control::ChannelsImportResult { ok, text }) => (ok, text),
        _ => panic!("résultat d'import attendu"),
    }
}

#[tokio::test]
async fn an_admin_creates_privilege_keys_from_the_client_and_each_works_once() {
    let srv = start_with(config_with_roles()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut bob = join_as(&srv, &id(2), "bob", GENERAL, "").await;

    // Sans la permission : refusé.
    bob.send_ctl(Control::TokenCreate { group: "commissaire".into() }).await;
    expect_notice(&mut bob, "permission").await;
    // Un rôle inconnu, ou égal / supérieur au sien : refusé.
    admin.send_ctl(Control::TokenCreate { group: "fantome".into() }).await;
    expect_notice(&mut admin, "n'existe pas").await;
    admin.send_ctl(Control::TokenCreate { group: "admin".into() }).await;
    expect_notice(&mut admin, "inférieur").await;
    // Un rôle plus bas : la clé arrive, à lui seul, en clair.
    admin.send_ctl(Control::TokenCreate { group: "commissaire".into() }).await;
    let Some(Control::TokenCreated { group, token }) = admin.expect_ctl(|c| matches!(c, Control::TokenCreated { .. })).await else { panic!("clé attendue") };
    assert_eq!(group, "commissaire");
    assert!(token.0.starts_with("RFC-"), "{}", token.0);
    assert!(bob.no_ctl(|c| matches!(c, Control::TokenCreated { .. })).await);

    // La clé donne le rôle, une seule fois.
    let JoinResult::Ok(mut carol) = try_join_with(&srv, &id(3), "carol", GENERAL, "pw", &token.0).await else { panic!("la clé doit être acceptée") };
    let mut groups = None;
    while let Some(c) = carol.next_ctl().await {
        if let Control::UserJoined(u) = &c {
            if u.session == carol.session {
                groups = Some(u.groups.clone());
            }
        }
        if matches!(c, Control::Synced { .. }) {
            break;
        }
    }
    assert_eq!(groups, Some(vec!["commissaire".to_string()]));
    assert!(matches!(try_join_with(&srv, &id(4), "dave", GENERAL, "pw", &token.0).await, JoinResult::Denied(DenyReason::BadToken)), "usage unique");
}

#[tokio::test]
async fn channels_are_exported_and_imported_as_json_all_or_nothing() {
    let dir = temp_dir("api");
    let path = dir.join("channels.json");
    let srv = start_with(Config { channels_path: Some(path.clone()), ..config_with_roles() }).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    let mut bob = join_as(&srv, &id(2), "bob", GENERAL, "").await;

    // Export : le format du fichier des salons, sans mots de passe par défaut.
    admin.send_ctl(Control::ChannelsExportRequest { passwords: false }).await;
    let exported = receive_doc(&mut admin).await;
    assert!(riftcom_server::channels::parse(&exported).is_ok());
    assert!(exported.contains("Équipe A") && exported.contains("Lobby"));
    // Sans la permission : ni export ni import.
    bob.send_ctl(Control::ChannelsExportRequest { passwords: false }).await;
    expect_notice(&mut bob, "permission").await;
    send_doc(&mut bob, &exported, false).await;
    let (ok, text) = import_result(&mut bob).await;
    assert!(!ok && text.contains("permission"));

    // Fusion : on ajoute un arbre (sans numéros), les salons existants restent.
    let add = r#"{"version":1,"channels":[
        {"name":"Course","access":{"groups":["commissaire"]},"children":[{"name":"Stand A","max_users":4,"bitrate_kbps":96},{"name":"Stand B"}]},
        {"name":"Jeux","bitrate_kbps":96,"children":[{"name":"Équipe C"}]}]}"#;
    send_doc(&mut admin, add, false).await;
    // Les diffusions arrivent avant le résultat (qui clôt l'opération).
    let added = admin.expect_ctl(|c| matches!(c, Control::ChannelAdded(i) if i.name == "Stand A")).await;
    assert!(matches!(added, Some(Control::ChannelAdded(i)) if i.max_users == 4 && i.bitrate_kbps == 96));
    let access = admin.expect_ctl(|c| matches!(c, Control::ChannelAccess { groups, .. } if groups == &vec!["commissaire".to_string()])).await;
    assert!(access.is_some(), "les administrateurs apprennent quels rôles ont accès");
    let (ok, text) = import_result(&mut admin).await;
    assert!(ok, "{text}");
    assert!(text.contains("4 salon(s) créé(s)") && text.contains("0 supprimé"), "{text}");
    admin.send_ctl(Control::ChannelsExportRequest { passwords: false }).await;
    let after = receive_doc(&mut admin).await;
    assert!(after.contains("Lobby") && after.contains("Course") && after.contains("Stand B") && after.contains("Équipe C"));
    assert!(std::fs::read_to_string(&path).unwrap().contains("Stand B"), "enregistré sur le disque");

    // Tout ou rien : un rôle inconnu fait refuser tout le fichier.
    let bad = r#"{"version":1,"channels":[{"name":"Nouveau"},{"name":"Secret","access":{"groups":["fantome"]}}]}"#;
    send_doc(&mut admin, bad, true).await;
    let (ok, text) = import_result(&mut admin).await;
    assert!(!ok && text.contains("fantome") && text.contains("rien n'a été modifié"), "{text}");
    admin.send_ctl(Control::ChannelsExportRequest { passwords: false }).await;
    assert_eq!(receive_doc(&mut admin).await, after, "rien n'a changé");
    send_doc(&mut admin, "{pas du json", false).await;
    assert!(!import_result(&mut admin).await.0);

    // Mot de passe en clair dans le fichier : haché sur le disque, jamais exporté sans demande.
    let pw = r#"{"version":1,"channels":[{"name":"Staff","access":{"password":"sesame"}}]}"#;
    send_doc(&mut admin, pw, false).await;
    assert!(import_result(&mut admin).await.0);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.contains("pbkdf2-sha256$") && !on_disk.contains("sesame"));
    admin.send_ctl(Control::ChannelsExportRequest { passwords: false }).await;
    assert!(!receive_doc(&mut admin).await.contains("pbkdf2"));
    admin.send_ctl(Control::ChannelsExportRequest { passwords: true }).await;
    let full = receive_doc(&mut admin).await;
    assert!(full.contains("pbkdf2"));

    // Remplacement : ce qui n'est pas dans le fichier disparaît, les occupants rejoignent le salon d'arrivée, le mot de passe est gardé.
    bob.send_ctl(setch(4)).await; // Équipe A
    let _ = admin.expect_ctl(|c| matches!(c, Control::UserMoved { channel: 4, .. })).await;
    let keep = r#"{"version":1,"channels":[{"name":"Lobby"},{"name":"Général"},{"name":"Staff"}]}"#;
    send_doc(&mut admin, keep, true).await;
    let moved = admin.expect_ctl(|c| matches!(c, Control::UserMoved { channel: 1, .. })).await;
    assert!(matches!(moved, Some(Control::UserMoved { session, .. }) if session == bob.session), "Bob est renvoyé au salon d'arrivée");
    let (ok, text) = import_result(&mut admin).await;
    assert!(ok && text.contains("0 salon(s) créé(s)") && text.contains("supprimé"), "{text}");
    admin.send_ctl(Control::ChannelsExportRequest { passwords: true }).await;
    let last = receive_doc(&mut admin).await;
    assert!(last.contains("Staff") && last.contains("pbkdf2"), "le mot de passe du salon Staff est conservé");
    assert!(!last.contains("Équipe A") && !last.contains("Course"));

    // Aller-retour : réimporter son propre export ne change rien.
    send_doc(&mut admin, &last, true).await;
    let (ok, text) = import_result(&mut admin).await;
    assert!(ok && text.contains("0 salon(s) créé(s), 0 mis à jour, 0 supprimé(s)"), "{text}");
}

#[tokio::test]
async fn the_welcome_message_is_shown_on_arrival_needs_a_permission_and_survives_a_restart() {
    let dir = temp_dir("welcome");
    let file = dir.join("welcome.json");
    let mut cfg = with_password("pw");
    cfg.welcome_path = Some(file.clone());
    let srv = start_with(cfg.clone()).await;
    let mut admin = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    assert!(admin.snapshot.iter().any(|c| matches!(c, Control::Welcome { text, .. } if text.is_empty())), "aucun message au départ");
    let mut bob = join(&srv, "bob", GENERAL).await;

    bob.send_ctl(Control::SetWelcome { popup: false, text: "pirate".into() }).await;
    expect_notice(&mut bob, "permission").await;
    let text = "Bienvenue {pseudo} !\nBriefing à 21 h.";
    admin.send_ctl(Control::SetWelcome { popup: true, text: text.into() }).await;
    let is_new = |c: &Control| matches!(c, Control::Welcome { popup: true, text: t } if t == text);
    assert!(admin.expect_ctl(is_new).await.is_some(), "l'éditeur reçoit la nouvelle version");
    assert!(bob.no_ctl(|c| matches!(c, Control::Welcome { popup: true, .. })).await, "les personnes présentes ne sont pas dérangées");
    let zoe = join(&srv, "zoe", GENERAL).await;
    assert!(zoe.snapshot.iter().any(is_new), "montré à l'arrivée");
    admin.send_ctl(Control::SetWelcome { popup: false, text: "a\u{7}b".into() }).await;
    expect_notice(&mut admin, "refusé").await;

    // Relu au redémarrage ; un fichier abîmé n'empêche pas le serveur de démarrer.
    let again = start_with(cfg.clone()).await;
    let max = join(&again, "max", GENERAL).await;
    assert!(max.snapshot.iter().any(is_new));
    std::fs::write(&file, "{ cassé").unwrap();
    let broken = start_with(cfg).await;
    let lea = join(&broken, "lea", GENERAL).await;
    assert!(lea.snapshot.iter().any(|c| matches!(c, Control::Welcome { text, .. } if text.is_empty())));
}

fn profile_of(c: &Client) -> riftcom_protocol::ServerProfile {
    c.snapshot.iter().find_map(|c| if let Control::ServerProfile(p) = c { Some(p.clone()) } else { None }).expect("présentation envoyée à la connexion")
}

async fn send_server_image(c: &mut Client, kind: u8, data: &[u8]) {
    c.send_ctl(Control::ServerImageUpload { kind, size: data.len() as u32 }).await;
    for chunk in data.chunks(riftcom_protocol::AVATAR_CHUNK) {
        c.send_ctl(Control::AvatarChunk { data: chunk.to_vec() }).await;
    }
}

#[tokio::test]
async fn the_server_profile_needs_a_permission_reaches_everyone_and_survives_a_restart() {
    use riftcom_protocol::{avatar_hash, IMAGE_BANNER, IMAGE_ICON, NO_AVATAR};
    let dir = temp_dir("profile");
    let mut cfg = config_with_roles();
    cfg.profile_path = Some(dir.join("profile.json"));
    let srv = start_with(cfg.clone()).await;
    let mut bob = join(&srv, "bob", GENERAL).await;
    let p = profile_of(&bob);
    assert_eq!((p.name.as_str(), p.icon, p.slots, p.reserved), ("", NO_AVATAR, 512, 0));
    let set = |name: &str, link: &str, slots, reserved| Control::SetServerProfile { name: name.into(), link: link.into(), slots, reserved };
    bob.send_ctl(set("Pirate", "", 10, 0)).await;
    expect_notice(&mut bob, "permission").await;
    bob.send_ctl(Control::ServerImageUpload { kind: IMAGE_ICON, size: 100 }).await;
    expect_notice(&mut bob, "permission").await;

    let mut root = join_as(&srv, &id(1), "root", GENERAL, &mint_token(&srv, "admin")).await;
    for (link, slots, reserved) in [("javascript:alert(1)", 10, 0), ("", 1, 0), ("", 513, 0), ("", 10, 10)] {
        root.send_ctl(set("Sprint", link, slots, reserved)).await;
        expect_notice(&mut root, "refusée").await;
    }
    root.send_ctl(set("Courses sprint", "https://exemple.org/", 32, 2)).await;
    bob.expect_ctl(|c| matches!(c, Control::ServerProfile(p) if p.name == "Courses sprint" && p.slots == 32 && p.reserved == 2)).await.expect("diffusée");

    let png = |n: usize| [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], &(0..n).map(|i| (i * 7 + n) as u8).collect::<Vec<_>>()].concat();
    let (icon, banner) = (png(1500), png(4000));
    send_server_image(&mut root, IMAGE_ICON, &icon).await;
    bob.expect_ctl(|c| matches!(c, Control::ServerProfile(p) if p.icon == avatar_hash(&icon))).await.expect("icône annoncée");
    send_server_image(&mut root, IMAGE_BANNER, &banner).await;
    bob.expect_ctl(|c| matches!(c, Control::ServerProfile(p) if p.banner == avatar_hash(&banner))).await.expect("bannière annoncée");
    send_server_image(&mut root, IMAGE_ICON, &[b'x'; 200]).await;
    expect_notice(&mut root, "PNG").await;
    // Un avatar envoyé juste après n'est pas pris pour une image du serveur.
    root.send_ctl(Control::AvatarUpload { size: icon.len() as u32 }).await;
    for chunk in icon.chunks(riftcom_protocol::AVATAR_CHUNK) {
        root.send_ctl(Control::AvatarChunk { data: chunk.to_vec() }).await;
    }
    bob.expect_ctl(|c| matches!(c, Control::UserAvatar { session, .. } if *session == root.session)).await.expect("avatar");
    // L'image se télécharge comme un avatar.
    bob.send_ctl(Control::AvatarRequest { hash: avatar_hash(&banner) }).await;
    let mut got = Vec::new();
    while got.len() < banner.len() {
        if let Some(Control::AvatarChunk { data }) = bob.expect_ctl(|c| matches!(c, Control::AvatarChunk { .. })).await {
            got.extend(data);
        } else {
            panic!("bannière incomplète : {} octets", got.len());
        }
    }
    assert_eq!(got, banner);

    // Redémarrage : tout est là. Puis l'icône se retire.
    let again = start_with(cfg).await;
    let max = join(&again, "max", GENERAL).await;
    let p = profile_of(&max);
    assert_eq!((p.name.as_str(), p.icon, p.banner, p.slots), ("Courses sprint", avatar_hash(&icon), avatar_hash(&banner), 32));
    root.send_ctl(Control::ServerImageUpload { kind: IMAGE_ICON, size: 0 }).await;
    bob.expect_ctl(|c| matches!(c, Control::ServerProfile(p) if p.icon == NO_AVATAR)).await.expect("icône retirée");
}

#[tokio::test]
async fn slots_and_reserved_slots_are_enforced_without_wasting_a_key() {
    let dir = temp_dir("slots");
    std::fs::write(dir.join("profile.json"), r#"{"slots":3,"reserved":1}"#).unwrap();
    let mut cfg = config_with_roles();
    cfg.profile_path = Some(dir.join("profile.json"));
    cfg.groups.groups.push(Group { name: "vip".into(), display: "VIP".into(), color: "#112233".into(), priority: 5, permissions: ["reserved_slot".to_string()].into() });
    let srv = start_with(cfg).await;
    let (ana, leo, vip) = (id(21), id(22), id(23));
    let _a = join_as(&srv, &ana, "ana", LOBBY, "").await;
    let l = join_as(&srv, &leo, "leo", LOBBY, "").await;
    let full = |r: JoinResult| matches!(r, JoinResult::Denied(DenyReason::ServerFull));
    assert!(full(try_join_with(&srv, &id(24), "max", LOBBY, "pw", "").await), "il ne reste que la place réservée");
    // Une personne déjà là se reconnecte, même si tout est plein.
    let _a2 = join_as(&srv, &ana, "ana", LOBBY, "").await;
    let key = mint_token(&srv, "vip");
    let _v = join_as(&srv, &vip, "vip", LOBBY, &key).await;
    // Serveur vraiment plein : la clé d'un nouveau venu n'est pas usée.
    let key = mint_token(&srv, "vip");
    assert!(full(try_join_with(&srv, &id(25), "zoe", LOBBY, "pw", &key).await));
    l.send(&Message::Leave).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _z = join_as(&srv, &id(25), "zoe", LOBBY, &key).await;
}

/// Quelqu'un qui a le droit d'être connecté deux fois, ses deux connexions, et un témoin.
async fn doubled(ghost_after: Duration) -> (Started, Identity, Client, Client, Client) {
    let mut cfg = Config { ghost_after, ..config_with_whisper_roles() };
    cfg.groups.groups.push(Group { name: "double".into(), display: "Double".into(), color: "#112233".into(), priority: 5, permissions: ["double_connection".to_string()].into() });
    let srv = start_with(cfg).await;
    let watcher = join(&srv, "temoin", LOBBY).await;
    let me = id(9);
    let a = join_as(&srv, &me, "david", LOBBY, &mint_token(&srv, "double")).await;
    let b = join_as(&srv, &me, "david", LOBBY, "").await;
    (srv, me, a, b, watcher)
}

#[tokio::test]
async fn a_role_may_allow_two_connections_which_never_hear_each_other_twice() {
    let (srv, me, mut a, mut b, mut w) = doubled(Duration::from_secs(5)).await;
    assert!(a.no_ctl(|c| matches!(c, Control::Kicked { .. })).await, "la première connexion reste");
    // Même salon : je ne m'entends pas moi-même, les autres oui.
    a.voice(0, b"moi").await;
    assert!(matches!(w.recv().await, Some(Message::Voice { .. })));
    while let Some(m) = b.recv().await {
        assert!(!matches!(m, Message::Voice { .. }), "pas d'écho de ma propre voix");
    }
    // Un chuchotement qui vise mes deux connexions n'arrive qu'une fois ; casque coupé sur l'une, il va sur l'autre.
    let mut chief = join_as(&srv, &id(3), "chef", GENERAL, &mint_token(&srv, "relais")).await;
    chief.send_ctl(whisper(1, false, vec![WhisperTarget::User { session: a.session }, WhisperTarget::User { session: b.session }])).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    chief.whisper_voice(1, 0).await;
    assert!(a.recv_whisper().await.is_some() && b.recv_whisper().await.is_none());
    a.send_ctl(Control::SetState { muted: true, deafened: true }).await;
    b.expect_ctl(|c| matches!(c, Control::UserState { deafened: true, .. })).await.unwrap();
    chief.whisper_voice(1, 1).await;
    assert!(b.recv_whisper().await.is_some() && a.recv_whisper().await.is_none());
    // Le pseudo suit la personne.
    b.send_ctl(Control::SetNick { nick: "dave".into() }).await;
    for s in [a.session, b.session] {
        w.expect_ctl(|c| matches!(c, Control::UserRenamed { session, nick } if *session == s && nick == "dave")).await.expect("renommé partout");
    }
    // Une troisième en remplace une ; jamais plus de deux.
    let c = join_as(&srv, &me, "dave", LOBBY, "").await;
    let gone = w.expect_ctl(|c| matches!(c, Control::UserLeft { .. })).await.expect("une connexion fermée");
    assert!(matches!(gone, Control::UserLeft { session } if session == a.session || session == b.session) && c.session != 0);
}

#[tokio::test]
async fn silence_bans_and_a_lost_right_apply_to_both_connections() {
    let (srv, me, mut a, mut b, _w) = doubled(Duration::from_secs(5)).await;
    let mut admin = join_as(&srv, &id(1), "admin", LOBBY, &mint_token(&srv, "admin")).await;
    admin.send_ctl(Control::Silence { target: riftcom_protocol::SilenceTarget::User(b.session), on: true }).await;
    for s in [a.session, b.session] {
        admin.expect_ctl(|c| matches!(c, Control::Silenced { session, on: true } if *session == s)).await.expect("les deux au silence");
    }
    // Droit retiré : la première connexion reste, la deuxième se ferme.
    admin.send_ctl(Control::SetGroup { session: b.session, group: "double".into(), member: false }).await;
    let k = b.expect_ctl(|c| matches!(c, Control::Kicked { .. })).await.expect("deuxième connexion fermée");
    assert!(matches!(k, Control::Kicked { banned: false, .. }));
    assert!(a.no_ctl(|c| matches!(c, Control::Kicked { .. })).await);
    // Bannir ferme les deux.
    admin.send_ctl(Control::SetGroup { session: a.session, group: "double".into(), member: true }).await;
    a.expect_ctl(|c| matches!(c, Control::YouAre { groups, .. } if groups.len() == 1)).await.unwrap();
    let mut b = join_as(&srv, &me, "david", LOBBY, "").await;
    admin.send_ctl(Control::Ban { session: b.session, reason: String::new() }).await;
    for c in [&mut a, &mut b] {
        c.expect_ctl(|c| matches!(c, Control::Kicked { banned: true, .. })).await.expect("banni partout");
    }
}

#[tokio::test]
async fn after_a_cut_the_silent_ghost_goes_and_the_living_connection_stays() {
    let (srv, me, a, mut b, mut w) = doubled(Duration::from_millis(400)).await;
    // « a » se tait (coupure) ; « b » continue de donner signe de vie.
    for n in 0..6 {
        b.send(&Message::Ping { nonce: n }).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let c = join_as(&srv, &me, "david", LOBBY, "").await;
    w.expect_ctl(|m| matches!(m, Control::UserLeft { session } if *session == a.session)).await.expect("fantôme retiré");
    assert!(b.no_ctl(|m| matches!(m, Control::Kicked { .. })).await, "l'autre onglet reste connecté");
    // Tout se tait : aucune des deux n'est gardée.
    tokio::time::sleep(Duration::from_millis(600)).await;
    join_as(&srv, &me, "david", LOBBY, "").await;
    for s in [b.session, c.session] {
        w.expect_ctl(|m| matches!(m, Control::UserLeft { session } if *session == s)).await.expect("plus de fantôme");
    }
}
