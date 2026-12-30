//! Messages de contrôle (salons, utilisateurs, chat). Ils voyagent dans le flux fiable
//! (`Message::Reliable`), donc sont livrés dans l'ordre et sans perte.

use crate::message::{DecodeError, Secret, MAX_PASSWORD};

/// `parent` d'un salon situé à la racine de l'arborescence.
pub const NO_PARENT: u32 = u32::MAX;
pub const MAX_CHANNEL_NAME: usize = 48;
pub const MAX_CHAT: usize = 500;
pub const MAX_REASON: usize = 200;
pub const MAX_GROUP_NAME: usize = 24;
pub const MAX_VERSION_TEXT: usize = 24;

/// Permissions connues. `*` (dans la configuration d'un groupe) les accorde toutes.
pub mod perm {
    pub const KICK: &str = "kick";
    pub const BAN: &str = "ban";
    pub const RENAME_USERS: &str = "rename_users";
    pub const MANAGE_GROUPS: &str = "manage_groups";
    pub const MANAGE_CHANNELS: &str = "manage_channels";
    pub const WHISPER: &str = "whisper";
    pub const WHISPER_FORCED: &str = "whisper_forced";
    /// Entrer dans n'importe quel salon (réservé à un rôle, protégé par mot de passe, plein).
    pub const BYPASS_CHANNEL_ACCESS: &str = "bypass_channel_access";
    /// Déplacer d'autres utilisateurs, y compris vers un salon qui leur est normalement fermé.
    pub const MOVE_USERS: &str = "move_users";
    /// Réduire au silence (côté serveur) un utilisateur, les occupants d'un salon ou les membres d'un rôle.
    pub const MUTE_USERS: &str = "mute_users";
    /// Modifier le message d'arrivée.
    pub const EDIT_WELCOME: &str = "edit_welcome";
    /// Utiliser le soundboard. Le son part comme une voix : c'est l'application qui réserve la page à ce droit.
    pub const SOUNDBOARD: &str = "soundboard";
    /// Être connecté deux fois à la fois avec la même identité (deux onglets de l'application).
    pub const DOUBLE_CONNECTION: &str = "double_connection";
    /// Personnaliser le serveur : nom, icône, bannière, nombre de places.
    pub const EDIT_SERVER: &str = "edit_server";
    /// Entrer sur les places réservées quand les autres sont prises.
    pub const RESERVED_SLOT: &str = "reserved_slot";
    /// Envoyer au soundboard des sons de plus de 30 secondes. Vérifié par l'application, comme « soundboard ».
    pub const LONG_SOUNDS: &str = "long_sounds";
    pub const ALL: &[&str] = &[KICK, BAN, RENAME_USERS, MANAGE_GROUPS, MANAGE_CHANNELS, WHISPER, WHISPER_FORCED, BYPASS_CHANNEL_ACCESS, MOVE_USERS, MUTE_USERS, EDIT_WELCOME, SOUNDBOARD, DOUBLE_CONNECTION, EDIT_SERVER, RESERVED_SLOT, LONG_SOUNDS];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInfo {
    pub id: u32,
    pub parent: u32,
    pub name: String,
    /// 0 = illimité.
    pub max_users: u16,
    pub bitrate_kbps: u16,
    /// Un mot de passe est demandé pour entrer dans ce salon (le mot de passe lui-même n'est jamais envoyé).
    pub has_password: bool,
    /// Réservé à certains rôles.
    pub restricted: bool,
    /// Rang parmi les salons de même parent (0 = premier) : l'ordre d'affichage voulu par l'administrateur.
    pub position: u16,
    /// Salon d'arrivée par défaut du serveur.
    pub is_default: bool,
}

/// Ce que l'on veut faire du mot de passe d'un salon quand on l'enregistre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordChange {
    /// Ne pas y toucher.
    Keep,
    /// Retirer la protection.
    Clear,
    /// Définir ce mot de passe (le serveur ne le conserve que haché).
    Set(Secret),
}

/// Plafonds de l'administration à distance.
pub const MAX_CHANNELS: usize = 256;
pub const MAX_GROUPS: usize = 32;
/// Taille maximale d'un avatar (image déjà compressée par le client).
pub const MAX_AVATAR: usize = 48 * 1024;
/// Taille d'un morceau d'avatar : un message de contrôle tient dans un seul paquet UDP.
pub const AVATAR_CHUNK: usize = 880;
/// Empreinte d'un avatar (SHA-256 tronqué à 128 bits) : sert d'identifiant et de nom de cache. Tout à zéro : pas d'avatar.
/// Une personne bannie, telle que la voit un administrateur (permission « ban »).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanEntry {
    /// Identifiant stable sur ce serveur (comme `UserInfo::uid`).
    pub uid: u64,
    pub nick: String,
    pub reason: String,
    /// Pseudo de l'administrateur qui a banni.
    pub by: String,
    /// Secondes Unix.
    pub at: u64,
}

/// Nombre maximal d'entrées envoyées pour la liste des bannis.
pub const MAX_BAN_LIST: usize = 500;

/// Document transféré en morceaux (export / import des salons au format JSON).
pub const MAX_DOC: usize = 96 * 1024;
/// Taille d'un morceau de document : un message de contrôle tient dans un seul paquet UDP.
pub const DOC_CHUNK: usize = 880;
/// Type de document : la liste des salons (JSON).
pub const DOC_CHANNELS: u8 = 1;
/// Longueur maximale du texte de résultat d'un import.
pub const MAX_IMPORT_TEXT: usize = 400;

pub type AvatarHash = [u8; 16];
pub const NO_AVATAR: AvatarHash = [0; 16];

/// Empreinte d'un avatar.
pub fn avatar_hash(data: &[u8]) -> AvatarHash {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(data);
    let mut h = [0u8; 16];
    h.copy_from_slice(&d[..16]);
    h
}

/// Type d'image reconnu à ses premiers octets (PNG, JPEG ou WebP ; rien d'autre : ni SVG ni GIF animé).
pub fn sniff_image(data: &[u8]) -> Option<&'static str> {
    if data.len() >= 8 && data[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        Some("image/png")
    } else if data.len() >= 3 && data[..3] == [0xFF, 0xD8, 0xFF] {
        Some("image/jpeg")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Présentation du serveur : ce que le client affiche à la place de l'adresse.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerProfile {
    /// Vide : pas de nom, le client garde le sien ou l'adresse.
    pub name: String,
    /// Empreintes des images (`NO_AVATAR` : aucune) ; elles se demandent avec `AvatarRequest`, comme un avatar.
    pub icon: AvatarHash,
    pub banner: AvatarHash,
    /// Page ouverte au clic sur la bannière (http ou https), ou vide.
    pub link: String,
    pub slots: u16,
    /// Parmi `slots` : places gardées pour ceux qui ont « reserved_slot ».
    pub reserved: u16,
}

pub const MAX_SERVER_NAME: usize = 40;
pub const MAX_SERVER_LINK: usize = 300;
/// Taille maximale de la bannière ; l'icône, elle, suit `MAX_AVATAR`.
pub const MAX_BANNER: usize = 96 * 1024;
pub const MIN_SLOTS: u16 = 2;
pub const MAX_SLOTS: u16 = 512;
/// Images du serveur (`ServerImageUpload::kind`).
pub const IMAGE_ICON: u8 = 1;
pub const IMAGE_BANNER: u8 = 2;

/// Nettoie un nom de serveur (vide : pas de nom). `None` s'il est trop long ou contient des caractères de contrôle.
pub fn sanitize_server_name(name: &str) -> Option<String> {
    let t = name.trim();
    (t.chars().count() <= MAX_SERVER_NAME && !t.chars().any(char::is_control)).then(|| t.to_string())
}

/// Vérifie le lien de la bannière (vide : aucun). Seules les pages web sont permises, sans caractère qui pourrait être mal lu.
pub fn sanitize_server_link(link: &str) -> Option<String> {
    let t = link.trim();
    if t.is_empty() {
        return Some(String::new());
    }
    let rest = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://"))?;
    let ok = !rest.is_empty() && !rest.starts_with('/') && t.len() <= MAX_SERVER_LINK && t.chars().all(|c| c.is_ascii_graphic() && !"\"'<>^`|\\{}".contains(c));
    ok.then(|| t.to_string())
}

