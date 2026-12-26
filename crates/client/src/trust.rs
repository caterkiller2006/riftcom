//! Mémoire des serveurs de confiance (« known_hosts » à la SSH).
//!
//! À la première connexion, l'utilisateur vérifie l'empreinte du serveur auprès de son administrateur ;
//! elle est ensuite mémorisée. Si elle change, la connexion est refusée : soit le serveur a été
//! réinstallé, soit quelqu'un se fait passer pour lui.

use std::fs;
use std::io;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum Trust {
    Known,
    Unknown,
    /// Le serveur est connu, mais avec une autre empreinte.
    Mismatch { expected: String },
}

/// Dossier de configuration de Riftcom : `%APPDATA%\\Riftcom` sous Windows, `~/.config/riftcom` ailleurs.
pub fn config_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join("Riftcom")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config").join("riftcom")
    } else {
        PathBuf::from(".")
    }
}

/// Ancien dossier de configuration (du temps où le projet s'appelait OpenVox).
pub fn legacy_config_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join("OpenVox")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config").join("openvox")
    } else {
        PathBuf::from("./openvox")
    }
}

/// Première utilisation de Riftcom : reprend, par copie, les fichiers de l'ancien dossier OpenVox (identité, réglages,
/// serveurs connus, avatars en cache), sans jamais écraser un fichier déjà présent ni rien supprimer d'ancien.
/// Ne fait rien si une identité existe déjà ici (migration déjà faite, ou installation neuve) ou s'il n'y a rien à reprendre.
/// Renvoie le nombre de fichiers copiés.
pub fn migrate_legacy_config(dir: &std::path::Path, legacy: &std::path::Path) -> usize {
    fn copy_tree(from: &std::path::Path, to: &std::path::Path, depth: u8) -> usize {
        let Ok(entries) = std::fs::read_dir(from) else { return 0 };
        let mut n = 0;
        for e in entries.flatten() {
            let (src, dst) = (e.path(), to.join(e.file_name()));
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_file() {
                if !dst.exists() && std::fs::create_dir_all(to).is_ok() && std::fs::copy(&src, &dst).is_ok() {
                    n += 1;
                }
            } else if kind.is_dir() && depth > 0 {
                n += copy_tree(&src, &dst, depth - 1);
            }
        }
        n
    }
    if dir.join("identity.key").exists() || !legacy.is_dir() {
        return 0;
    }
    copy_tree(legacy, dir, 3)
}

/// `migrate_legacy_config` avec les dossiers habituels ; à appeler une fois au lancement.
pub fn migrate_legacy_config_default() -> usize {
    migrate_legacy_config(&config_dir(), &legacy_config_dir())
}

pub struct KnownServers {
    path: PathBuf,
}

impl KnownServers {
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// `%APPDATA%\Riftcom\known_servers.txt` sous Windows, `~/.config/riftcom/known_servers.txt` ailleurs.
    pub fn default_path() -> PathBuf {
        config_dir().join("known_servers.txt")
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn check(&self, host: &str, fingerprint: &str) -> Trust {
        let Ok(content) = fs::read_to_string(&self.path) else { return Trust::Unknown };
        for line in content.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(h), Some(f)) = (parts.next(), parts.next()) {
                if h == host {
                    return if f.eq_ignore_ascii_case(fingerprint) {
                        Trust::Known
                    } else {
                        Trust::Mismatch { expected: f.to_string() }
                    };
                }
            }
        }
        Trust::Unknown
    }

    /// Remplace l'empreinte mémorisée pour `host` (ou l'ajoute si le serveur est inconnu),
    /// sans toucher aux autres serveurs.
    pub fn replace(&self, host: &str, fingerprint: &str) -> io::Result<()> {
        let content = fs::read_to_string(&self.path).unwrap_or_default();
        let mut out = String::new();
        let mut done = false;
        for line in content.lines() {
            if line.split_whitespace().next() == Some(host) {
                if !done {
                    out.push_str(&format!("{host} {fingerprint}\n"));
                    done = true;
                }
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        if !done {
            out.push_str(&format!("{host} {fingerprint}\n"));
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.path, out)
    }

    pub fn remember(&self, host: &str, fingerprint: &str) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut content = fs::read_to_string(&self.path).unwrap_or_default();
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!("{host} {fingerprint}\n"));
        fs::write(&self.path, content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_openvox_folder_is_copied_once_and_nothing_is_overwritten() {
        let base = std::env::temp_dir().join(format!("riftcom-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("OpenVox"), base.join("Riftcom"));
        assert_eq!(migrate_legacy_config(&new, &old), 0, "pas d'ancien dossier");
        std::fs::create_dir_all(old.join("avatars")).unwrap();
        std::fs::write(old.join("identity.key"), "ID").unwrap();
        std::fs::write(old.join("settings.json"), "{\"nick\":\"David\"}").unwrap();
        std::fs::write(old.join("known_servers.txt"), "h AA").unwrap();
        std::fs::write(old.join("avatars").join("ab.png"), "PNG").unwrap();
        // Des réglages déjà créés dans le nouveau dossier ne sont pas écrasés.
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("settings.json"), "{\"nick\":\"Neuf\"}").unwrap();
        assert_eq!(migrate_legacy_config(&new, &old), 3);
        assert_eq!(std::fs::read_to_string(new.join("identity.key")).unwrap(), "ID");
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "{\"nick\":\"Neuf\"}");
        assert!(new.join("avatars").join("ab.png").exists());
        assert!(old.join("identity.key").exists(), "copie : l'ancien dossier reste intact");
        // Une seconde fois : l'identité est déjà là, rien ne bouge.
        std::fs::write(old.join("nouveau.txt"), "x").unwrap();
        assert_eq!(migrate_legacy_config(&new, &old), 0);
        assert!(!new.join("nouveau.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn unknown_then_known_then_mismatch() {
        let dir = std::env::temp_dir().join(format!("riftcom-trust-{}", std::process::id()));
        let ks = KnownServers::at(dir.join("sub").join("known.txt"));
        assert_eq!(ks.check("a:9987", "AAAA"), Trust::Unknown);
        ks.remember("a:9987", "AAAA").unwrap();
        ks.remember("b:9987", "BBBB").unwrap();
        assert_eq!(ks.check("a:9987", "aaaa"), Trust::Known);
        assert_eq!(ks.check("b:9987", "BBBB"), Trust::Known);
        assert_eq!(ks.check("a:9987", "CCCC"), Trust::Mismatch { expected: "AAAA".into() });
        assert_eq!(ks.check("c:9987", "AAAA"), Trust::Unknown);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_updates_only_the_given_server() {
        let dir = std::env::temp_dir().join(format!("riftcom-trust-replace-{}", std::process::id()));
        let ks = KnownServers::at(dir.join("known.txt"));
        ks.remember("a:9987", "AAAA").unwrap();
        ks.remember("b:9987", "BBBB").unwrap();
        ks.replace("a:9987", "NEW1").unwrap();
        assert_eq!(ks.check("a:9987", "NEW1"), Trust::Known);
        assert_eq!(ks.check("a:9987", "AAAA"), Trust::Mismatch { expected: "NEW1".into() });
        assert_eq!(ks.check("b:9987", "BBBB"), Trust::Known, "l'autre serveur est intact");
        ks.replace("c:9987", "CCCC").unwrap(); // inconnu : ajouté
        assert_eq!(ks.check("c:9987", "CCCC"), Trust::Known);
        let lines = fs::read_to_string(ks.path()).unwrap().lines().count();
        assert_eq!(lines, 3, "pas de doublons");
        let _ = fs::remove_dir_all(&dir);
    }
}
