//! Client Riftcom, jalon 2 : micro -> Opus -> UDP, et UDP -> Opus -> haut-parleurs.
//!
//! Tout ce qui ne touche pas aux cartes son vit dans des modules purs et testables
//! (`codec`, `resample`, `reorder`, `playout`, `net`) ; seul `audio` parle à `cpal`.

#[cfg(feature = "audio")]
pub mod audio;
pub mod avatars;
pub mod b64;
pub mod codec;
pub mod control;
pub mod echo;
pub mod identity_store;
pub mod net;
pub mod playout;
pub mod reorder;
pub mod resample;
pub mod session;
pub mod state;
pub mod trust;