/// Longueur maximale (octets) du message d'arrivée : il tient dans un seul paquet UDP.
pub const MAX_WELCOME: usize = 880;

/// Nombre maximal d'utilisateurs déplacés par une seule demande.
pub const MAX_MOVE_USERS: usize = 64;

/// Qui est visé par une mise en sourdine imposée par un administrateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SilenceTarget {
    /// Une session.
    User(u32),
    /// Les occupants actuels d'un salon.
    Channel(u32),
    /// Les membres connectés d'un rôle (nom interne).
    Group(String),
}

/// Destinataire d'un chuchotement. Évalué par le serveur à chaque paquet : quelqu'un qui change de salon ou de rôle
/// est pris en compte immédiatement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhisperTarget {
    User { session: u32 },
    Channel { id: u32 },
    Role { name: String },
}

pub const MAX_WHISPER_SLOTS: u8 = 8;
pub const MAX_WHISPER_TARGETS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupInfo {
    pub name: String,
    /// Nom affiché (« Directeur de course »).
    pub display: String,
    /// Couleur « #rrggbb ».
    pub color: String,
    /// Plus la valeur est grande, plus le rôle est élevé (on n'agit que sur des rôles inférieurs au sien).
    pub priority: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInfo {
    pub session: u32,
    /// Identifiant stable de la personne **sur ce serveur** : le même à chaque connexion, quel que soit son pseudo.
    /// Dérivé de son identité et de la clé du serveur, donc inutilisable pour la suivre d'un serveur à l'autre.
    pub uid: u64,
    pub nick: String,
    pub channel: u32,
    pub muted: bool,
    pub deafened: bool,
    /// Noms des groupes (rôles) de l'utilisateur.
    pub groups: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    // ---- serveur -> client
    ChannelAdded(ChannelInfo),
    ChannelRemoved { id: u32 },
    UserJoined(UserInfo),
    UserLeft { session: u32 },
    UserMoved { session: u32, channel: u32 },
    UserState { session: u32, muted: bool, deafened: bool },
    /// Message de chat dans un salon ; `at` : secondes Unix (heure du serveur).
    Chat { session: u32, channel: u32, at: u64, text: String },
    /// Information ou erreur à afficher à l'utilisateur (« salon plein »…).
    Notice { text: String },
    GroupAdded(GroupInfo),
    /// Tes propres groupes et permissions (renvoyé quand ils changent).
    YouAre { groups: Vec<String>, permissions: Vec<String> },
    UserGroups { session: u32, groups: Vec<String> },
    UserRenamed { session: u32, nick: String },
    /// Tu es exclu du serveur ; `banned` : définitivement.
    Kicked { reason: String, banned: bool },
    /// Fin de l'état initial : le client connaît désormais tous les salons et utilisateurs.
    Synced { session: u32 },
    /// Version du logiciel serveur (informatif), envoyée au début de l'état initial.
    ServerInfo { version: String },
    /// Message privé reçu. `at` : secondes Unix (heure du serveur). Jamais conservé par le serveur.
    PrivateFrom { session: u32, at: u64, text: String },
    /// Un rôle n'existe plus.
    GroupRemoved { name: String },
    /// Permissions d'un rôle (`*` possible). Envoyé seulement à ceux qui ont « manage_groups ».
    GroupPerms { name: String, permissions: Vec<String> },
    /// Rôles qui ont accès à un salon réservé. Envoyé seulement à ceux qui ont « manage_channels ».
    ChannelAccess { id: u32, groups: Vec<String> },
    /// Un administrateur a (ou n'a plus) réduit cet utilisateur au silence : il ne peut plus parler ni chuchoter.
    Silenced { session: u32, on: bool },
    /// Avatar actuel de cet utilisateur (`NO_AVATAR` : aucun). L'image se demande avec `AvatarRequest`.
    UserAvatar { session: u32, hash: AvatarHash },
    /// Début de l'envoi d'un avatar demandé : `size` octets suivent, en morceaux `AvatarChunk`.
    AvatarData { hash: AvatarHash, size: u32 },
    /// Une personne bannie ; la liste complète est envoyée entrée par entrée, puis `BanListEnd`.
    BanEntry(BanEntry),
    BanListEnd,
    /// Cette personne a coupé (`on`) ou rétabli ton son chez elle. Envoyé à toi seul : tu sais ainsi qui ne t'entend plus.
    MutedBy { session: u32, on: bool },
    /// La clé de privilège demandée par `TokenCreate` (en clair, une seule fois : le serveur n'en garde que l'empreinte).
    TokenCreated { group: String, token: Secret },
    /// Début d'un document demandé (`ChannelsExportRequest`) : `size` octets suivent, en morceaux `DocChunk`.
    DocBegin { kind: u8, size: u32 },
    /// Résultat d'un `ChannelsImportBegin` (une fois tout le document reçu).
    ChannelsImportResult { ok: bool, text: String },
    /// Message d'arrivée (vide : aucun), envoyé avant `Synced`, puis à ceux qui peuvent le modifier quand il change.
    /// Ajouté en 0.30.0 sans changer le protocole : les clients plus anciens ignorent les messages inconnus.
    Welcome { popup: bool, text: String },
    /// Présentation du serveur, envoyée avant `Synced` puis à tout le monde quand elle change. Ajoutée en 0.33.0 sans changer
    /// le protocole : les clients plus anciens l'ignorent.
    ServerProfile(ServerProfile),
    // ---- client -> serveur
    /// Change le nom, le lien de la bannière et les places (permission « edit_server »).
    SetServerProfile { name: String, link: String, slots: u16, reserved: u16 },
    /// Début de l'envoi d'une image du serveur (`IMAGE_ICON` ou `IMAGE_BANNER`), suivie de morceaux `AvatarChunk`. `size` = 0 :
    /// la retire. Permission « edit_server ».
    ServerImageUpload { kind: u8, size: u32 },
    /// Crée une clé de privilège à usage unique pour ce rôle (permission « manage_groups », rôle strictement inférieur au sien).
    TokenCreate { group: String },
    /// Change le message d'arrivée (permission « edit_welcome »). Un serveur antérieur à la 0.30.0 l'ignore.
    SetWelcome { popup: bool, text: String },
    /// Demande la liste des salons en JSON (permission « manage_channels »). `passwords` : y inclure les mots de passe
    /// de salon (hachés), pour une sauvegarde complète.
    ChannelsExportRequest { passwords: bool },
    /// Début de l'envoi d'une liste de salons en JSON : `size` octets suivent, en morceaux `DocChunk`. `replace` : les salons
    /// absents du fichier sont supprimés (leurs occupants vont dans le salon d'arrivée) ; sinon ils sont conservés.
    ChannelsImportBegin { size: u32, replace: bool },
    /// Morceau de document (dans les deux sens, à la suite de `DocBegin` ou de `ChannelsImportBegin`).
    DocChunk { data: Vec<u8> },
    /// Je coupe (`on`) ou rétablis le son de cet utilisateur chez moi. Le serveur ne fait que le faire savoir à l'intéressé.
    MuteUser { session: u32, on: bool },
    /// Demande la liste des bannis (permission « ban »).
    BanListRequest,
    /// Lève le bannissement de cette personne (permission « ban »).
    Unban { uid: u64 },
    /// Déplace tous les membres connectés d'un rôle dans un salon (permission « move_users »).
    MoveGroup { group: String, channel: u32 },
    /// Change son propre pseudo.
    SetNick { nick: String },
    /// Début de l'envoi de son avatar : `size` octets suivent, en morceaux `AvatarChunk`. `size` = 0 : retire son avatar.
    AvatarUpload { size: u32 },
    /// Morceau d'avatar (dans les deux sens, à la suite de `AvatarUpload` ou `AvatarData`).
    AvatarChunk { data: Vec<u8> },
    /// Demande l'image d'un avatar annoncé par `UserAvatar`.
    AvatarRequest { hash: AvatarHash },
    /// Retire l'avatar d'un autre utilisateur (permission « rename_users », rôle strictement inférieur).
    AvatarRemove { session: u32 },
    /// Déplace ces utilisateurs dans un salon, sans tenir compte des restrictions du salon (permission « move_users »).
    MoveUsers { sessions: Vec<u32>, channel: u32 },
    /// Réduit au silence (`on`) ou rétablit la parole (permission « mute_users »).
    Silence { target: SilenceTarget, on: bool },
    /// Crée (`id` = 0) ou modifie un salon (permission « manage_channels »).
    ChannelSave { id: u32, parent: u32, name: String, max_users: u16, bitrate_kbps: u16, password: PasswordChange, groups: Vec<String> },
    /// Déplace un salon sous `parent` (`NO_PARENT` : racine), à la place `index` parmi ses nouveaux frères.
    ChannelMove { id: u32, parent: u32, index: u16 },
    ChannelDelete { id: u32 },
    SetDefaultChannel { id: u32 },
    /// Crée (`is_new`) ou modifie un rôle (permission « manage_groups »). Le nom interne ne change jamais.
    GroupSave { is_new: bool, name: String, display: String, color: String, priority: u16, permissions: Vec<String> },
    GroupDelete { name: String },
    /// Message privé à l'utilisateur de cette session.
    Private { session: u32, text: String },
    /// `password` : celui du salon visé, s'il en demande un (sinon vide).
    SetChannel { channel: u32, password: Secret },
    SetState { muted: bool, deafened: bool },
    Say { text: String },
    Kick { session: u32, reason: String },
    Ban { session: u32, reason: String },
    Rename { session: u32, nick: String },
    SetGroup { session: u32, group: String, member: bool },
    /// Définit (ou, sans destinataire, efface) le profil de chuchotement `slot` (1 à 8). `forced` : annonce prioritaire,
    /// audible même casque coupé (permission « whisper_forced »).
    SetWhisper { slot: u8, forced: bool, targets: Vec<WhisperTarget> },
}

const C_CHANNEL_ADDED: u8 = 1;
const C_CHANNEL_REMOVED: u8 = 2;
const C_USER_JOINED: u8 = 3;
const C_USER_LEFT: u8 = 4;
const C_USER_MOVED: u8 = 5;
const C_USER_STATE: u8 = 6;
const C_CHAT: u8 = 7;
const C_NOTICE: u8 = 8;
const C_SYNCED: u8 = 9;
const C_GROUP_ADDED: u8 = 10;
const C_YOU_ARE: u8 = 11;
const C_USER_GROUPS: u8 = 12;
const C_USER_RENAMED: u8 = 13;
const C_KICKED: u8 = 14;
const C_SERVER_INFO: u8 = 15;
const C_PRIVATE_FROM: u8 = 16;
const C_GROUP_REMOVED: u8 = 17;
const C_GROUP_PERMS: u8 = 18;
const C_CHANNEL_ACCESS: u8 = 19;
const C_SET_CHANNEL: u8 = 20;
const C_SET_STATE: u8 = 21;
const C_SAY: u8 = 22;
const C_KICK: u8 = 23;
const C_BAN: u8 = 24;
const C_RENAME: u8 = 25;
const C_SET_GROUP: u8 = 26;
const C_SET_WHISPER: u8 = 27;
const C_PRIVATE: u8 = 28;
const C_CHANNEL_SAVE: u8 = 29;
const C_CHANNEL_MOVE: u8 = 30;
const C_CHANNEL_DELETE: u8 = 31;
const C_SET_DEFAULT_CHANNEL: u8 = 32;
const C_GROUP_SAVE: u8 = 33;
const C_GROUP_DELETE: u8 = 34;
const C_SILENCED: u8 = 35;
const C_MOVE_USERS: u8 = 36;
const C_SILENCE: u8 = 37;
const C_MOVE_GROUP: u8 = 38;
const C_SET_NICK: u8 = 39;
const C_AVATAR_UPLOAD: u8 = 40;
const C_AVATAR_CHUNK: u8 = 41;
const C_AVATAR_REQUEST: u8 = 42;
const C_AVATAR_REMOVE: u8 = 43;
const C_USER_AVATAR: u8 = 44;
const C_AVATAR_DATA: u8 = 45;
const C_BAN_LIST_REQUEST: u8 = 46;
const C_BAN_ENTRY: u8 = 47;
const C_BAN_LIST_END: u8 = 48;
const C_UNBAN: u8 = 49;
const C_MUTE_USER: u8 = 50;
const C_MUTED_BY: u8 = 51;
const C_TOKEN_CREATE: u8 = 52;
const C_TOKEN_CREATED: u8 = 53;
const C_CHANNELS_EXPORT: u8 = 54;
const C_DOC_BEGIN: u8 = 55;
const C_DOC_CHUNK: u8 = 56;
const C_IMPORT_RESULT: u8 = 57;
const C_CHANNELS_IMPORT: u8 = 58;
const C_WELCOME: u8 = 59;
const C_SET_WELCOME: u8 = 60;
const C_SERVER_PROFILE: u8 = 61;
const C_SET_SERVER_PROFILE: u8 = 62;
const C_SERVER_IMAGE: u8 = 63;

fn flags(muted: bool, deafened: bool) -> u8 {
    (muted as u8) | ((deafened as u8) << 1)
}

fn put_str8(b: &mut Vec<u8>, s: &str, max: usize) {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1; // ne jamais couper au milieu d'un caractère
    }
    b.push(end as u8);
    b.extend_from_slice(&s.as_bytes()[..end]);
}

