//! Messages applicatifs. Ils n'existent jamais en clair sur le réseau :
//! ils sont placés dans la charge utile chiffrée d'un paquet `Data`.

pub const MAX_NICK: usize = 32;
pub const MAX_PASSWORD: usize = 128;
pub const MAX_TOKEN: usize = 64;

/// Chaîne sensible : n'apparaît jamais dans les `Debug` / journaux.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyReason {
    BadPassword = 1,
    ServerFull = 2,
    BadRequest = 3,
    /// L'identité de l'utilisateur est bannie de ce serveur.
    Banned = 4,
    /// La preuve de possession de la clé d'identité est invalide.
    BadIdentity = 5,
    /// Clé de privilège inconnue ou déjà utilisée.
    BadToken = 6,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Client -> serveur : première chose envoyée après la poignée de main.
    /// `identity` : clé publique Ed25519 de l'utilisateur ; `signature` : signature de l'empreinte de la poignée
    /// de main (voir `identity`) ; `token` : clé de privilège éventuelle (vide sinon).
    Join { nick: String, channel: u32, password: Secret, identity: [u8; 32], signature: [u8; 64], token: Secret },
    /// Serveur -> client : accepté, voici ton identifiant de session.
    JoinAck { session: u32 },
    /// Serveur -> client : refusé.
    Denied { reason: DenyReason },
    /// Voix (trame Opus), dans les deux sens. Le serveur remplace `speaker`
    /// par l'identifiant réel de l'émetteur avant de relayer.
    Voice { speaker: u32, seq: u32, payload: Vec<u8> },
    Leave,
    Ping { nonce: u64 },
    Pong { nonce: u64 },
    /// Voix chuchotée, client -> serveur : `slot` désigne un profil enregistré par `Control::SetWhisper`.
    WhisperVoice { slot: u8, seq: u32, payload: Vec<u8> },
    /// Voix chuchotée, serveur -> client. `forced` : annonce prioritaire, à jouer même casque coupé.
    WhisperedVoice { speaker: u32, seq: u32, forced: bool, payload: Vec<u8> },
    /// Flux de contrôle fiable (salons, chat, états) : `body` est un `Control` encodé.
    /// Retransmis tant qu'il n'est pas acquitté ; livré dans l'ordre.
    Reliable { seq: u32, body: Vec<u8> },
    /// Accusé cumulatif : tout ce qui précède `next` est bien reçu.
    Ack { next: u32 },
}

/// Un pseudo valide : non vide, 32 octets au plus, sans caractère de contrôle.
pub fn validate_nick(nick: &str) -> bool {
    !nick.is_empty() && nick.len() <= MAX_NICK && !nick.chars().any(char::is_control)
}

#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    TooShort,
    UnknownKind(u8),
    BadNick,
    BadPassword,
    BadReason(u8),
    BadText,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DecodeError {}

