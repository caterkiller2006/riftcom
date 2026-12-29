//! Protocole réseau de Riftcom (v2 : chiffré et authentifié).
//!
//! - `message` : les messages applicatifs (Join, Voice, Ping…), toujours transportés chiffrés.
//! - `control` : messages de contrôle (salons, utilisateurs, chat), portés par le flux fiable.
//! - `reliable`: flux fiable et ordonné par-dessus UDP (acquittements, retransmissions).
//! - `frame`   : l'enveloppe UDP (ClientHello / ServerHello / Data).
//! - `crypto`  : poignée de main X25519, chiffrement ChaCha20-Poly1305, anti-rejeu.

pub mod control;
pub mod crypto;
pub mod frame;
pub mod identity;
pub mod message;
pub mod reliable;

pub use crypto::{
    fingerprint, Channel, ClientHandshake, HandshakeError, OpenError, Opener, Sealer, ServerHelloInfo,
    ServerIdentity, SessionKeys,
};
pub use control::{sanitize_server_link, sanitize_server_name, ServerProfile, IMAGE_BANNER, IMAGE_ICON, MAX_BANNER, MAX_SERVER_NAME, MAX_SLOTS, MIN_SLOTS, sanitize_welcome, MAX_WELCOME, DOC_CHANNELS, DOC_CHUNK, MAX_DOC, MAX_IMPORT_TEXT, BanEntry, MAX_BAN_LIST, avatar_hash, sniff_image, AvatarHash, AVATAR_CHUNK, MAX_AVATAR, NO_AVATAR, perm, ChannelInfo, Control, GroupInfo, PasswordChange, SilenceTarget, MAX_CHANNELS, MAX_GROUPS, MAX_MOVE_USERS, UserInfo, WhisperTarget, MAX_WHISPER_SLOTS, MAX_WHISPER_TARGETS, MAX_CHANNEL_NAME, MAX_CHAT, MAX_GROUP_NAME, MAX_REASON, NO_PARENT};
pub use identity::{verify_join, Identity};
pub use message::{validate_nick, DecodeError, DenyReason, Message, Secret, MAX_NICK, MAX_PASSWORD, MAX_TOKEN};

/// Taille maximale d'un datagramme (sous la MTU Ethernet usuelle).
pub const MAX_PACKET: usize = 1200;
