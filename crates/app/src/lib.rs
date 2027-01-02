//! Moteur de l'application de bureau Riftcom.
//!
//! Ce crate ne dépend d'aucune bibliothèque d'interface : il expose un `Engine` que l'on commande
//! (connexion, chat, changement de salon, réglages…) et qui renvoie des `UiEvent` sérialisables
//! (état complet, chat, notices, demandes de confiance). Le shell Tauri n'est qu'un adaptateur
//! entre ces appels et la page web.

pub use riftcom_client::avatars;
pub use riftcom_client::b64;
pub mod dto;
pub mod engine;
#[cfg(target_os = "linux")]
mod portal;
mod mic_test;
pub mod mic_volume;
pub mod ptt;
pub mod secrets;
pub mod servers;
pub mod settings;
pub mod soundboard;
pub mod sounds;
pub mod targets;
pub mod themes;
pub mod volumes;
#[cfg(target_os = "linux")]
mod x11keys;

/// Version de l'application (celle de tout l'espace de travail : `Cargo.toml` à la racine).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Version du protocole réseau : client et serveur doivent être identiques.
pub const PROTOCOL: u8 = riftcom_protocol::frame::VERSION;

pub use engine::TABS;
pub use dto::{AnnouncementDto, WhisperStatusDto, ChannelDto, ChatDto, DevicesDto, GroupDto, KeyCaptureDto, MicDto, PrivateDto, SoundPlayingDto, StateDto, StatusDto, TrustPrompt, UiEvent, UserDto, WelcomeDto};
pub use engine::{ConnectRequest, Engine, EngineConfig};
pub use riftcom_client::trust::config_dir;
pub use soundboard::{Board, Pad};
pub use settings::{LegacyTarget, SavedServer, Settings, TargetKind, WhisperProfileCfg, WhisperTargetCfg};
