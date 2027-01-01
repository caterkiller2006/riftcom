//! Mise à jour en un clic : télécharge l'installeur publié sur GitHub, vérifie sa signature, puis le lance.
//!
//! Ce module sert au client et à l'application serveur (qui l'inclut avec `#[path]`) : seuls changent `tauri.conf.json`
//! (adresse du fichier de version) et ce qu'il faut arrêter avant d'installer.
//!
//! Le téléchargement et l'installation sont séparés : on peut télécharger pendant une conversation et n'installer
//! (donc fermer l'application) que lorsque l'utilisateur le décide. Un fichier dont la signature ne correspond pas à la
//! clé publique de `tauri.conf.json`, ou signé pour une autre version, n'est jamais lancé.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// Événement envoyé à la page pendant le téléchargement : pourcentage entier.
const PROGRESS_EVENT: &str = "riftcom-update";

#[derive(Default)]
struct Inner {
    downloading: bool,
    ready: Option<(Update, Vec<u8>)>,
}

/// Mise à jour téléchargée et vérifiée, en attente d'installation.
pub struct UpdateState {
    inner: Mutex<Inner>,
    exiting: AtomicBool,
    /// Appelé juste avant la fermeture pour installation (prévenir le serveur, libérer l'audio).
    before_exit: fn(&AppHandle),
}

impl UpdateState {
    pub fn new(before_exit: fn(&AppHandle)) -> Self {
        UpdateState { inner: Mutex::default(), exiting: AtomicBool::new(false), before_exit }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// La mise à jour en un clic demande la clé publique et une forme installée que l'on sait remplacer : installeur Windows,
/// AppImage ou paquet .deb. Sinon, l'interface propose d'ouvrir la page de téléchargement.
pub fn available(app: &AppHandle) -> bool {
    let key = app.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|k| k.as_str());
    replaceable(app) && key.is_some_and(|k| !k.trim().is_empty())
}

#[cfg(not(target_os = "linux"))]
fn replaceable(_: &AppHandle) -> bool {
    cfg!(windows)
}

/// Un programme compilé à la main ou extrait de son AppImage ne se remplace pas ; un .deb demande `pkexec`.
#[cfg(target_os = "linux")]
fn replaceable(app: &AppHandle) -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    match bundle_type() {
        Some(BundleType::AppImage) => app.env().appimage.is_some(),
        Some(BundleType::Deb) => std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join("pkexec").is_file()),
        _ => false,
    }
}

/// Installe le .deb en passant par la fenêtre de mot de passe du système : Riftcom ne voit jamais ce mot de passe.
/// `false` : l'utilisateur a refusé. (La méthode du greffon demanderait le mot de passe elle-même après un refus.)
#[cfg(target_os = "linux")]
fn install_deb(app: &AppHandle, bytes: &[u8]) -> Result<bool, String> {
    let failed = |e: std::io::Error| format!("La mise à jour a échoué : {e}");
    let dir = app.path().app_cache_dir().map_err(|e| format!("La mise à jour a échoué : {e}"))?;
    std::fs::create_dir_all(&dir).map_err(failed)?;
    let file = dir.join("riftcom-update.deb");
    std::fs::write(&file, bytes).map_err(failed)?;
    let status = std::process::Command::new("pkexec").args(["dpkg", "-i"]).arg(&file).status();
    let _ = std::fs::remove_file(&file);
    match status.map_err(failed)?.code() {
        Some(0) => Ok(true),
        Some(126) => Ok(false), // fenêtre fermée, ou compte sans droit d'administrateur
        code => Err(format!("La mise à jour a échoué : {}", code.map_or_else(|| "pkexec".into(), |c| format!("dpkg, code {c}")))),
    }
}

fn message(e: Error) -> String {
    match e {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => "La signature de la mise à jour est invalide : rien n'a été installé.".into(),
        Error::ReleaseNotFound | Error::TargetsNotFound(_) | Error::TargetNotFound(_) => "La mise à jour n'est pas encore disponible pour l'installation automatique.".into(),
        e => format!("La mise à jour a échoué : {e}"),
    }
}

async fn fetch(app: &AppHandle) -> Result<(Update, Vec<u8>), String> {
    let handle = app.clone();
    let on_exit = move || {
        let state = handle.state::<UpdateState>();
        state.exiting.store(true, Ordering::Relaxed);
        (state.before_exit)(&handle);
        handle.cleanup_before_exit(); // retire l'icône de la zone de notification
    };
    let updater = app.updater_builder().timeout(Duration::from_secs(30)).on_before_exit(on_exit).build().map_err(message)?;
    let Some(mut update) = updater.check().await.map_err(message)? else {
        return Err(message(Error::ReleaseNotFound));
    };
    update.timeout = Some(Duration::from_secs(30 * 60)); // l'installeur entier, même sur une connexion lente
    let (mut received, mut shown) = (0u64, None);
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let percent = total.filter(|t| *t > 0).map(|t| (received * 100 / t).min(100));
                if percent.is_some() && percent != shown {
                    shown = percent;
                    let _ = app.emit(PROGRESS_EVENT, percent);
                }
            },
            || {},
        )
        .await
        .map_err(message)?;
    Ok((update, bytes))
}

/// Télécharge et vérifie la dernière version ; renvoie son numéro. Rien n'est installé à ce stade.
#[tauri::command]
pub async fn update_download(app: AppHandle) -> Result<String, String> {
    let state = app.state::<UpdateState>();
    {
        let mut s = state.lock();
        if s.downloading {
            return Err("Le téléchargement est déjà en cours.".into());
        }
        s.downloading = true;
        s.ready = None;
    }
    let result = fetch(&app).await;
    let mut s = state.lock();
    s.downloading = false;
    let (update, bytes) = result?;
    let version = update.version.clone();
    s.ready = Some((update, bytes));
    Ok(version)
}

/// Installe la version téléchargée. Windows : l'installeur ferme et relance l'application. Linux : le programme est remplacé,
/// puis l'application se relance elle-même. `false` : installation refusée, la mise à jour reste prête.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<UpdateState>();
    let Some((update, bytes)) = state.lock().ready.take() else {
        return Err("Aucune mise à jour téléchargée.".into());
    };
    #[cfg(target_os = "linux")]
    {
        use tauri::utils::{config::BundleType, platform::bundle_type};
        if bundle_type() == Some(BundleType::Deb) {
            if !install_deb(&app, &bytes)? {
                state.lock().ready = Some((update, bytes));
                return Ok(false);
            }
        } else {
            update.install(&bytes).map_err(message)?;
        }
        app.restart(); // la sortie normale prévient le serveur (`RunEvent::Exit`)
    }
    #[allow(unreachable_code)]
    let Err(e) = update.install(bytes) else { return Ok(true) };
    if state.exiting.load(Ordering::Relaxed) {
        app.restart(); // tout est déjà arrêté mais l'installeur n'a pas pu démarrer : seule une relance rend l'application utilisable
    }
    Err(message(e))
}
