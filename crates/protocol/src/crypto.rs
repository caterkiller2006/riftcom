//! Cryptographie de Riftcom.
//!
//! Poignée de main (une aller-retour, puis les messages applicatifs chiffrés) :
//!
//! ```text
//! client                                        serveur (clé d'identité S, connue/épinglée du client)
//!   | -- ClientHello(E_c) ------------------------> |
//!   | <----------- ServerHello(session, E_s, S) --- |
//!   |  dh1 = DH(e_c, S)   dh2 = DH(e_c, E_s)        |  dh1 = DH(s, E_c)   dh2 = DH(x, E_c)
//!   |  clés = HKDF(dh1 || dh2, sel = H(E_c, E_s, S))|
//!   | -- Data(Join{pseudo, canal, mot de passe}) --> |   (chiffré : le mot de passe ne circule jamais en clair)
//!   | <------------------------ Data(JoinAck) ----- |
//! ```
//!
//! - `dh1` lie les clés à l'identité du serveur : seul le détenteur de `s` peut déchiffrer le `Join`
//!   et répondre. Le client doit comparer `S` à l'empreinte qu'il a épinglée.
//! - `dh2` (éphémère des deux côtés) apporte la confidentialité persistante.
//! - Une clé par sens ; nonce = compteur de 64 bits ; fenêtre anti-rejeu de 64 paquets.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::frame::{self, FrameError, Kind, DATA_HEADER};
use crate::message::{DecodeError, Message};

// Libellés hérités du nom d'origine (OpenVox) : ne pas les changer, ils font partie du protocole.
const LABEL: &[u8] = b"OpenVox v2 handshake";

fn random32() -> [u8; 32] {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("générateur aléatoire du système indisponible");
    b
}

/// Empreinte lisible d'une clé publique : 8 groupes de 4 hexadécimaux (128 bits).
pub fn fingerprint(public: &[u8; 32]) -> String {
    let d = Sha256::digest(public);
    let hex: String = d[..16].iter().map(|b| format!("{b:02X}")).collect();
    hex.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-")
}

#[derive(Debug, PartialEq, Eq)]
pub enum HandshakeError {
    Frame(FrameError),
    /// Clé publique de faible ordre : l'échange ne contribuerait à rien.
    WeakKey,
}

impl From<FrameError> for HandshakeError {
    fn from(e: FrameError) -> Self {
        HandshakeError::Frame(e)
    }
}

impl std::fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for HandshakeError {}

/// Les deux clés symétriques dérivées de la poignée de main.
#[derive(Clone)]
pub struct SessionKeys {
    pub c2s: [u8; 32],
    pub s2c: [u8; 32],
    /// Empreinte de la poignée de main, connue des deux côtés : liée à cette session précise.
    /// Le client la signe avec sa clé d'identité pour prouver qu'il la possède (anti-rejeu).
    pub transcript: [u8; 32],
}

fn derive(dh1: &[u8; 32], dh2: &[u8; 32], e_c: &[u8; 32], e_s: &[u8; 32], s: &[u8; 32]) -> SessionKeys {
    let mut h = Sha256::new();
    h.update(LABEL);
    h.update(e_c);
    h.update(e_s);
    h.update(s);
    let salt = h.finalize();
    let mut ikm = [0u8; 64];
    ikm[..32].copy_from_slice(dh1);
    ikm[32..].copy_from_slice(dh2);
    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut keys = SessionKeys { c2s: [0; 32], s2c: [0; 32], transcript: salt.into() };
    hk.expand(b"c2s", &mut keys.c2s).expect("32 octets : longueur valide");
    hk.expand(b"s2c", &mut keys.s2c).expect("32 octets : longueur valide");
    keys
}

// ---------------------------------------------------------------- identité du serveur

pub struct ServerIdentity {
    secret: StaticSecret,
    public: [u8; 32],
}

impl ServerIdentity {
    pub fn generate() -> Self {
        Self::from_bytes(random32())
    }

    pub fn from_bytes(secret: [u8; 32]) -> Self {
        let secret = StaticSecret::from(secret);
        let public = PublicKey::from(&secret).to_bytes();
        Self { secret, public }
    }

