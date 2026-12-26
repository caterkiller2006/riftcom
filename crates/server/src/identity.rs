//! Clé d'identité du serveur : générée au premier lancement, puis conservée dans un fichier.
//! Son empreinte est ce que les clients vérifient (et mémorisent) à leur première connexion.

use std::fs;
use std::io;
use std::path::Path;

use riftcom_protocol::ServerIdentity;

/// Charge la clé depuis `path`, ou la crée si le fichier n'existe pas.
/// Renvoie `(identité, créée_maintenant)`.
pub fn load_or_create(path: &Path) -> io::Result<(ServerIdentity, bool)> {
    match fs::read(path) {
        Ok(bytes) => {
            let secret: [u8; 32] = bytes
                .as_slice()
                .try_into()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, format!("{} : fichier de clé invalide (32 octets attendus)", path.display())))?;
            Ok((ServerIdentity::from_bytes(secret), false))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let id = ServerIdentity::generate();
            write_private(path, &id.secret_bytes())?;
            Ok((id, true))
        }
        Err(e) => Err(e),
    }
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(data)
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    // Sous Windows, le fichier hérite des droits du dossier de l'utilisateur.
    fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f| std::io::Write::write_all(&mut f, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_created_then_reloaded_identically() {
        let dir = std::env::temp_dir().join(format!("riftcom-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("server.key");
        let _ = fs::remove_file(&path);
        let (a, created) = load_or_create(&path).unwrap();
        assert!(created);
        let (b, created) = load_or_create(&path).unwrap();
        assert!(!created);
        assert_eq!(a.public(), b.public());
        fs::write(&path, b"trop court").unwrap();
        assert!(load_or_create(&path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
