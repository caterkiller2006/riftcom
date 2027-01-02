//! Objets échangés avec l'interface (sérialisés en JSON).

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChannelDto {
    pub id: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub max_users: u16,
    pub bitrate_kbps: u16,
    pub has_password: bool,
    /// Réservé à certains rôles.
    pub restricted: bool,
    /// Rang parmi les salons de même parent (ordre d'affichage voulu par l'administrateur).
    pub position: u16,
    /// Salon d'arrivée par défaut.
    pub is_default: bool,
    /// Rôles admis dans ce salon (connu seulement de ceux qui gèrent les salons ; vide sinon).
    pub access_groups: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GroupDto {
    pub name: String,
    pub display: String,
    /// « #rrggbb ».
    pub color: String,
    pub priority: u16,
    /// Permissions du rôle (connues seulement de ceux qui gèrent les rôles ; vide sinon).
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BanDto {
    /// Identifiant stable (16 chiffres hexadécimaux), à renvoyer à `unban`.
    pub uid: String,
    pub nick: String,
    pub reason: String,
    pub by: String,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UserDto {
    pub session: u32,
    /// Identifiant stable de la personne sur ce serveur (16 chiffres hexadécimaux) : ne change ni avec le pseudo ni avec la
    /// session. C'est lui que les profils de chuchotement et les messages privés retiennent.
    pub uid: String,
    pub nick: String,
    pub channel: u32,
    pub muted: bool,
    pub deafened: bool,
    pub speaking: bool,
    /// Voix chuchotée en cours : « whisper », « announce » (annonce forcée), ou vide. Pour les autres, seulement si c'est à nous
    /// qu'ils chuchotent (le serveur n'en dit rien aux tiers) ; pour soi-même, quand on parle dans un profil.
    pub whisper: &'static str,
    /// Volume local de cet utilisateur, en % (100 = d'origine).
    pub volume: u32,
    /// Coupé pour nous seulement.
    pub local_muted: bool,
    /// Trames perdues parmi celles reçues de lui (%), s'il parle en ce moment.
    pub loss_percent: Option<f32>,
    /// Noms des rôles de l'utilisateur.
    pub groups: Vec<String>,
    /// Réduit au silence par un administrateur : on ne l'entend plus.
    pub silenced: bool,
    /// Cette personne a coupé mon son chez elle.
    pub muted_you: bool,
    /// Empreinte de son avatar (32 chiffres hexadécimaux), vide s'il n'en a pas. L'image s'obtient avec `Engine::avatar_data`.
    pub avatar: String,
}

/// Annonce forcée en cours d'écoute : à afficher dans l'application (bandeau), jamais en fenêtre par-dessus un jeu.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AnnouncementDto {
    pub session: u32,
    pub nick: String,
    /// Rôle le plus haut de l'émetteur (nom affiché et couleur), s'il en a un.
    pub role: Option<GroupDto>,
}

/// État d'un profil de chuchotement.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WhisperStatusDto {
    pub slot: u8,
    pub name: String,
    pub forced: bool,
    pub key: Option<String>,
    /// Enregistré sur le serveur : tu as le droit, et au moins un destinataire existe en ce moment.
    pub active: bool,
}

/// Présentation du serveur (images : empreintes en hexadécimal, vides s'il n'y en a pas).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ServerProfileDto {
    pub name: String,
    pub icon: String,
    pub banner: String,
    pub link: String,
    pub slots: u16,
    pub reserved: u16,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct StateDto {
    pub connected: bool,
    pub server: String,
    pub server_fingerprint: String,
    /// Version du logiciel du serveur (vide si le serveur ne l'annonce pas).
    pub server_version: String,
    /// Présentation du serveur ; `None` : serveur antérieur à la 0.33.0.
    pub server_profile: Option<ServerProfileDto>,
    pub me: u32,
    pub current_channel: Option<u32>,
    pub channels: Vec<ChannelDto>,
    pub users: Vec<UserDto>,
    /// Bannis (vide tant qu'on ne les a pas demandés avec `Engine::request_bans`, ou sans la permission « ban »).
    pub bans: Vec<BanDto>,
    pub muted: bool,
    pub deafened: bool,
    pub rtt_ms: u64,
    pub avg_loss_percent: f32,
    pub master_volume: u32,
    /// Rôles définis par le serveur, du plus haut au plus bas.
    pub groups: Vec<GroupDto>,
    pub my_groups: Vec<String>,
    /// Mes permissions (« kick », « ban », « rename_users », « manage_groups », « whisper », …).
    pub permissions: Vec<String>,
    pub my_priority: u16,
    pub announcement: Option<AnnouncementDto>,
    /// Nom du profil de chuchotement que tu es en train d'utiliser (touche tenue).
    pub whispering: Option<String>,
    pub whispers: Vec<WhisperStatusDto>,
    /// Message d'arrivée ; `None` : serveur trop ancien (avant 0.30.0). Le texte n'est rempli que si j'ai « edit_welcome ».
    pub welcome: Option<WelcomeDto>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WelcomeDto {
    /// Dans une fenêtre à fermer, plutôt que dans le chat.
    pub popup: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChatDto {
    pub session: u32,
    pub nick: String,
    pub channel: u32,
    pub channel_name: String,
    /// Secondes Unix.
    pub at: u64,
    pub text: String,
}

/// Message privé reçu (jamais conservé par le serveur ; l'interface le garde le temps de la session).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PrivateDto {
    pub session: u32,
    /// Identifiant stable de l'expéditeur (voir `UserDto::uid`) ; vide s'il vient de quitter le serveur.
    pub uid: String,
    pub nick: String,
    /// Secondes Unix.
    pub at: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StatusDto {
    /// « connecting », « connected » ou « disconnected ».
    pub phase: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TrustPrompt {
    pub host: String,
    pub fingerprint: String,
    /// « unknown » (première connexion) ou « mismatch » (l'empreinte a changé).
    pub kind: String,
    pub expected: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MicDto {
    pub level: f32,
    pub speaking: bool,
    /// Micro coupé le temps d'un son du soundboard.
    pub cut: bool,
    /// Le son du micro arrive saturé du système (dit une fois à chaque constat).
    pub clipping: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct KeyCaptureDto {
    /// Nom de la touche choisie, ou `None` (annulé, délai dépassé, clavier illisible).
    pub key: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct DevicesDto {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub default_input: Option<String>,
    pub default_output: Option<String>,
}

/// Son du soundboard en cours.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SoundPlayingDto {
    pub row: u8,
    pub col: u8,
    /// Écouté par moi seul, rien n'est envoyé.
    pub solo: bool,
    pub seconds: f32,
}

/// Tout ce que le moteur peut signaler à l'interface.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum UiEvent {
    Status(StatusDto),
    State(StateDto),
    Chat(ChatDto),
    Private(PrivateDto),
    /// Les réglages ont été modifiés par le moteur (destinataires de chuchotement reconnus ou renommés) : relire.
    SettingsChanged,
    /// Ligne d'activité (arrivée, départ, déplacement…) ; `channel` : salon concerné, s'il y en a un.
    System { text: String, channel: Option<u32>, at: u64 },
    Notice(String),
    /// Message d'arrivée du serveur, à montrer maintenant (pseudo déjà inséré).
    Welcome { popup: bool, text: String, server: String, channel: Option<u32>, at: u64 },
    Trust(TrustPrompt),
    /// Le raccourci a fait passer le micro à cet onglet : l'interface doit le montrer.
    TabSwitched(usize),
    /// Un son du soundboard démarre ; `None` : il est fini ou arrêté.
    Sound(Option<SoundPlayingDto>),
    Mic(MicDto),
    KeyCaptured(KeyCaptureDto),
    /// L'image de cet avatar (empreinte) est maintenant disponible localement.
    Avatar(String),
    /// Une clé de privilège demandée est prête (affichée une seule fois à l'administrateur).
    TokenCreated { group: String, token: String },
    /// La liste des salons demandée (JSON) est arrivée.
    ChannelsExported { json: String },
    /// Résultat de l'envoi d'une liste de salons.
    ChannelsImported { ok: bool, text: String },
}