    /// Clé secrète (à stocker avec des droits restreints).
    pub fn secret_bytes(&self) -> [u8; 32] {
        self.secret.to_bytes()
    }

    pub fn public(&self) -> [u8; 32] {
        self.public
    }

    pub fn fingerprint(&self) -> String {
        fingerprint(&self.public)
    }

    /// Identifiant stable d'une personne **sur ce serveur**, dérivé de son identité (clé publique) et de la clé secrète du
    /// serveur : constant d'une connexion à l'autre, indépendant du pseudo, et différent sur chaque serveur (la même
    /// personne ne peut donc pas être suivie d'un serveur à l'autre à partir de cet identifiant).
    pub fn user_id(&self, identity: &[u8; 32]) -> u64 {
        let mut h = Sha256::new();
        h.update(b"openvox/user-id/v1");
        h.update(self.secret.to_bytes());
        h.update(identity);
        u64::from_be_bytes(h.finalize()[..8].try_into().unwrap())
    }

    /// Répond à un `ClientHello` : renvoie le datagramme `ServerHello` et le canal chiffré prêt à l'emploi.
    pub fn respond(&self, hello: &[u8], session: u32) -> Result<(Vec<u8>, Channel), HandshakeError> {
        let e_c = frame::parse_client_hello(hello)?;
        let x = StaticSecret::from(random32()); // éphémère du serveur
        let e_s = PublicKey::from(&x).to_bytes();
        let client_pub = PublicKey::from(e_c);
        let dh1 = self.secret.diffie_hellman(&client_pub);
        let dh2 = x.diffie_hellman(&client_pub);
        if !dh1.was_contributory() || !dh2.was_contributory() {
            return Err(HandshakeError::WeakKey);
        }
        let keys = derive(dh1.as_bytes(), dh2.as_bytes(), &e_c, &e_s, &self.public);
        let reply = frame::encode_server_hello(session, &e_s, &self.public);
        Ok((reply, Channel::server(&keys, session)))
    }
}

// ---------------------------------------------------------------- côté client

pub struct ClientHandshake {
    secret: StaticSecret,
    public: [u8; 32],
}

/// Ce que le client apprend du `ServerHello`.
pub struct ServerHelloInfo {
    /// Clé d'identité du serveur : à comparer avec l'empreinte épinglée AVANT d'envoyer le mot de passe.
    pub static_pub: [u8; 32],
    pub session: u32,
    pub keys: SessionKeys,
}

impl ClientHandshake {
    pub fn new() -> Self {
        let secret = StaticSecret::from(random32());
        let public = PublicKey::from(&secret).to_bytes();
        Self { secret, public }
    }

    pub fn hello(&self) -> Vec<u8> {
        frame::encode_client_hello(&self.public)
    }

    pub fn finish(&self, server_hello: &[u8]) -> Result<ServerHelloInfo, HandshakeError> {
        let (session, e_s, s) = frame::parse_server_hello(server_hello)?;
        let dh1 = self.secret.diffie_hellman(&PublicKey::from(s));
        let dh2 = self.secret.diffie_hellman(&PublicKey::from(e_s));
        if !dh1.was_contributory() || !dh2.was_contributory() {
            return Err(HandshakeError::WeakKey);
        }
        let keys = derive(dh1.as_bytes(), dh2.as_bytes(), &self.public, &e_s, &s);
        Ok(ServerHelloInfo { static_pub: s, session, keys })
    }
}

impl Default for ClientHandshake {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- canal chiffré

/// Fenêtre glissante anti-rejeu (64 paquets), comme IPsec / WireGuard.
#[derive(Default)]
pub struct ReplayWindow {
    highest: Option<u64>,
    bitmap: u64,
}

impl ReplayWindow {
    pub fn check(&self, counter: u64) -> bool {
        match self.highest {
            None => true,
            Some(h) if counter > h => true,
            Some(h) => {
                let d = h - counter;
                d < 64 && (self.bitmap >> d) & 1 == 0
            }
        }
    }