fn put_str16(b: &mut Vec<u8>, s: &str, max: usize) {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    b.extend_from_slice(&(end as u16).to_be_bytes());
    b.extend_from_slice(&s.as_bytes()[..end]);
}

fn put_list(b: &mut Vec<u8>, items: &[String]) {
    let n = items.len().min(32);
    b.push(n as u8);
    for s in &items[..n] {
        put_str8(b, s, 48);
    }
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let s = self.b.get(self.p..self.p + n).ok_or(DecodeError::TooShort)?;
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn list(&mut self) -> Result<Vec<String>, DecodeError> {
        let n = self.u8()? as usize;
        if n > 32 {
            return Err(DecodeError::BadText);
        }
        (0..n).map(|_| self.str8(48)).collect()
    }
    fn str8(&mut self, max: usize) -> Result<String, DecodeError> {
        let n = self.u8()? as usize;
        if n > max {
            return Err(DecodeError::BadText);
        }
        std::str::from_utf8(self.take(n)?).map(str::to_owned).map_err(|_| DecodeError::BadText)
    }
    fn str16(&mut self, max: usize) -> Result<String, DecodeError> {
        let n = self.u16()? as usize;
        if n > max {
            return Err(DecodeError::BadText);
        }
        std::str::from_utf8(self.take(n)?).map(str::to_owned).map_err(|_| DecodeError::BadText)
    }
}

