//! Fichier d'identité de l'utilisateur : `identity.key` dans le dossier de configuration de Riftcom.
//!
//! Elle est créée au premier lancement. Qui possède ce fichier peut se faire passer pour son propriétaire sur
//! les serveurs où il a des droits : il ne doit être ni partagé ni publié. Pour changer d'ordinateur, copie-le.

use std::fs;
use std::io;
use std::path::Path;

use riftcom_protocol::Identity;

pub fn load_or_create(path: &Path) -> io::Result<Identity> {
    match fs::read(path) {
        Ok(bytes) => {
            let secret: [u8; 32] = bytes
                .as_slice()
                .try_into()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, format!("{} : fichier d'identité invalide (32 octets attendus)", path.display())))?;
            Ok(Identity::from_bytes(secret))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let id = Identity::generate();
            write_private(path, &id.secret_bytes())?;
            Ok(id)
        }
        Err(e) => Err(e),
    }
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(data)
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    // Sous Windows, le fichier hérite des droits du profil de l'utilisateur.
    use std::io::Write;
    fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_once_then_reloaded_identically() {
        let dir = std::env::temp_dir().join(format!("riftcom-idstore-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("sub").join("identity.key");
        let a = load_or_create(&path).unwrap();
        let b = load_or_create(&path).unwrap();
        assert_eq!(a.public(), b.public());
        fs::write(&path, b"trop court").unwrap();
        assert!(load_or_create(&path).is_err(), "un fichier abîmé n'est jamais remplacé en silence");
        let _ = fs::remove_dir_all(&dir);
    }
}