const K_JOIN: u8 = 1;
const K_JOIN_ACK: u8 = 2;
const K_DENIED: u8 = 3;
const K_VOICE: u8 = 4;
const K_LEAVE: u8 = 5;
const K_PING: u8 = 6;
const K_PONG: u8 = 7;
const K_RELIABLE: u8 = 8;
const K_ACK: u8 = 9;
const K_WHISPER_VOICE: u8 = 10;
const K_WHISPERED: u8 = 11;

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(32);
        match self {
            Message::Join { nick, channel, password, identity, signature, token } => {
                b.push(K_JOIN);
                let n = nick.as_bytes();
                let n = &n[..n.len().min(MAX_NICK)];
                b.push(n.len() as u8);
                b.extend_from_slice(n);
                b.extend_from_slice(&channel.to_be_bytes());
                let p = password.0.as_bytes();
                let p = &p[..p.len().min(MAX_PASSWORD)];
                b.push(p.len() as u8);
                b.extend_from_slice(p);
                b.extend_from_slice(identity);
                b.extend_from_slice(signature);
                let t = token.0.as_bytes();
                let t = &t[..t.len().min(MAX_TOKEN)];
                b.push(t.len() as u8);
                b.extend_from_slice(t);
            }
            Message::JoinAck { session } => {
                b.push(K_JOIN_ACK);
                b.extend_from_slice(&session.to_be_bytes());
            }
            Message::Denied { reason } => {
                b.push(K_DENIED);
                b.push(*reason as u8);
            }
            Message::Voice { speaker, seq, payload } => {
                b.push(K_VOICE);
                b.extend_from_slice(&speaker.to_be_bytes());
                b.extend_from_slice(&seq.to_be_bytes());
                b.extend_from_slice(payload);
            }
            Message::Leave => b.push(K_LEAVE),
            Message::Ping { nonce } => {
                b.push(K_PING);
                b.extend_from_slice(&nonce.to_be_bytes());
            }
            Message::Pong { nonce } => {
                b.push(K_PONG);
                b.extend_from_slice(&nonce.to_be_bytes());
            }
            Message::Reliable { seq, body } => {
                b.push(K_RELIABLE);
                b.extend_from_slice(&seq.to_be_bytes());
                b.extend_from_slice(body);
            }
            Message::Ack { next } => {
                b.push(K_ACK);
                b.extend_from_slice(&next.to_be_bytes());
            }
            Message::WhisperVoice { slot, seq, payload } => {
                b.push(K_WHISPER_VOICE);
                b.push(*slot);
                b.extend_from_slice(&seq.to_be_bytes());
                b.extend_from_slice(payload);
            }
            Message::WhisperedVoice { speaker, seq, forced, payload } => {
                b.push(K_WHISPERED);
                b.extend_from_slice(&speaker.to_be_bytes());
                b.extend_from_slice(&seq.to_be_bytes());
                b.push(*forced as u8);
                b.extend_from_slice(payload);
            }
        }
        b
    }

    pub fn decode(buf: &[u8]) -> Result<Message, DecodeError> {
        let (&kind, body) = buf.split_first().ok_or(DecodeError::TooShort)?;
        match kind {
            K_JOIN => {
                let (&len, rest) = body.split_first().ok_or(DecodeError::TooShort)?;
                let len = len as usize;
                if len > MAX_NICK {
                    return Err(DecodeError::BadNick);
                }
                if rest.len() < len + 4 + 1 {
                    return Err(DecodeError::TooShort);
                }
                let nick = std::str::from_utf8(&rest[..len]).map_err(|_| DecodeError::BadNick)?.to_owned();
                if nick.is_empty() || nick.chars().any(char::is_control) {
                    return Err(DecodeError::BadNick);
                }
                let channel = u32::from_be_bytes(rest[len..len + 4].try_into().unwrap());
                let plen = rest[len + 4] as usize;
                if plen > MAX_PASSWORD {
                    return Err(DecodeError::BadPassword);
                }
                let pstart = len + 5;
                let pbytes = rest.get(pstart..pstart + plen).ok_or(DecodeError::TooShort)?;
                let password = std::str::from_utf8(pbytes).map_err(|_| DecodeError::BadPassword)?.to_owned();
                let mut at = pstart + plen;
                let identity: [u8; 32] = rest.get(at..at + 32).ok_or(DecodeError::TooShort)?.try_into().unwrap();
                at += 32;
                let signature: [u8; 64] = rest.get(at..at + 64).ok_or(DecodeError::TooShort)?.try_into().unwrap();
                at += 64;
                let tlen = *rest.get(at).ok_or(DecodeError::TooShort)? as usize;
                if tlen > MAX_TOKEN {
                    return Err(DecodeError::BadText);
                }
                let tbytes = rest.get(at + 1..at + 1 + tlen).ok_or(DecodeError::TooShort)?;
                let token = std::str::from_utf8(tbytes).map_err(|_| DecodeError::BadText)?.to_owned();
                Ok(Message::Join { nick, channel, password: Secret(password), identity, signature, token: Secret(token) })
            }
            K_JOIN_ACK => Ok(Message::JoinAck { session: be_u32(body, 0)? }),
            K_DENIED => {
                let r = *body.first().ok_or(DecodeError::TooShort)?;
                let reason = match r {
                    1 => DenyReason::BadPassword,
                    2 => DenyReason::ServerFull,
                    3 => DenyReason::BadRequest,
                    4 => DenyReason::Banned,
                    5 => DenyReason::BadIdentity,
                    6 => DenyReason::BadToken,
                    other => return Err(DecodeError::BadReason(other)),
                };
                Ok(Message::Denied { reason })
            }
            K_VOICE => {
                let speaker = be_u32(body, 0)?;
                let seq = be_u32(body, 4)?;
                Ok(Message::Voice { speaker, seq, payload: body[8..].to_vec() })
            }
            K_LEAVE => Ok(Message::Leave),
            K_PING => Ok(Message::Ping { nonce: be_u64(body)? }),
            K_PONG => Ok(Message::Pong { nonce: be_u64(body)? }),
            K_RELIABLE => Ok(Message::Reliable { seq: be_u32(body, 0)?, body: body[4..].to_vec() }),
            K_ACK => Ok(Message::Ack { next: be_u32(body, 0)? }),
            K_WHISPER_VOICE => {
                let slot = *body.first().ok_or(DecodeError::TooShort)?;
                Ok(Message::WhisperVoice { slot, seq: be_u32(body, 1)?, payload: body.get(5..).ok_or(DecodeError::TooShort)?.to_vec() })
            }
            K_WHISPERED => {
                let forced = *body.get(8).ok_or(DecodeError::TooShort)? & 1 != 0;
                Ok(Message::WhisperedVoice { speaker: be_u32(body, 0)?, seq: be_u32(body, 4)?, forced, payload: body[9..].to_vec() })
            }
            k => Err(DecodeError::UnknownKind(k)),
        }
    }
}