    pub fn commit(&mut self, counter: u64) {
        match self.highest {
            None => {
                self.highest = Some(counter);
                self.bitmap = 1;
            }
            Some(h) if counter > h => {
                let shift = counter - h;
                self.bitmap = if shift >= 64 { 0 } else { self.bitmap << shift };
                self.bitmap |= 1;
                self.highest = Some(counter);
            }
            Some(h) => {
                let d = h - counter;
                if d < 64 {
                    self.bitmap |= 1 << d;
                }
            }
        }
    }
}

fn nonce(counter: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_be_bytes());
    Nonce::from(n)
}

/// Chiffre les messages sortants. Utilisable depuis plusieurs threads : le compteur est atomique.
pub struct Sealer {
    cipher: ChaCha20Poly1305,
    session: u32,
    counter: AtomicU64,
}

impl Sealer {
    fn new(key: &[u8; 32], session: u32) -> Self {
        Self { cipher: ChaCha20Poly1305::new(key.into()), session, counter: AtomicU64::new(0) }
    }

    /// Produit un datagramme `Data` complet.
    pub fn seal(&self, msg: &Message) -> Vec<u8> {
        let counter = self.counter.fetch_add(1, Ordering::Relaxed);
        let header = frame::data_header(self.session, counter);
        let ct = self
            .cipher
            .encrypt(&nonce(counter), Payload { msg: &msg.encode(), aad: &header })
            .expect("le chiffrement ne peut pas échouer");
        let mut out = Vec::with_capacity(DATA_HEADER + ct.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&ct);
        out
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    Malformed,
    WrongSession,
    Replay,
    /// Étiquette d'authentification invalide : paquet falsifié, ou mauvaises clés.
    Auth,
    Decode(DecodeError),
}

/// Déchiffre et authentifie les messages entrants, en rejetant les rejeux.
pub struct Opener {
    cipher: ChaCha20Poly1305,
    session: u32,
    window: Mutex<ReplayWindow>,
}

impl Opener {
    fn new(key: &[u8; 32], session: u32) -> Self {
        Self { cipher: ChaCha20Poly1305::new(key.into()), session, window: Mutex::new(ReplayWindow::default()) }
    }

    pub fn open(&self, datagram: &[u8]) -> Result<Message, OpenError> {
        if frame::kind(datagram) != Ok(Kind::Data) || datagram.len() < DATA_HEADER + 16 {
            return Err(OpenError::Malformed);
        }
        let session = frame::peek_session(datagram).ok_or(OpenError::Malformed)?;
        if session != self.session {
            return Err(OpenError::WrongSession);
        }
        let counter = frame::parse_data_counter(datagram).ok_or(OpenError::Malformed)?;
        if !self.window.lock().unwrap_or_else(|e| e.into_inner()).check(counter) {
            return Err(OpenError::Replay);
        }
        let (header, ct) = datagram.split_at(DATA_HEADER);
        let plain = self
            .cipher
            .decrypt(&nonce(counter), Payload { msg: ct, aad: header })
            .map_err(|_| OpenError::Auth)?;
        // N'enregistre le compteur qu'après authentification : un faux paquet ne peut pas « brûler » la fenêtre.
        let mut w = self.window.lock().unwrap_or_else(|e| e.into_inner());
        if !w.check(counter) {
            return Err(OpenError::Replay); // deux threads ont reçu le même paquet
        }
        w.commit(counter);
        drop(w);
        Message::decode(&plain).map_err(OpenError::Decode)
    }
}

pub struct Channel {
    pub sealer: Sealer,
    pub opener: Opener,
    /// Empreinte de la poignée de main (identique des deux côtés) : sert à vérifier l'identité du client.
    pub transcript: [u8; 32],
}

impl Channel {
    pub fn client(keys: &SessionKeys, session: u32) -> Self {
        Self { sealer: Sealer::new(&keys.c2s, session), opener: Opener::new(&keys.s2c, session), transcript: keys.transcript }
    }