impl Control {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(48);
        match self {
            Control::ChannelAdded(c) => {
                b.push(C_CHANNEL_ADDED);
                b.extend_from_slice(&c.id.to_be_bytes());
                b.extend_from_slice(&c.parent.to_be_bytes());
                b.extend_from_slice(&c.max_users.to_be_bytes());
                b.extend_from_slice(&c.bitrate_kbps.to_be_bytes());
                b.push((c.has_password as u8) | ((c.restricted as u8) << 1) | ((c.is_default as u8) << 2));
                b.extend_from_slice(&c.position.to_be_bytes());
                put_str8(&mut b, &c.name, MAX_CHANNEL_NAME);
            }
            Control::ChannelRemoved { id } => {
                b.push(C_CHANNEL_REMOVED);
                b.extend_from_slice(&id.to_be_bytes());
            }
            Control::UserJoined(u) => {
                b.push(C_USER_JOINED);
                b.extend_from_slice(&u.session.to_be_bytes());
                b.extend_from_slice(&u.uid.to_be_bytes());
                b.extend_from_slice(&u.channel.to_be_bytes());
                b.push(flags(u.muted, u.deafened));
                put_str8(&mut b, &u.nick, crate::MAX_NICK);
                put_list(&mut b, &u.groups);
            }
            Control::UserLeft { session } => {
                b.push(C_USER_LEFT);
                b.extend_from_slice(&session.to_be_bytes());
            }
            Control::UserMoved { session, channel } => {
                b.push(C_USER_MOVED);
                b.extend_from_slice(&session.to_be_bytes());
                b.extend_from_slice(&channel.to_be_bytes());
            }
            Control::UserState { session, muted, deafened } => {
                b.push(C_USER_STATE);
                b.extend_from_slice(&session.to_be_bytes());
                b.push(flags(*muted, *deafened));
            }
            Control::Chat { session, channel, at, text } => {
                b.push(C_CHAT);
                b.extend_from_slice(&session.to_be_bytes());
                b.extend_from_slice(&channel.to_be_bytes());
                b.extend_from_slice(&at.to_be_bytes());
                put_str16(&mut b, text, MAX_CHAT);
            }
            Control::Notice { text } => {
                b.push(C_NOTICE);
                put_str16(&mut b, text, MAX_CHAT);
            }
            Control::Welcome { popup, text } | Control::SetWelcome { popup, text } => {
                b.push(if matches!(self, Control::Welcome { .. }) { C_WELCOME } else { C_SET_WELCOME });
                b.push(*popup as u8);
                put_str16(&mut b, text, MAX_WELCOME);
            }
            Control::ServerProfile(p) => {
                b.push(C_SERVER_PROFILE);
                put_str8(&mut b, &p.name, 4 * MAX_SERVER_NAME);
                b.extend_from_slice(&p.icon);
                b.extend_from_slice(&p.banner);
                put_str16(&mut b, &p.link, MAX_SERVER_LINK);
                b.extend_from_slice(&p.slots.to_be_bytes());
                b.extend_from_slice(&p.reserved.to_be_bytes());
            }
            Control::SetServerProfile { name, link, slots, reserved } => {
                b.push(C_SET_SERVER_PROFILE);
                put_str8(&mut b, name, 4 * MAX_SERVER_NAME);
                put_str16(&mut b, link, MAX_SERVER_LINK);
                b.extend_from_slice(&slots.to_be_bytes());
                b.extend_from_slice(&reserved.to_be_bytes());
            }
            Control::ServerImageUpload { kind, size } => {
                b.push(C_SERVER_IMAGE);
                b.push(*kind);
                b.extend_from_slice(&size.to_be_bytes());
            }
            Control::ServerInfo { version } => {
                b.push(C_SERVER_INFO);
                put_str8(&mut b, version, MAX_VERSION_TEXT);
            }
            Control::PrivateFrom { session, at, text } => {
                b.push(C_PRIVATE_FROM);
                b.extend_from_slice(&session.to_be_bytes());
                b.extend_from_slice(&at.to_be_bytes());
                put_str16(&mut b, text, MAX_CHAT);
            }
            Control::GroupRemoved { name } => {
                b.push(C_GROUP_REMOVED);
                put_str8(&mut b, name, MAX_GROUP_NAME);
            }
            Control::GroupPerms { name, permissions } => {
                b.push(C_GROUP_PERMS);
                put_str8(&mut b, name, MAX_GROUP_NAME);
                put_list(&mut b, permissions);
            }
            Control::ChannelAccess { id, groups } => {
                b.push(C_CHANNEL_ACCESS);
                b.extend_from_slice(&id.to_be_bytes());
                put_list(&mut b, groups);
            }
            Control::ChannelSave { id, parent, name, max_users, bitrate_kbps, password, groups } => {
                b.push(C_CHANNEL_SAVE);
                b.extend_from_slice(&id.to_be_bytes());
                b.extend_from_slice(&parent.to_be_bytes());
                b.extend_from_slice(&max_users.to_be_bytes());
                b.extend_from_slice(&bitrate_kbps.to_be_bytes());
                match password {
                    PasswordChange::Keep => b.push(0),
                    PasswordChange::Clear => b.push(1),
                    PasswordChange::Set(p) => {
                        b.push(2);
                        put_str8(&mut b, &p.0, MAX_PASSWORD);
                    }
                }
                put_list(&mut b, groups);
                put_str8(&mut b, name, MAX_CHANNEL_NAME);
            }
            Control::ChannelMove { id, parent, index } => {
                b.push(C_CHANNEL_MOVE);
                b.extend_from_slice(&id.to_be_bytes());
                b.extend_from_slice(&parent.to_be_bytes());
                b.extend_from_slice(&index.to_be_bytes());
            }
            Control::ChannelDelete { id } => {
                b.push(C_CHANNEL_DELETE);
                b.extend_from_slice(&id.to_be_bytes());
            }
            Control::SetDefaultChannel { id } => {
                b.push(C_SET_DEFAULT_CHANNEL);
                b.extend_from_slice(&id.to_be_bytes());
            }
            Control::GroupSave { is_new, name, display, color, priority, permissions } => {
                b.push(C_GROUP_SAVE);
                b.push(*is_new as u8);
                put_str8(&mut b, name, MAX_GROUP_NAME);
                put_str8(&mut b, display, MAX_CHANNEL_NAME);
                put_str8(&mut b, color, 7);
                b.extend_from_slice(&priority.to_be_bytes());
                put_list(&mut b, permissions);
            }
            Control::Silenced { session, on } => {
                b.push(C_SILENCED);
                b.extend_from_slice(&session.to_be_bytes());
                b.push(*on as u8);
            }
            Control::MuteUser { session, on } => {
                b.push(C_MUTE_USER);
                b.extend_from_slice(&session.to_be_bytes());
                b.push(*on as u8);
            }
            Control::MutedBy { session, on } => {
                b.push(C_MUTED_BY);
                b.extend_from_slice(&session.to_be_bytes());
                b.push(*on as u8);
            }
            Control::TokenCreate { group } => {
                b.push(C_TOKEN_CREATE);
                put_str8(&mut b, group, MAX_GROUP_NAME);
            }
            Control::TokenCreated { group, token } => {
                b.push(C_TOKEN_CREATED);
                put_str8(&mut b, group, MAX_GROUP_NAME);
                put_str8(&mut b, &token.0, crate::MAX_TOKEN);
            }
            Control::ChannelsExportRequest { passwords } => {
                b.push(C_CHANNELS_EXPORT);
                b.push(*passwords as u8);
            }
            Control::DocBegin { kind, size } => {
                b.push(C_DOC_BEGIN);
                b.push(*kind);
                b.extend_from_slice(&size.to_be_bytes());
            }
            Control::ChannelsImportBegin { size, replace } => {
                b.push(C_CHANNELS_IMPORT);
                b.extend_from_slice(&size.to_be_bytes());
                b.push(*replace as u8);
            }
            Control::DocChunk { data } => {
                b.push(C_DOC_CHUNK);
                let n = data.len().min(DOC_CHUNK);
                b.extend_from_slice(&(n as u16).to_be_bytes());
                b.extend_from_slice(&data[..n]);
            }
            Control::ChannelsImportResult { ok, text } => {
                b.push(C_IMPORT_RESULT);
                b.push(*ok as u8);
                put_str16(&mut b, text, MAX_IMPORT_TEXT);
            }
            Control::BanListRequest => b.push(C_BAN_LIST_REQUEST),
            Control::BanListEnd => b.push(C_BAN_LIST_END),
            Control::Unban { uid } => {
                b.push(C_UNBAN);
                b.extend_from_slice(&uid.to_be_bytes());
            }
            Control::BanEntry(e) => {
                b.push(C_BAN_ENTRY);
                b.extend_from_slice(&e.uid.to_be_bytes());
                b.extend_from_slice(&e.at.to_be_bytes());
                put_str8(&mut b, &e.nick, crate::MAX_NICK);
                put_str8(&mut b, &e.by, crate::MAX_NICK);
                put_str8(&mut b, &e.reason, crate::MAX_REASON);
            }
            Control::MoveGroup { group, channel } => {
                b.push(C_MOVE_GROUP);
                b.extend_from_slice(&channel.to_be_bytes());
                put_str8(&mut b, group, MAX_GROUP_NAME);
            }
            Control::SetNick { nick } => {
                b.push(C_SET_NICK);
                put_str8(&mut b, nick, crate::MAX_NICK);
            }
            Control::AvatarUpload { size } => {
                b.push(C_AVATAR_UPLOAD);
                b.extend_from_slice(&size.to_be_bytes());
            }
            Control::AvatarChunk { data } => {
                b.push(C_AVATAR_CHUNK);
                let n = data.len().min(AVATAR_CHUNK);
                b.extend_from_slice(&(n as u16).to_be_bytes());
                b.extend_from_slice(&data[..n]);
            }
            Control::AvatarRequest { hash } => {
                b.push(C_AVATAR_REQUEST);
                b.extend_from_slice(hash);
            }
            Control::AvatarRemove { session } => {
                b.push(C_AVATAR_REMOVE);
                b.extend_from_slice(&session.to_be_bytes());
            }
            Control::UserAvatar { session, hash } => {
                b.push(C_USER_AVATAR);
                b.extend_from_slice(&session.to_be_bytes());
                b.extend_from_slice(hash);
            }
            Control::AvatarData { hash, size } => {
                b.push(C_AVATAR_DATA);
                b.extend_from_slice(hash);
                b.extend_from_slice(&size.to_be_bytes());
            }
            Control::MoveUsers { sessions, channel } => {
                b.push(C_MOVE_USERS);
                b.extend_from_slice(&channel.to_be_bytes());
                let n = sessions.len().min(MAX_MOVE_USERS);
                b.push(n as u8);
                for s in &sessions[..n] {
                    b.extend_from_slice(&s.to_be_bytes());
                }
            }
            Control::Silence { target, on } => {
                b.push(C_SILENCE);
                b.push(*on as u8);
                match target {
                    SilenceTarget::User(s) => {
                        b.push(0);
                        b.extend_from_slice(&s.to_be_bytes());
                    }
                    SilenceTarget::Channel(c) => {
                        b.push(1);
                        b.extend_from_slice(&c.to_be_bytes());
                    }
                    SilenceTarget::Group(g) => {
                        b.push(2);
                        put_str8(&mut b, g, MAX_GROUP_NAME);
                    }
                }
            }
            Control::GroupDelete { name } => {
                b.push(C_GROUP_DELETE);
                put_str8(&mut b, name, MAX_GROUP_NAME);
            }
            Control::Private { session, text } => {
                b.push(C_PRIVATE);
                b.extend_from_slice(&session.to_be_bytes());
                put_str16(&mut b, text, MAX_CHAT);
            }
            Control::Synced { session } => {
                b.push(C_SYNCED);
                b.extend_from_slice(&session.to_be_bytes());
            }
            Control::GroupAdded(g) => {
                b.push(C_GROUP_ADDED);
                put_str8(&mut b, &g.name, MAX_GROUP_NAME);
                put_str8(&mut b, &g.display, MAX_CHANNEL_NAME);
                put_str8(&mut b, &g.color, 7);
                b.extend_from_slice(&g.priority.to_be_bytes());
            }
            Control::YouAre { groups, permissions } => {
                b.push(C_YOU_ARE);
                put_list(&mut b, groups);
                put_list(&mut b, permissions);
            }
            Control::UserGroups { session, groups } => {
                b.push(C_USER_GROUPS);
                b.extend_from_slice(&session.to_be_bytes());
                put_list(&mut b, groups);
            }
            Control::UserRenamed { session, nick } => {
                b.push(C_USER_RENAMED);
                b.extend_from_slice(&session.to_be_bytes());
                put_str8(&mut b, nick, crate::MAX_NICK);
            }
            Control::Kicked { reason, banned } => {
                b.push(C_KICKED);
                b.push(*banned as u8);
                put_str16(&mut b, reason, MAX_REASON);
            }
            Control::Kick { session, reason } => {
                b.push(C_KICK);
                b.extend_from_slice(&session.to_be_bytes());
                put_str16(&mut b, reason, MAX_REASON);
            }
            Control::Ban { session, reason } => {
                b.push(C_BAN);
                b.extend_from_slice(&session.to_be_bytes());
                put_str16(&mut b, reason, MAX_REASON);
            }
            Control::Rename { session, nick } => {
                b.push(C_RENAME);
                b.extend_from_slice(&session.to_be_bytes());
                put_str8(&mut b, nick, crate::MAX_NICK);
            }
            Control::SetGroup { session, group, member } => {
                b.push(C_SET_GROUP);
                b.extend_from_slice(&session.to_be_bytes());
                put_str8(&mut b, group, MAX_GROUP_NAME);
                b.push(*member as u8);
            }
            Control::SetWhisper { slot, forced, targets } => {
                b.push(C_SET_WHISPER);
                b.push(*slot);
                b.push(*forced as u8);
                let n = targets.len().min(MAX_WHISPER_TARGETS);
                b.push(n as u8);
                for t in &targets[..n] {
                    match t {
                        WhisperTarget::User { session } => {
                            b.push(1);
                            b.extend_from_slice(&session.to_be_bytes());
                        }
                        WhisperTarget::Channel { id } => {
                            b.push(2);
                            b.extend_from_slice(&id.to_be_bytes());
                        }
                        WhisperTarget::Role { name } => {
                            b.push(3);
                            put_str8(&mut b, name, MAX_GROUP_NAME);
                        }
                    }
                }
            }
            Control::SetChannel { channel, password } => {
                b.push(C_SET_CHANNEL);
                b.extend_from_slice(&channel.to_be_bytes());
                put_str8(&mut b, &password.0, MAX_PASSWORD);
            }
            Control::SetState { muted, deafened } => {
                b.push(C_SET_STATE);
                b.push(flags(*muted, *deafened));
            }
            Control::Say { text } => {
                b.push(C_SAY);
                put_str16(&mut b, text, MAX_CHAT);
            }
        }
        b
    }

    pub fn decode(buf: &[u8]) -> Result<Control, DecodeError> {
        let mut r = Reader { b: buf, p: 0 };
        Ok(match r.u8()? {
            C_CHANNEL_ADDED => {
                let (id, parent, max_users, bitrate_kbps) = (r.u32()?, r.u32()?, r.u16()?, r.u16()?);
                let flags = r.u8()?;
                let position = r.u16()?;
                Control::ChannelAdded(ChannelInfo { id, parent, max_users, bitrate_kbps, has_password: flags & 1 != 0, restricted: flags & 2 != 0, is_default: flags & 4 != 0, position, name: r.str8(MAX_CHANNEL_NAME)? })
            }
            C_CHANNEL_REMOVED => Control::ChannelRemoved { id: r.u32()? },
            C_USER_JOINED => {
                let (session, uid, channel, f) = (r.u32()?, r.u64()?, r.u32()?, r.u8()?);
                let nick = r.str8(crate::MAX_NICK)?;
                Control::UserJoined(UserInfo { session, uid, channel, muted: f & 1 != 0, deafened: f & 2 != 0, nick, groups: r.list()? })
            }
            C_USER_LEFT => Control::UserLeft { session: r.u32()? },
            C_USER_MOVED => Control::UserMoved { session: r.u32()?, channel: r.u32()? },
            C_USER_STATE => {
                let (session, f) = (r.u32()?, r.u8()?);
                Control::UserState { session, muted: f & 1 != 0, deafened: f & 2 != 0 }
            }
            C_CHAT => {
                let (session, channel, at) = (r.u32()?, r.u32()?, r.u64()?);
                Control::Chat { session, channel, at, text: r.str16(MAX_CHAT)? }
            }
            C_NOTICE => Control::Notice { text: r.str16(MAX_CHAT)? },
            C_WELCOME => Control::Welcome { popup: r.u8()? & 1 != 0, text: r.str16(MAX_WELCOME)? },
            C_SET_WELCOME => Control::SetWelcome { popup: r.u8()? & 1 != 0, text: r.str16(MAX_WELCOME)? },
            C_SERVER_PROFILE => Control::ServerProfile(ServerProfile {
                name: r.str8(4 * MAX_SERVER_NAME)?,
                icon: r.take(16)?.try_into().unwrap(),
                banner: r.take(16)?.try_into().unwrap(),
                link: r.str16(MAX_SERVER_LINK)?,
                slots: r.u16()?,
                reserved: r.u16()?,
            }),
            C_SET_SERVER_PROFILE => Control::SetServerProfile { name: r.str8(4 * MAX_SERVER_NAME)?, link: r.str16(MAX_SERVER_LINK)?, slots: r.u16()?, reserved: r.u16()? },
            C_SERVER_IMAGE => Control::ServerImageUpload { kind: r.u8()?, size: r.u32()? },
            C_SERVER_INFO => Control::ServerInfo { version: r.str8(MAX_VERSION_TEXT)? },
            C_PRIVATE_FROM => {
                let (session, at) = (r.u32()?, r.u64()?);
                Control::PrivateFrom { session, at, text: r.str16(MAX_CHAT)? }
            }
            C_GROUP_REMOVED => Control::GroupRemoved { name: r.str8(MAX_GROUP_NAME)? },
            C_GROUP_PERMS => {
                let name = r.str8(MAX_GROUP_NAME)?;
                Control::GroupPerms { name, permissions: r.list()? }
            }
            C_CHANNEL_ACCESS => {
                let id = r.u32()?;
                Control::ChannelAccess { id, groups: r.list()? }
            }
            C_CHANNEL_SAVE => {
                let (id, parent, max_users, bitrate_kbps) = (r.u32()?, r.u32()?, r.u16()?, r.u16()?);
                let password = match r.u8()? {
                    0 => PasswordChange::Keep,
                    1 => PasswordChange::Clear,
                    2 => PasswordChange::Set(Secret(r.str8(MAX_PASSWORD)?)),
                    k => return Err(DecodeError::UnknownKind(k)),
                };
                let groups = r.list()?;
                Control::ChannelSave { id, parent, max_users, bitrate_kbps, password, groups, name: r.str8(MAX_CHANNEL_NAME)? }
            }
            C_CHANNEL_MOVE => {
                let (id, parent) = (r.u32()?, r.u32()?);
                Control::ChannelMove { id, parent, index: r.u16()? }
            }
            C_CHANNEL_DELETE => Control::ChannelDelete { id: r.u32()? },
            C_SILENCED => {
                let session = r.u32()?;
                Control::Silenced { session, on: r.u8()? & 1 != 0 }
            }
            C_MUTE_USER => {
                let session = r.u32()?;
                Control::MuteUser { session, on: r.u8()? & 1 != 0 }
            }
            C_MUTED_BY => {
                let session = r.u32()?;
                Control::MutedBy { session, on: r.u8()? & 1 != 0 }
            }
            C_TOKEN_CREATE => Control::TokenCreate { group: r.str8(MAX_GROUP_NAME)? },
            C_TOKEN_CREATED => {
                let group = r.str8(MAX_GROUP_NAME)?;
                Control::TokenCreated { group, token: Secret(r.str8(crate::MAX_TOKEN)?) }
            }
            C_CHANNELS_EXPORT => Control::ChannelsExportRequest { passwords: r.u8()? & 1 != 0 },
            C_DOC_BEGIN => {
                let kind = r.u8()?;
                Control::DocBegin { kind, size: r.u32()? }
            }
            C_CHANNELS_IMPORT => {
                let size = r.u32()?;
                Control::ChannelsImportBegin { size, replace: r.u8()? & 1 != 0 }
            }
            C_DOC_CHUNK => {
                let n = r.u16()? as usize;
                if n > DOC_CHUNK {
                    return Err(DecodeError::BadText);
                }
                Control::DocChunk { data: r.take(n)?.to_vec() }
            }
            C_IMPORT_RESULT => {
                let ok = r.u8()? & 1 != 0;
                Control::ChannelsImportResult { ok, text: r.str16(MAX_IMPORT_TEXT)? }
            }
            C_BAN_LIST_REQUEST => Control::BanListRequest,
            C_BAN_LIST_END => Control::BanListEnd,
            C_UNBAN => Control::Unban { uid: r.u64()? },
            C_BAN_ENTRY => {
                let uid = r.u64()?;
                let at = r.u64()?;
                let nick = r.str8(crate::MAX_NICK)?;
                let by = r.str8(crate::MAX_NICK)?;
                Control::BanEntry(BanEntry { uid, at, nick, by, reason: r.str8(crate::MAX_REASON)? })
            }
            C_MOVE_GROUP => {
                let channel = r.u32()?;
                Control::MoveGroup { channel, group: r.str8(MAX_GROUP_NAME)? }
            }
            C_SET_NICK => Control::SetNick { nick: r.str8(crate::MAX_NICK)? },
            C_AVATAR_UPLOAD => Control::AvatarUpload { size: r.u32()? },
            C_AVATAR_CHUNK => {
                let n = r.u16()? as usize;
                if n > AVATAR_CHUNK {
                    return Err(DecodeError::BadText);
                }
                Control::AvatarChunk { data: r.take(n)?.to_vec() }
            }
            C_AVATAR_REQUEST => Control::AvatarRequest { hash: r.take(16)?.try_into().unwrap() },
            C_AVATAR_REMOVE => Control::AvatarRemove { session: r.u32()? },
            C_USER_AVATAR => {
                let session = r.u32()?;
                Control::UserAvatar { session, hash: r.take(16)?.try_into().unwrap() }
            }
            C_AVATAR_DATA => {
                let hash: AvatarHash = r.take(16)?.try_into().unwrap();
                Control::AvatarData { hash, size: r.u32()? }
            }
            C_MOVE_USERS => {
                let channel = r.u32()?;
                let n = r.u8()? as usize;
                if n > MAX_MOVE_USERS {
                    return Err(DecodeError::BadText);
                }
                let sessions = (0..n).map(|_| r.u32()).collect::<Result<Vec<_>, _>>()?;
                Control::MoveUsers { sessions, channel }
            }
            C_SILENCE => {
                let on = r.u8()? & 1 != 0;
                let target = match r.u8()? {
                    0 => SilenceTarget::User(r.u32()?),
                    1 => SilenceTarget::Channel(r.u32()?),
                    2 => SilenceTarget::Group(r.str8(MAX_GROUP_NAME)?),
                    k => return Err(DecodeError::UnknownKind(k)),
                };
                Control::Silence { target, on }
            }
            C_SET_DEFAULT_CHANNEL => Control::SetDefaultChannel { id: r.u32()? },
            C_GROUP_SAVE => {
                let is_new = r.u8()? & 1 != 0;
                let name = r.str8(MAX_GROUP_NAME)?;
                let display = r.str8(MAX_CHANNEL_NAME)?;
                let color = r.str8(7)?;
                let priority = r.u16()?;
                Control::GroupSave { is_new, name, display, color, priority, permissions: r.list()? }
            }
            C_GROUP_DELETE => Control::GroupDelete { name: r.str8(MAX_GROUP_NAME)? },
            C_PRIVATE => {
                let session = r.u32()?;
                Control::Private { session, text: r.str16(MAX_CHAT)? }
            }
            C_SYNCED => Control::Synced { session: r.u32()? },
            C_SET_WHISPER => {
                let slot = r.u8()?;
                let forced = r.u8()? & 1 != 0;
                let n = r.u8()? as usize;
                if n > MAX_WHISPER_TARGETS {
                    return Err(DecodeError::BadText);
                }
                let mut targets = Vec::with_capacity(n);
                for _ in 0..n {
                    targets.push(match r.u8()? {
                        1 => WhisperTarget::User { session: r.u32()? },
                        2 => WhisperTarget::Channel { id: r.u32()? },
                        3 => WhisperTarget::Role { name: r.str8(MAX_GROUP_NAME)? },
                        k => return Err(DecodeError::UnknownKind(k)),
                    });
                }
                Control::SetWhisper { slot, forced, targets }
            }
            C_GROUP_ADDED => {
                let name = r.str8(MAX_GROUP_NAME)?;
                let display = r.str8(MAX_CHANNEL_NAME)?;
                let color = r.str8(7)?;
                Control::GroupAdded(GroupInfo { name, display, color, priority: r.u16()? })
            }
            C_YOU_ARE => {
                let groups = r.list()?;
                Control::YouAre { groups, permissions: r.list()? }
            }
            C_USER_GROUPS => {
                let session = r.u32()?;
                Control::UserGroups { session, groups: r.list()? }
            }
            C_USER_RENAMED => {
                let session = r.u32()?;
                Control::UserRenamed { session, nick: r.str8(crate::MAX_NICK)? }
            }
            C_KICKED => {
                let banned = r.u8()? & 1 != 0;
                Control::Kicked { banned, reason: r.str16(MAX_REASON)? }
            }
            C_KICK => {
                let session = r.u32()?;
                Control::Kick { session, reason: r.str16(MAX_REASON)? }
            }
            C_BAN => {
                let session = r.u32()?;
                Control::Ban { session, reason: r.str16(MAX_REASON)? }
            }
            C_RENAME => {
                let session = r.u32()?;
                Control::Rename { session, nick: r.str8(crate::MAX_NICK)? }
            }
            C_SET_GROUP => {
                let session = r.u32()?;
                let group = r.str8(MAX_GROUP_NAME)?;
                Control::SetGroup { session, group, member: r.u8()? & 1 != 0 }
            }
            C_SET_CHANNEL => {
                let channel = r.u32()?;
                Control::SetChannel { channel, password: Secret(r.str8(MAX_PASSWORD)?) }
            }
            C_SET_STATE => {
                let f = r.u8()?;
                Control::SetState { muted: f & 1 != 0, deafened: f & 2 != 0 }
            }
            C_SAY => Control::Say { text: r.str16(MAX_CHAT)? },
            k => return Err(DecodeError::UnknownKind(k)),
        })
    }
}