fn be_u32(b: &[u8], at: usize) -> Result<u32, DecodeError> {
    b.get(at..at + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap())).ok_or(DecodeError::TooShort)
}

fn be_u64(b: &[u8]) -> Result<u64, DecodeError> {
    b.get(..8).map(|s| u64::from_be_bytes(s.try_into().unwrap())).ok_or(DecodeError::TooShort)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(m: Message) {
        assert_eq!(Message::decode(&m.encode()).unwrap(), m);
    }

    #[test]
    fn roundtrips() {
        roundtrip(Message::Join { nick: "David".into(), channel: 7, password: Secret("s3cret".into()), identity: [3; 32], signature: [4; 64], token: Secret("OVX-AAAA".into()) });
        roundtrip(Message::Join { nick: "x".into(), channel: 0, password: Secret(String::new()), identity: [0; 32], signature: [0; 64], token: Secret(String::new()) });
        roundtrip(Message::JoinAck { session: 42 });
        roundtrip(Message::Denied { reason: DenyReason::BadPassword });
        roundtrip(Message::Denied { reason: DenyReason::Banned });
        roundtrip(Message::Denied { reason: DenyReason::BadIdentity });
        roundtrip(Message::Denied { reason: DenyReason::BadToken });
        roundtrip(Message::Voice { speaker: 1, seq: 9, payload: vec![1, 2, 3] });
        roundtrip(Message::Leave);
        roundtrip(Message::Ping { nonce: u64::MAX });
        roundtrip(Message::Pong { nonce: 0 });
        roundtrip(Message::Reliable { seq: 5, body: vec![9, 8, 7] });
        roundtrip(Message::Ack { next: 6 });
        roundtrip(Message::WhisperVoice { slot: 3, seq: 8, payload: vec![1, 2] });
        roundtrip(Message::WhisperedVoice { speaker: 4, seq: 9, forced: true, payload: vec![7] });
        roundtrip(Message::WhisperedVoice { speaker: 4, seq: 9, forced: false, payload: vec![] });
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(Message::decode(b""), Err(DecodeError::TooShort));
        assert_eq!(Message::decode(&[0x63]), Err(DecodeError::UnknownKind(0x63)));
        assert_eq!(Message::decode(&[K_JOIN, 5, b'a', b'b']), Err(DecodeError::TooShort));
        assert_eq!(Message::decode(&[K_DENIED, 9]), Err(DecodeError::BadReason(9)));
        assert_eq!(Message::decode(&[K_WHISPERED, 0, 0, 0, 1]), Err(DecodeError::TooShort));
        assert_eq!(Message::decode(&[K_WHISPER_VOICE]), Err(DecodeError::TooShort));
        let mut p = vec![K_JOIN, 2, 0xff, 0xfe];
        p.extend_from_slice(&0u32.to_be_bytes());
        p.push(0);
        assert_eq!(Message::decode(&p), Err(DecodeError::BadNick));
        // Join tronqué avant l'identité.
        let mut ok = Message::Join { nick: "a".into(), channel: 0, password: Secret(String::new()), identity: [1; 32], signature: [2; 64], token: Secret(String::new()) }.encode();
        ok.truncate(ok.len() - 70);
        assert_eq!(Message::decode(&ok), Err(DecodeError::TooShort));
    }

    #[test]
    fn nick_validation() {
        assert!(validate_nick("Zoé") && validate_nick(&"a".repeat(32)));
        assert!(!validate_nick("") && !validate_nick(&"a".repeat(33)) && !validate_nick("a\nb"));
    }

    #[test]
    fn password_is_never_printed() {
        let m = Message::Join { nick: "a".into(), channel: 0, password: Secret("hunter2".into()), identity: [0; 32], signature: [0; 64], token: Secret("OVX-SECRET".into()) };
        assert!(!format!("{m:?}").contains("hunter2") && !format!("{m:?}").contains("OVX-SECRET"));
    }

    #[test]
    fn long_fields_are_truncated_on_encode() {
        let m = Message::Join { nick: "a".repeat(100), channel: 0, password: Secret("p".repeat(300)), identity: [0; 32], signature: [0; 64], token: Secret("t".repeat(300)) };
        match Message::decode(&m.encode()).unwrap() {
            Message::Join { nick, password, token, .. } => {
                assert_eq!(nick.len(), MAX_NICK);
                assert_eq!(password.0.len(), MAX_PASSWORD);
                assert_eq!(token.0.len(), MAX_TOKEN);
            }
            _ => unreachable!(),
        }
    }
}
