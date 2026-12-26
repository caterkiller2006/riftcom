//! Avatars côté client : mon image (gardée dans le dossier de configuration, renvoyée à chaque connexion) et le cache des
//! images des autres, rangées par empreinte. Une image ne se télécharge donc qu'une fois, tous serveurs confondus.

use std::fs;
use std::path::{Path, PathBuf};

use riftcom_protocol::{avatar_hash, sniff_image, AvatarHash, MAX_AVATAR};

/// Nombre d'images gardées en cache ; les plus anciennes sont supprimées au-delà.
const CACHE_LIMIT: usize = 200;

pub fn hash_to_hex(h: &AvatarHash) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hex_to_hash(s: &str) -> Option<AvatarHash> {
    if s.len() != 32 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None; // le nom de fichier vient de l'interface : jamais de chemin arbitraire
    }
    let mut h = [0u8; 16];
    for (i, b) in h.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(h)
}

fn cache_dir(config: &Path) -> PathBuf {
    config.join("avatar_cache")
}

pub fn load_cached(config: &Path, hash: &AvatarHash) -> Option<Vec<u8>> {
    fs::read(cache_dir(config).join(hash_to_hex(hash))).ok()
}

pub fn has_cached(config: &Path, hash: &AvatarHash) -> bool {
    cache_dir(config).join(hash_to_hex(hash)).is_file()
}

pub fn store_cached(config: &Path, hash: &AvatarHash, data: &[u8]) {
    let dir = cache_dir(config);
    if fs::create_dir_all(&dir).is_err() || fs::write(dir.join(hash_to_hex(hash)), data).is_err() {
        return; // le cache est facultatif
    }
    prune(&dir);
}

fn prune(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<_> = rd.filter_map(Result::ok).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    if files.len() <= CACHE_LIMIT {
        return;
    }
    files.sort();
    for (_, p) in files.iter().take(files.len() - CACHE_LIMIT) {
        let _ = fs::remove_file(p);
    }
}

fn own_path(config: &Path) -> PathBuf {
    config.join("avatar.img")
}

pub fn load_own(config: &Path) -> Option<Vec<u8>> {
    let d = fs::read(own_path(config)).ok()?;
    (d.len() <= MAX_AVATAR && sniff_image(&d).is_some()).then_some(d)
}

/// Vérifie une image choisie par l'utilisateur ; renvoie son empreinte.
pub fn validate(data: &[u8]) -> Result<AvatarHash, String> {
    if data.len() > MAX_AVATAR {
        return Err(format!("L'image est trop lourde ({} Ko au maximum).", MAX_AVATAR / 1024));
    }
    if sniff_image(data).is_none() {
        return Err("Format d'image non pris en charge (PNG, JPEG ou WebP).".into());
    }
    Ok(avatar_hash(data))
}

pub fn save_own(config: &Path, data: &[u8]) -> Result<(), String> {
    fs::create_dir_all(config).map_err(|e| e.to_string())?;
    fs::write(own_path(config), data).map_err(|e| format!("Impossible d'enregistrer l'avatar : {e}"))
}

pub fn remove_own(config: &Path) {
    let _ = fs::remove_file(own_path(config));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip_and_path_safety() {
        let h = [0xAB; 16];
        assert_eq!(hex_to_hash(&hash_to_hex(&h)), Some(h));
        assert_eq!(hex_to_hash("../../etc/passwd"), None);
        assert_eq!(hex_to_hash(&"g".repeat(32)), None);
        assert_eq!(hex_to_hash("abcd"), None);
    }

    #[test]
    fn validation_refuses_big_and_unknown_images() {
        let png = [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], &[0; 100]].concat();
        assert!(validate(&png).is_ok());
        assert!(validate(&vec![0xFF; MAX_AVATAR + 1]).is_err());
        assert!(validate(b"<svg></svg>").is_err());
    }
}