/// Nettoie un message de chat : espaces de bord retirés ; refusé s'il est vide ou contient
/// des caractères de contrôle.
pub fn sanitize_chat(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty() && !t.chars().any(char::is_control)).then(|| t.to_string())
}

/// Nettoie un message d'arrivée : plusieurs lignes permises, aucun autre caractère de contrôle. Vide : pas de message.
/// `None` s'il est trop long ou contient des caractères interdits.
pub fn sanitize_welcome(text: &str) -> Option<String> {
    let t = text.replace("\r\n", "\n");
    let t = t.trim();
    (t.len() <= MAX_WELCOME && !t.chars().any(|c| c.is_control() && c != '\n')).then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(c: Control) {
        assert_eq!(Control::decode(&c.encode()).unwrap(), c);
    }

    #[test]
    fn roundtrips() {
        rt(Control::ChannelAdded(ChannelInfo { id: 3, parent: NO_PARENT, name: "Général".into(), max_users: 0, bitrate_kbps: 64, has_password: true, restricted: true, position: 7, is_default: true }));
        rt(Control::ChannelRemoved { id: 3 });
        rt(Control::UserJoined(UserInfo { session: 9, uid: 0xDEAD_BEEF_0123_4567, nick: "Kaélen".into(), channel: 2, muted: true, deafened: false, groups: vec!["admin".into(), "commissaire".into()] }));
        rt(Control::UserJoined(UserInfo { session: 1, uid: u64::MAX, nick: "x".into(), channel: 0, muted: false, deafened: false, groups: vec![] }));
        rt(Control::UserLeft { session: 9 });
        rt(Control::UserMoved { session: 9, channel: 4 });
        rt(Control::UserState { session: 9, muted: false, deafened: true });
        rt(Control::Chat { session: 1, channel: 2, at: 1_800_000_000, text: "Salut 👋 tout le monde".into() });
        rt(Control::Notice { text: "Salon plein".into() });
        rt(Control::Synced { session: 5 });
        rt(Control::ServerInfo { version: "0.9.0".into() });
        rt(Control::PrivateFrom { session: 2, at: 1_800_000_001, text: "On se retrouve dans le stand ? 👍".into() });
        rt(Control::Private { session: 2, text: "ok".into() });
        rt(Control::SetChannel { channel: 7, password: Secret("s3cret".into()) });
        rt(Control::SetChannel { channel: 7, password: Secret(String::new()) });
        rt(Control::SetState { muted: true, deafened: true });
        rt(Control::Say { text: "hello".into() });
        rt(Control::GroupAdded(GroupInfo { name: "directeur".into(), display: "Directeur de course".into(), color: "#f59e0b".into(), priority: 80 }));
        rt(Control::YouAre { groups: vec!["admin".into()], permissions: vec!["kick".into(), "ban".into()] });
        rt(Control::UserGroups { session: 3, groups: vec![] });
        rt(Control::UserRenamed { session: 3, nick: "Zoé".into() });
        rt(Control::Kicked { reason: "Comportement toxique".into(), banned: true });
        rt(Control::Kick { session: 4, reason: String::new() });
        rt(Control::Ban { session: 4, reason: "Triche".into() });
        rt(Control::Rename { session: 4, nick: "Pilote 42".into() });
        rt(Control::SetGroup { session: 4, group: "commissaire".into(), member: true });
        rt(Control::SetWhisper { slot: 2, forced: true, targets: vec![WhisperTarget::User { session: 3 }, WhisperTarget::Channel { id: 9 }, WhisperTarget::Role { name: "pilote".into() }] });
        rt(Control::SetWhisper { slot: 1, forced: false, targets: vec![] });
        rt(Control::GroupRemoved { name: "commissaire".into() });
        rt(Control::GroupPerms { name: "admin".into(), permissions: vec!["*".into()] });
        rt(Control::ChannelAccess { id: 8, groups: vec!["directeur".into(), "commissaire".into()] });
        for password in [PasswordChange::Keep, PasswordChange::Clear, PasswordChange::Set(Secret("s3cret".into()))] {
            rt(Control::ChannelSave { id: 0, parent: NO_PARENT, name: "Stand B".into(), max_users: 4, bitrate_kbps: 96, password, groups: vec!["pilote".into()] });
        }
        rt(Control::ChannelMove { id: 4, parent: 3, index: 1 });
        rt(Control::ChannelDelete { id: 4 });
        rt(Control::SetDefaultChannel { id: 2 });
        rt(Control::GroupSave { is_new: true, name: "commissaire".into(), display: "Commissaire".into(), color: "#38bdf8".into(), priority: 60, permissions: vec!["kick".into(), "whisper".into()] });
        rt(Control::GroupDelete { name: "commissaire".into() });
        rt(Control::Silenced { session: 9, on: true });
        rt(Control::MuteUser { session: 4, on: true });
        rt(Control::MutedBy { session: 4, on: false });
        rt(Control::TokenCreate { group: "api".into() });
        rt(Control::Welcome { popup: true, text: "Bienvenue {pseudo}\n2e ligne".into() });
        rt(Control::SetWelcome { popup: false, text: String::new() });
        rt(Control::ServerProfile(ServerProfile { name: "Été".into(), icon: [1; 16], banner: NO_AVATAR, link: "https://exemple.org/a?b=c".into(), slots: 64, reserved: 2 }));
        rt(Control::SetServerProfile { name: "é".repeat(MAX_SERVER_NAME), link: String::new(), slots: 128, reserved: 0 });
        rt(Control::ServerImageUpload { kind: IMAGE_BANNER, size: 90_000 });
        assert!(sanitize_server_name(&"x".repeat(MAX_SERVER_NAME + 1)).is_none() && sanitize_server_name("a\nb").is_none());
        assert_eq!(sanitize_server_link(" https://exemple.org/x ").as_deref(), Some("https://exemple.org/x"));
        for bad in ["javascript:alert(1)", "file:///C:/x", "https://", "https:///x", "https://a b", "https://a\"b", "https://é.fr"] {
            assert!(sanitize_server_link(bad).is_none(), "{bad}");
        }
        assert_eq!(sanitize_welcome(" a\r\nb ").as_deref(), Some("a\nb"));
        assert!(sanitize_welcome("a\u{1b}b").is_none() && sanitize_welcome(&"x".repeat(MAX_WELCOME + 1)).is_none());
        assert!(Control::Welcome { popup: true, text: "x".repeat(MAX_WELCOME) }.encode().len() < crate::MAX_PACKET - 100, "tient dans un paquet");
        rt(Control::TokenCreated { group: "api".into(), token: Secret("RFC-AAAA-BBBB-CCCC-DDDD".into()) });
        rt(Control::ChannelsExportRequest { passwords: true });
        rt(Control::ChannelsExportRequest { passwords: false });
        rt(Control::DocBegin { kind: DOC_CHANNELS, size: 54_321 });
        rt(Control::ChannelsImportBegin { size: 12_000, replace: true });
        rt(Control::ChannelsImportBegin { size: 1, replace: false });
        rt(Control::DocChunk { data: vec![5; DOC_CHUNK] });
        rt(Control::DocChunk { data: vec![] });
        rt(Control::ChannelsImportResult { ok: true, text: "2 salons créés, 1 mis à jour".into() });
        rt(Control::BanListRequest);
        rt(Control::BanListEnd);
        rt(Control::Unban { uid: 0xABCD_0123_4567_89EF });
        rt(Control::BanEntry(BanEntry { uid: 7, nick: "Zoé".into(), reason: "triche".into(), by: "root".into(), at: 1_700_000_000 }));
        rt(Control::MoveGroup { group: "pilote".into(), channel: 3 });
        rt(Control::SetNick { nick: "Zoé".into() });
        rt(Control::AvatarUpload { size: 40_000 });
        rt(Control::AvatarChunk { data: vec![7; AVATAR_CHUNK] });
        rt(Control::AvatarChunk { data: vec![] });
        rt(Control::AvatarRequest { hash: [9; 16] });
        rt(Control::AvatarRemove { session: 4 });
        rt(Control::UserAvatar { session: 4, hash: [1; 16] });
        rt(Control::AvatarData { hash: [2; 16], size: 12_345 });
        rt(Control::MoveUsers { sessions: vec![3, 9, 4_000_000_000], channel: 7 });
        rt(Control::MoveUsers { sessions: vec![], channel: 1 });
        rt(Control::Silence { target: SilenceTarget::User(5), on: true });
        rt(Control::Silence { target: SilenceTarget::Channel(2), on: false });
        rt(Control::Silence { target: SilenceTarget::Group("pilote".into()), on: true });
    }

    #[test]
    fn document_chunks_fit_one_packet_and_secrets_stay_hidden() {
        let big = Control::DocChunk { data: vec![0; 5000] }.encode();
        assert!(big.len() <= DOC_CHUNK + 3, "un morceau trop gros est tronqué à l'encodage");
        let mut bad = vec![C_DOC_CHUNK];
        bad.extend_from_slice(&(DOC_CHUNK as u16 + 1).to_be_bytes());
        bad.extend(vec![0; DOC_CHUNK + 1]);
        assert!(Control::decode(&bad).is_err());
        assert!(DOC_CHUNK + 150 < crate::MAX_PACKET);
        let c = Control::TokenCreated { group: "api".into(), token: Secret("RFC-SECRET-XXXX".into()) };
        assert!(!format!("{c:?}").contains("RFC-SECRET"));
    }

    #[test]
    fn avatar_chunks_always_fit_one_packet_and_images_are_sniffed() {
        let big = Control::AvatarChunk { data: vec![0; 5000] }.encode();
        assert!(big.len() <= AVATAR_CHUNK + 3, "un morceau trop gros est tronqué à l'encodage");
        let mut bad = vec![C_AVATAR_CHUNK];
        bad.extend_from_slice(&((AVATAR_CHUNK as u16 + 1).to_be_bytes()));
        bad.extend(vec![0; AVATAR_CHUNK + 1]);
        assert!(Control::decode(&bad).is_err(), "un morceau trop gros est refusé au décodage");
        assert!(AVATAR_CHUNK + 150 < crate::MAX_PACKET, "marge pour l'en-tête et l'étiquette d'authentification");
        assert_eq!(sniff_image(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]), Some("image/png"));
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff_image(b"RIFF    WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff_image(b"<svg xmlns=\"http://www.w3.org/2000/svg\">"), None);
        assert_eq!(sniff_image(b"GIF89a"), None);
        assert_eq!(sniff_image(&[]), None);
        assert_ne!(avatar_hash(b"a"), avatar_hash(b"b"));
        assert_ne!(avatar_hash(b"a"), NO_AVATAR);
    }

    #[test]
    fn unknown_password_change_is_rejected_and_secrets_stay_hidden() {
        let mut b = Control::ChannelSave { id: 1, parent: NO_PARENT, name: "x".into(), max_users: 0, bitrate_kbps: 64, password: PasswordChange::Keep, groups: vec![] }.encode();
        b[13] = 9; // octet « mot de passe »
        assert_eq!(Control::decode(&b), Err(DecodeError::UnknownKind(9)));
        let c = Control::ChannelSave { id: 1, parent: NO_PARENT, name: "x".into(), max_users: 0, bitrate_kbps: 64, password: PasswordChange::Set(Secret("hunter2".into())), groups: vec![] };
        assert!(!format!("{c:?}").contains("hunter2"));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(Control::decode(b""), Err(DecodeError::TooShort));
        assert_eq!(Control::decode(&[99]), Err(DecodeError::UnknownKind(99)));
        assert_eq!(Control::decode(&[C_SAY, 0]), Err(DecodeError::TooShort));
        // Texte annoncé plus long que le maximum.
        let mut b = vec![C_SAY];
        b.extend_from_slice(&((MAX_CHAT as u16) + 1).to_be_bytes());
        b.extend(std::iter::repeat(b'a').take(MAX_CHAT + 1));
        assert_eq!(Control::decode(&b), Err(DecodeError::BadText));
        // UTF-8 invalide.
        assert_eq!(Control::decode(&[C_SAY, 0, 2, 0xff, 0xfe]), Err(DecodeError::BadText));
    }

    #[test]
    fn whisper_profiles_are_bounded() {
        let mut b = vec![C_SET_WHISPER, 1, 0, (MAX_WHISPER_TARGETS + 1) as u8];
        b.extend(std::iter::repeat(0).take(64));
        assert_eq!(Control::decode(&b), Err(DecodeError::BadText));
        assert_eq!(Control::decode(&[C_SET_WHISPER, 1, 0, 1, 9, 0, 0, 0, 0]), Err(DecodeError::UnknownKind(9)));
        let many: Vec<_> = (0..40).map(|i| WhisperTarget::Channel { id: i }).collect();
        let Control::SetWhisper { targets, .. } = Control::decode(&Control::SetWhisper { slot: 1, forced: false, targets: many }.encode()).unwrap() else { unreachable!() };
        assert_eq!(targets.len(), MAX_WHISPER_TARGETS, "trop de destinataires : tronqué à l'envoi");
    }

    #[test]
    fn long_text_is_truncated_on_a_char_boundary() {
        let text = "é".repeat(400); // 800 octets
        let Control::Say { text: back } = Control::decode(&Control::Say { text }.encode()).unwrap() else { unreachable!() };
        assert!(back.len() <= MAX_CHAT && back.chars().all(|c| c == 'é'));
    }

    #[test]
    fn channel_password_is_never_printed() {
        let c = Control::SetChannel { channel: 1, password: Secret("hunter2".into()) };
        assert!(!format!("{c:?}").contains("hunter2"));
    }

    #[test]
    fn chat_sanitizing() {
        assert_eq!(sanitize_chat("  salut  "), Some("salut".into()));
        assert_eq!(sanitize_chat("   "), None);
        assert_eq!(sanitize_chat("a\u{0007}b"), None);
        assert_eq!(sanitize_chat("a\nb"), None);
    }
}
