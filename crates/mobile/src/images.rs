//! Images : mon avatar, ceux des autres, l'icône et la bannière du serveur. Chacune n'est téléchargée qu'une fois.

use std::collections::HashSet;
use std::path::Path;

use riftcom_client::session::Session;
use riftcom_client::{avatars, b64};
use riftcom_protocol::{sniff_image, AvatarHash, NO_AVATAR};

/// Empreinte lisible, vide s'il n'y a pas d'image.
pub fn name(hash: Option<&AvatarHash>) -> String {
    hash.filter(|h| **h != NO_AVATAR).map(avatars::hash_to_hex).unwrap_or_default()
}

/// Demande au serveur les images annoncées qui manquent ; `asked` : celles déjà demandées pendant cette connexion.
pub fn request_missing(dir: &Path, s: &Session, asked: &mut HashSet<AvatarHash>) {
    let st = s.snapshot();
    let profile = st.server_profile.iter().flat_map(|p| [p.icon, p.banner]);
    for h in profile.chain(st.avatars.values().copied()) {
        if h != NO_AVATAR && !avatars::has_cached(dir, &h) && asked.insert(h) {
            s.request_avatar(h);
        }
    }
}

fn data_url(data: &[u8]) -> Option<String> {
    Some(format!("data:{};base64,{}", sniff_image(data)?, b64::encode(data)))
}

/// Image déjà reçue, sous forme d'adresse « data: » (vide sinon).
pub fn cached(dir: &Path, hash: &str) -> String {
    avatars::hex_to_hash(hash).and_then(|h| avatars::load_cached(dir, &h)).and_then(|d| data_url(&d)).unwrap_or_default()
}

pub fn own(dir: &Path) -> String {
    avatars::load_own(dir).and_then(|d| data_url(&d)).unwrap_or_default()
}
