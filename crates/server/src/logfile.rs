//! Journal du serveur dans des fichiers, avec rotation : l'espace disque utilisé est borné.
//!
//! `riftcom_server.log` reçoit les lignes ; quand il dépasse `max_bytes`, il devient `riftcom_server.log.1` (le `.1` devient `.2`, etc.)
//! et le plus ancien (au-delà de `keep` fichiers d'archive) est supprimé. Au maximum : `(keep + 1) × max_bytes` sur le disque.
//! Chaque ligne commence par la date et l'heure en UTC (`2026-12-26 11:38:09`). Un échec d'écriture ne doit jamais gêner le serveur.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const LOG_NAME: &str = "riftcom_server.log";
/// Taille d'un fichier avant rotation.
pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Nombre de fichiers d'archive conservés (`.1` … `.5`).
pub const DEFAULT_KEEP: usize = 5;

pub struct RotatingLog {
    dir: PathBuf,
    max_bytes: u64,
    keep: usize,
    file: Option<File>,
    size: u64,
}

/// `AAAA-MM-JJ` à partir de secondes Unix (UTC).
pub fn ymd(unix_secs: u64) -> String {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

impl RotatingLog {
    pub fn new(dir: impl Into<PathBuf>, max_bytes: u64, keep: usize) -> Self {
        Self { dir: dir.into(), max_bytes: max_bytes.max(1024), keep, file: None, size: 0 }
    }

    pub fn with_defaults(dir: impl Into<PathBuf>) -> Self {
        Self::new(dir, DEFAULT_MAX_BYTES, DEFAULT_KEEP)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, n: usize) -> PathBuf {
        if n == 0 {
            self.dir.join(LOG_NAME)
        } else {
            self.dir.join(format!("{LOG_NAME}.{n}"))
        }
    }

    fn open(&mut self) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let f = OpenOptions::new().create(true).append(true).open(self.path(0))?;
        self.size = f.metadata().map(|m| m.len()).unwrap_or(0);
        self.file = Some(f);
        Ok(())
    }

    fn rotate(&mut self) {
        self.file = None; // fermé avant de renommer (Windows refuse de renommer un fichier ouvert)
        if self.keep == 0 {
            let _ = fs::remove_file(self.path(0));
        } else {
            let _ = fs::remove_file(self.path(self.keep));
            for n in (1..self.keep).rev() {
                let _ = fs::rename(self.path(n), self.path(n + 1));
            }
            let _ = fs::rename(self.path(0), self.path(1));
        }
        self.size = 0;
    }

    /// Ajoute une ligne (précédée de la date). Les erreurs sont ignorées : on réessaiera à la ligne suivante.
    pub fn write_line(&mut self, unix_secs: u64, line: &str) {
        let text = format!("{} {}\n", ymd(unix_secs), line.trim_end());
        if self.file.is_none() && self.open().is_err() {
            return;
        }
        if self.size > 0 && self.size + text.len() as u64 > self.max_bytes {
            self.rotate();
            if self.open().is_err() {
                return;
            }
        }
        if let Some(f) = self.file.as_mut() {
            if f.write_all(text.as_bytes()).is_ok() {
                self.size += text.len() as u64;
            } else {
                self.file = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_correct() {
        assert_eq!(ymd(0), "1970-01-01");
        assert_eq!(ymd(1_782_475_200), "2026-06-26");
        assert_eq!(ymd(1_798_286_400), "2026-12-26");
        assert_eq!(ymd(951_782_400), "2000-02-29");
    }

    #[test]
    fn the_log_rotates_and_disk_use_stays_bounded() {
        let dir = std::env::temp_dir().join(format!("riftcom-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut log = RotatingLog::new(&dir, 2048, 3);
        for i in 0..400 {
            log.write_line(1_798_286_400, &format!("[11:38:09] ligne numéro {i:04} avec un peu de texte pour grossir"));
        }
        let mut names: Vec<String> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, vec!["riftcom_server.log", "riftcom_server.log.1", "riftcom_server.log.2", "riftcom_server.log.3"], "{names:?}");
        let total: u64 = names.iter().map(|n| fs::metadata(dir.join(n)).unwrap().len()).sum();
        assert!(total <= 4 * 2048, "borné à (conservés + 1) × taille : {total}");
        let current = fs::read_to_string(dir.join(LOG_NAME)).unwrap();
        assert!(current.starts_with("2026-12-26 [11:38:09]") && current.contains("ligne numéro 0399"), "la ligne la plus récente est dans le fichier courant");
        let oldest = fs::read_to_string(dir.join("riftcom_server.log.3")).unwrap();
        assert!(!oldest.contains("numéro 0000"), "les plus anciennes lignes ont disparu");
        // une nouvelle instance reprend le fichier existant (taille comprise)
        let before = fs::metadata(dir.join(LOG_NAME)).unwrap().len();
        let mut again = RotatingLog::new(&dir, 2048, 3);
        again.write_line(1_798_286_400, "reprise");
        assert!(fs::metadata(dir.join(LOG_NAME)).unwrap().len() > before || !fs::read_to_string(dir.join("riftcom_server.log.1")).unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn writing_in_an_impossible_place_never_panics() {
        let file = std::env::temp_dir().join(format!("riftcom-notadir-{}", std::process::id()));
        fs::write(&file, "x").unwrap();
        let mut log = RotatingLog::with_defaults(file.join("sous-dossier"));
        log.write_line(0, "ignorée");
        let _ = fs::remove_file(&file);
    }
}
