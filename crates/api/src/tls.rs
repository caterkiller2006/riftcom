//! Certificat HTTPS : fourni par l'administrateur (par exemple Let's Encrypt), ou auto-signé et généré une fois.
//! Un certificat auto-signé n'est pas validé par une autorité : le client l'« épingle » grâce à l'empreinte affichée au démarrage.

use std::io;
use std::path::Path;

use sha2::{Digest, Sha256};

pub struct Material {
    /// Empreinte SHA-256 du certificat, `AA:BB:…` (celle que montre `openssl x509 -fingerprint -sha256`).
    pub fingerprint: String,
    pub self_signed: bool,
}

pub fn fingerprint_of(der: &[u8]) -> String {
    Sha256::digest(der).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

fn bad(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Vérifie que les fichiers PEM contiennent un certificat et une clé privée, et renvoie l'empreinte du premier certificat.
pub fn inspect(cert: &Path, key: &Path) -> io::Result<String> {
    let mut r = io::BufReader::new(std::fs::File::open(cert).map_err(|e| io::Error::new(e.kind(), format!("{} : {e}", cert.display())))?);
    let first = rustls_pemfile::certs(&mut r).next().ok_or_else(|| bad(format!("{} : aucun certificat PEM", cert.display())))??;
    let mut r = io::BufReader::new(std::fs::File::open(key).map_err(|e| io::Error::new(e.kind(), format!("{} : {e}", key.display())))?);
    rustls_pemfile::private_key(&mut r)?.ok_or_else(|| bad(format!("{} : aucune clé privée PEM", key.display())))?;
    Ok(fingerprint_of(first.as_ref()))
}

/// Utilise `cert` / `key` s'ils existent, sinon (et seulement si `generate`) crée un certificat auto-signé valable pour `names`.
pub fn prepare(cert: &Path, key: &Path, generate: bool, names: &[String]) -> io::Result<Material> {
    let exists = cert.exists() && key.exists();
    if !exists {
        if !generate {
            return Err(bad(format!("certificat ou clé introuvable ({} / {})", cert.display(), key.display())));
        }
        let mut sans: Vec<String> = vec!["localhost".into(), "127.0.0.1".into(), "::1".into()];
        sans.extend(names.iter().cloned());
        sans.dedup();
        let generated = rcgen::generate_simple_self_signed(sans).map_err(|e| bad(format!("génération du certificat : {e}")))?;
        std::fs::write(cert, generated.cert.pem())?;
        std::fs::write(key, generated.key_pair.serialize_pem())?;
    }
    Ok(Material { fingerprint: inspect(cert, key)?, self_signed: !exists })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_self_signed_certificate_is_created_once_and_keeps_its_fingerprint() {
        let dir = std::env::temp_dir().join(format!("riftcom-tls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (c, k) = (dir.join("c.pem"), dir.join("k.pem"));
        assert!(prepare(&c, &k, false, &[]).is_err(), "sans génération : erreur claire");
        let first = prepare(&c, &k, true, &["api.exemple.fr".into()]).unwrap();
        assert!(first.self_signed && first.fingerprint.len() == 32 * 3 - 1, "{}", first.fingerprint);
        let again = prepare(&c, &k, true, &[]).unwrap();
        assert!(!again.self_signed && again.fingerprint == first.fingerprint, "réutilisé, pas régénéré");
        std::fs::write(&k, "pas une clé").unwrap();
        assert!(prepare(&c, &k, true, &[]).is_err(), "clé illisible refusée");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
