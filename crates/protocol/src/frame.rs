//! Enveloppe UDP. Format commun : `magic(2) | version(1) | kind(1) | corps`, entiers en big-endian.
//!
//! - `ClientHello` (0x01) : clé éphémère du client, complétée de zéros jusqu'à `MIN_HELLO` octets
//!   pour que la réponse du serveur soit toujours plus petite que la requête (anti-amplification).
//! - `ServerHello` (0x02) : identifiant de session, clé éphémère du serveur, clé publique d'identité du serveur.
//! - `Data` (0x10) : `session(4) | compteur(8) | chiffré+étiquette`. L'en-tête de 16 octets est authentifié.

use crate::MAX_PACKET;

pub const MAGIC: [u8; 2] = *b"OV";
pub const VERSION: u8 = 10;
pub const MIN_HELLO: usize = 192;
/// Taille de l'en-tête d'un paquet `Data` (authentifié mais non chiffré).
pub const DATA_HEADER: usize = 16;

const K_CLIENT_HELLO: u8 = 0x01;
const K_SERVER_HELLO: u8 = 0x02;
const K_DATA: u8 = 0x10;
const K_VERSION_NOTICE: u8 = 0x03;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ClientHello,
    ServerHello,
    Data,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    TooShort,
    TooLarge,
    BadMagic,
    BadVersion(u8),
    UnknownKind(u8),
}

/// Lit l'en-tête commun sans rien interpréter d'autre.
pub fn kind(buf: &[u8]) -> Result<Kind, FrameError> {
    if buf.len() > MAX_PACKET {
        return Err(FrameError::TooLarge);
    }
    if buf.len() < 4 {
        return Err(FrameError::TooShort);
    }
    if buf[..2] != MAGIC {
        return Err(FrameError::BadMagic);
    }
    if buf[2] != VERSION {
        return Err(FrameError::BadVersion(buf[2]));
    }
    match buf[3] {
        K_CLIENT_HELLO => Ok(Kind::ClientHello),
        K_SERVER_HELLO => Ok(Kind::ServerHello),
        K_DATA => Ok(Kind::Data),
        k => Err(FrameError::UnknownKind(k)),
    }
}

/// Vrai si `buf` ressemble à un `ClientHello` d'une AUTRE version du protocole (même magic, même taille minimale).
/// Sert au serveur pour répondre « version incompatible » au lieu de rester silencieux.
pub fn is_foreign_hello(buf: &[u8]) -> bool {
    buf.len() >= MIN_HELLO && buf.len() <= MAX_PACKET && buf[..2] == MAGIC && buf[2] != VERSION && buf[3] == K_CLIENT_HELLO
}

/// Avis « version incompatible » : 4 octets (`magic | version du serveur | 0x03`), toujours plus petit que la requête.
pub fn encode_version_notice() -> [u8; 4] {
    [MAGIC[0], MAGIC[1], VERSION, K_VERSION_NOTICE]
}

/// Version du protocole annoncée par un serveur qui refuse notre version.
pub fn parse_version_notice(buf: &[u8]) -> Option<u8> {
    (buf.len() == 4 && buf[..2] == MAGIC && buf[3] == K_VERSION_NOTICE).then(|| buf[2])
}

pub fn encode_client_hello(eph: &[u8; 32]) -> Vec<u8> {
    let mut b = Vec::with_capacity(MIN_HELLO);
    b.extend_from_slice(&MAGIC);
    b.push(VERSION);
    b.push(K_CLIENT_HELLO);
    b.extend_from_slice(eph);
    b.resize(MIN_HELLO, 0);
    b
}

pub fn parse_client_hello(buf: &[u8]) -> Result<[u8; 32], FrameError> {
    if kind(buf)? != Kind::ClientHello {
        return Err(FrameError::UnknownKind(buf[3]));
    }
    if buf.len() < MIN_HELLO {
        return Err(FrameError::TooShort);
    }
    Ok(buf[4..36].try_into().unwrap())
}

