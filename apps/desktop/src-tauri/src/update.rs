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

/// La mise à jour en un clic n'existe que sous Windows, et seulement si la clé publique est renseignée ;
/// sinon l'interface propose d'ouvrir la page de téléchargement.
pub fn available(app: &AppHandle) -> bool {
    let key = app.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|k| k.as_str());
    cfg!(windows) && key.is_some_and(|k| !k.trim().is_empty())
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

/// Lance l'installeur téléchargé : le serveur est prévenu, l'application se ferme ici et l'installeur la relance.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let state = app.state::<UpdateState>();
    let Some((update, bytes)) = state.lock().ready.take() else {
        return Err("Aucune mise à jour téléchargée.".into());
    };
    let Err(e) = update.install(bytes) else { return Ok(()) };
    if state.exiting.load(Ordering::Relaxed) {
        app.restart(); // tout est déjà arrêté mais l'installeur n'a pas pu démarrer : seule une relance rend l'application utilisable
    }
    Err(message(e))
}