    pub fn server(keys: &SessionKeys, session: u32) -> Self {
        Self { sealer: Sealer::new(&keys.s2c, session), opener: Opener::new(&keys.c2s, session), transcript: keys.transcript }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Secret;

    fn pair() -> (ServerHelloInfo, Channel, Channel) {
        let id = ServerIdentity::generate();
        let hs = ClientHandshake::new();
        let (reply, server) = id.respond(&hs.hello(), 77).unwrap();
        let info = hs.finish(&reply).unwrap();
        assert_eq!(info.static_pub, id.public());
        assert_eq!(info.session, 77);
        let client = Channel::client(&info.keys, info.session);
        (info, client, server)
    }

    #[test]
    fn user_ids_are_stable_per_server_and_not_linkable_across_servers() {
        let (a, b) = (ServerIdentity::generate(), ServerIdentity::generate());
        let (alice, bob) = ([1u8; 32], [2u8; 32]);
        assert_eq!(a.user_id(&alice), a.user_id(&alice), "stable");
        assert_ne!(a.user_id(&alice), a.user_id(&bob), "une personne = un identifiant");
        assert_ne!(a.user_id(&alice), b.user_id(&alice), "autre serveur = autre identifiant");
        // Même serveur retrouvé depuis sa clé enregistrée : mêmes identifiants.
        assert_eq!(a.user_id(&alice), ServerIdentity::from_bytes(a.secret_bytes()).user_id(&alice));
    }

    #[test]
    fn both_sides_talk_to_each_other() {
        let (_, c, s) = pair();
        let join = Message::Join { nick: "a".into(), channel: 3, password: Secret("pw".into()), identity: [5; 32], signature: [6; 64], token: Secret(String::new()) };
        assert_eq!(s.opener.open(&c.sealer.seal(&join)).unwrap(), join);
        let ack = Message::JoinAck { session: 77 };
        assert_eq!(c.opener.open(&s.sealer.seal(&ack)).unwrap(), ack);
    }

    #[test]
    fn both_sides_share_a_transcript_that_is_unique_per_session() {
        let id = ServerIdentity::generate();
        let hs = ClientHandshake::new();
        let (reply, server) = id.respond(&hs.hello(), 1).unwrap();
        let info = hs.finish(&reply).unwrap();
        assert_eq!(server.transcript, info.keys.transcript, "même valeur des deux côtés");
        let hs2 = ClientHandshake::new();
        let (reply2, _s2) = id.respond(&hs2.hello(), 1).unwrap();
        let info2 = hs2.finish(&reply2).unwrap();
        assert_ne!(info.keys.transcript, info2.keys.transcript, "chaque session a son empreinte");
        assert_ne!(info.keys.transcript, [0u8; 32]);
    }

    #[test]
    fn password_is_not_visible_on_the_wire() {
        let (_, c, _) = pair();
        let dg = c.sealer.seal(&Message::Join { nick: "alice".into(), channel: 0, password: Secret("hunter2hunter2".into()), identity: [5; 32], signature: [6; 64], token: Secret("OVX-TOPSECRET".into()) });
        let hay = String::from_utf8_lossy(&dg);
        assert!(!hay.contains("hunter2") && !hay.contains("alice") && !hay.contains("TOPSECRET"));
    }

    #[test]
    fn tampering_is_detected() {
        let (_, c, s) = pair();
        let mut dg = c.sealer.seal(&Message::Ping { nonce: 1 });
        let last = dg.len() - 1;
        dg[last] ^= 1;
        assert_eq!(s.opener.open(&dg), Err(OpenError::Auth));
        // En-tête falsifié (compteur) : l'en-tête est authentifié.
        let mut dg = c.sealer.seal(&Message::Ping { nonce: 1 });
        dg[15] ^= 1;
        assert_eq!(s.opener.open(&dg), Err(OpenError::Auth));
    }

    #[test]
    fn replays_and_old_packets_are_rejected() {
        let (_, c, s) = pair();
        let first = c.sealer.seal(&Message::Ping { nonce: 1 });
        assert!(s.opener.open(&first).is_ok());
        assert_eq!(s.opener.open(&first), Err(OpenError::Replay));
        // Déséquilibre de l'ordre d'arrivée : dans la fenêtre, accepté une fois.
        let a = c.sealer.seal(&Message::Ping { nonce: 2 });
        let b = c.sealer.seal(&Message::Ping { nonce: 3 });
        assert!(s.opener.open(&b).is_ok());
        assert!(s.opener.open(&a).is_ok());
        assert_eq!(s.opener.open(&a), Err(OpenError::Replay));
        // Trop ancien (hors fenêtre de 64).
        let old = c.sealer.seal(&Message::Ping { nonce: 4 });
        for i in 0..70 {
            assert!(s.opener.open(&c.sealer.seal(&Message::Ping { nonce: 100 + i })).is_ok());
        }
        assert_eq!(s.opener.open(&old), Err(OpenError::Replay));
    }

    #[test]
    fn forged_packet_does_not_burn_the_replay_window() {
        let (_, c, s) = pair();
        let good = c.sealer.seal(&Message::Ping { nonce: 1 });
        let mut forged = good.clone();
        let last = forged.len() - 1;
        forged[last] ^= 1;
        assert_eq!(s.opener.open(&forged), Err(OpenError::Auth));
        assert!(s.opener.open(&good).is_ok()); // le vrai paquet passe encore
    }

    #[test]
    fn directions_use_different_keys() {
        let (_, c, s) = pair();
        // Un paquet client->serveur renvoyé tel quel au client est refusé.
        let dg = c.sealer.seal(&Message::Ping { nonce: 1 });
        assert_eq!(c.opener.open(&dg), Err(OpenError::Auth));
        let _ = s;
    }

    #[test]
    fn impostor_server_cannot_read_or_answer() {
        // Le vrai serveur a l'identité S ; un imposteur répond au ClientHello avec SA clé S'.
        let real = ServerIdentity::generate();
        let fake = ServerIdentity::generate();
        let hs = ClientHandshake::new();
        let (reply, _fake_ch) = fake.respond(&hs.hello(), 5).unwrap();
        let info = hs.finish(&reply).unwrap();
        // Le client voit une clé différente de celle qu'il a épinglée -> il doit refuser.
        assert_ne!(info.static_pub, real.public());
        assert_ne!(fingerprint(&info.static_pub), real.fingerprint());
    }

    #[test]
    fn mitm_without_the_server_secret_cannot_decrypt() {
        // Un attaquant qui ne connaît que la clé PUBLIQUE de S ne peut pas dériver dh1.
        let id = ServerIdentity::generate();
        let hs = ClientHandshake::new();
        let (reply, _server) = id.respond(&hs.hello(), 1).unwrap();
        let info = hs.finish(&reply).unwrap();
        let client = Channel::client(&info.keys, 1);
        let dg = client.sealer.seal(&Message::Ping { nonce: 9 });
        // Canal d'un attaquant avec des clés fabriquées : échec d'authentification.
        let attacker = Channel::server(&SessionKeys { c2s: [1; 32], s2c: [2; 32], transcript: [0; 32] }, 1);
        assert_eq!(attacker.opener.open(&dg), Err(OpenError::Auth));
    }

    #[test]
    fn low_order_public_keys_are_rejected() {
        let id = ServerIdentity::generate();
        let hello = frame::encode_client_hello(&[0u8; 32]);
        assert!(matches!(id.respond(&hello, 1), Err(HandshakeError::WeakKey)));
    }

    #[test]
    fn fingerprint_format() {
        let f = fingerprint(&[3u8; 32]);
        assert_eq!(f.len(), 8 * 4 + 7);
        assert_eq!(f.matches('-').count(), 7);
        assert_ne!(f, fingerprint(&[4u8; 32]));
    }

    #[test]
    fn replay_window_edges() {
        let mut w = ReplayWindow::default();
        assert!(w.check(0));
        w.commit(0);
        assert!(!w.check(0));
        w.commit(1000);
        assert!(!w.check(900)); // hors fenêtre
        assert!(w.check(999));
        w.commit(999);
        assert!(!w.check(999));
    }
}