pub fn encode_server_hello(session: u32, eph: &[u8; 32], static_pub: &[u8; 32]) -> Vec<u8> {
    let mut b = Vec::with_capacity(72);
    b.extend_from_slice(&MAGIC);
    b.push(VERSION);
    b.push(K_SERVER_HELLO);
    b.extend_from_slice(&session.to_be_bytes());
    b.extend_from_slice(eph);
    b.extend_from_slice(static_pub);
    b
}

pub fn parse_server_hello(buf: &[u8]) -> Result<(u32, [u8; 32], [u8; 32]), FrameError> {
    if kind(buf)? != Kind::ServerHello {
        return Err(FrameError::UnknownKind(buf[3]));
    }
    if buf.len() < 72 {
        return Err(FrameError::TooShort);
    }
    Ok((
        u32::from_be_bytes(buf[4..8].try_into().unwrap()),
        buf[8..40].try_into().unwrap(),
        buf[40..72].try_into().unwrap(),
    ))
}

pub fn data_header(session: u32, counter: u64) -> [u8; DATA_HEADER] {
    let mut h = [0u8; DATA_HEADER];
    h[..2].copy_from_slice(&MAGIC);
    h[2] = VERSION;
    h[3] = K_DATA;
    h[4..8].copy_from_slice(&session.to_be_bytes());
    h[8..16].copy_from_slice(&counter.to_be_bytes());
    h
}

/// Identifiant de session d'un paquet `Data` (sans le valider cryptographiquement).
pub fn peek_session(buf: &[u8]) -> Option<u32> {
    (kind(buf) == Ok(Kind::Data) && buf.len() >= DATA_HEADER + 16)
        .then(|| u32::from_be_bytes(buf[4..8].try_into().unwrap()))
}

pub fn parse_data_counter(buf: &[u8]) -> Option<u64> {
    (buf.len() >= DATA_HEADER).then(|| u64::from_be_bytes(buf[8..16].try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_roundtrips_and_is_padded() {
        let e = [7u8; 32];
        let h = encode_client_hello(&e);
        assert_eq!(h.len(), MIN_HELLO);
        assert_eq!(parse_client_hello(&h).unwrap(), e);
        assert_eq!(parse_client_hello(&h[..100]), Err(FrameError::TooShort));

        let s = encode_server_hello(9, &[1; 32], &[2; 32]);
        assert!(s.len() < MIN_HELLO, "la réponse doit être plus petite que la requête");
        assert_eq!(parse_server_hello(&s).unwrap(), (9, [1; 32], [2; 32]));
    }

    #[test]
    fn version_notice_is_small_and_only_for_foreign_hellos() {
        let n = encode_version_notice();
        assert!(n.len() < MIN_HELLO);
        assert_eq!(parse_version_notice(&n), Some(VERSION));
        assert_eq!(parse_version_notice(&n[..3]), None);
        assert_eq!(parse_version_notice(&[b'O', b'V', VERSION, 0x10]), None);

        let mut old = encode_client_hello(&[1; 32]);
        assert!(!is_foreign_hello(&old), "notre propre version n'est pas étrangère");
        old[2] = VERSION - 1;
        assert!(is_foreign_hello(&old));
        old[2] = VERSION + 1;
        assert!(is_foreign_hello(&old));
        assert!(!is_foreign_hello(&old[..100]), "trop court : pas de réponse (anti-amplification)");
        old[3] = 0x10;
        assert!(!is_foreign_hello(&old));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(kind(b""), Err(FrameError::TooShort));
        assert_eq!(kind(b"XX\x03\x01"), Err(FrameError::BadMagic));
        assert_eq!(kind(b"OV\x63\x01"), Err(FrameError::BadVersion(99)));
        assert_eq!(kind(&[b'O', b'V', VERSION, 0x63]), Err(FrameError::UnknownKind(0x63)));
        assert_eq!(kind(&vec![0u8; MAX_PACKET + 1]), Err(FrameError::TooLarge));
    }
}
