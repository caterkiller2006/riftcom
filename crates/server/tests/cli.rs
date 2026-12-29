//! Le programme `riftcom-server` lui-même, comme systemd ou Docker le lancent.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, Command, Stdio};

fn server(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_riftcom-server"));
    c.env_clear().env("RIFTCOM_DATA", dir).env("RIFTCOM_PASSWORD", "secret").stderr(Stdio::piped()).stdout(Stdio::piped());
    if let Some(root) = std::env::var_os("SystemRoot") {
        c.env("SystemRoot", root); // Windows en a besoin pour ouvrir une prise réseau
    }
    c
}

/// Lit le journal du premier démarrage : l'empreinte et la clé administrateur.
fn started(log: &mut BufReader<ChildStderr>) -> (String, Option<String>) {
    let (mut print, mut key) = (String::new(), None);
    for line in log.lines() {
        let line = line.unwrap();
        if let Some(f) = line.strip_prefix("Empreinte du serveur : ") {
            print = f.to_string();
        }
        if line.trim().starts_with("RFC-") {
            key = Some(line.trim().to_string());
        }
        if line.contains("token admin") {
            break;
        }
    }
    (print, key)
}

fn temp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("riftcom-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn the_data_folder_is_created_a_key_can_be_made_and_the_stop_signal_is_obeyed() {
    let dir = temp();
    let mut child = server(&dir).arg("127.0.0.1:0").spawn().unwrap();
    let mut log = BufReader::new(child.stderr.take().unwrap()); // gardé ouvert : le serveur y écrit encore en s'arrêtant
    let (print, key) = started(&mut log);
    assert!(print.len() > 20 && key.is_some(), "{print} {key:?}");
    for f in ["riftcom_server.key", "riftcom_channels.json", "riftcom_groups.json", "riftcom_tokens.json"] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    let out = server(&dir).args(["token", "admin"]).output().unwrap();
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("RFC-"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(dir.clone()), mode(dir.join("riftcom_server.key"))), (0o700, 0o600));
        assert!(Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap().success());
        let since = std::time::Instant::now();
        assert!(child.wait().unwrap().success(), "arrêt normal, pas une erreur");
        assert!(since.elapsed().as_secs() < 3);
        assert!(log.lines().any(|l| l.unwrap().starts_with("Arrêt demandé")));
    }
    #[cfg(not(unix))]
    {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
