// Pas de fenêtre de console : c'est tout l'intérêt de cette application (Windows).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Application serveur Riftcom : le serveur tourne dans ce processus, sans console ; une icône de la zone de
//! notifications le représente. Toute la logique (réglages, démarrage, changement de port, pare-feu) est dans
//! `riftcom_server::host` (testée) ; ce fichier ne fait que relier la fenêtre, l'icône et ces fonctions.

/// Mise à jour en un clic : le même module que le client (une seule vérification de signature à maintenir).
#[path = "../../../desktop/src-tauri/src/update.rs"]
mod update;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex as StdMutex};

use riftcom_api::host::{ApiHost, ApiSettings, ApiStatus};

use riftcom_server::host::{self, Change, Controller, Status};
use tauri::async_runtime::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

const MAX_LOG_LINES: usize = 400;
static LOGS: StdMutex<VecDeque<String>> = StdMutex::new(VecDeque::new());
/// Journal sur disque (`<données>\logs\riftcom_server.log`), avec rotation : 6 fichiers de 5 Mo au plus.
static LOG_FILE: StdMutex<Option<riftcom_server::logfile::RotatingLog>> = StdMutex::new(None);

fn logs_dir() -> std::path::PathBuf {
    host::default_data_dir().join("logs")
}

struct AppState {
    ctl: Mutex<Controller>,
    /// L'API REST hébergée (connexion au serveur et service HTTPS : opérations bloquantes, donc verrou standard et fil dédié).
    api: Arc<StdMutex<ApiHost>>,
}

/// Le serveur qui tourne dans l'application : (port, mot de passe, empreinte), s'il est démarré.
async fn running_server(app: &AppHandle) -> Option<(u16, Option<String>, String)> {
    let state = app.state::<AppState>();
    let ctl = state.ctl.lock().await;
    let st = ctl.status();
    st.running.then(|| (ctl.settings.port, ctl.settings.password.clone(), st.fingerprint.unwrap_or_default()))
}

/// Aligne l'API sur l'état du serveur (démarrage, changement de port ou de mot de passe, arrêt).
async fn sync_api(app: &AppHandle) {
    let server = running_server(app).await;
    let api = app.state::<AppState>().api.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || api.lock().unwrap_or_else(|e| e.into_inner()).sync(server)).await;
}

/// Arrête l'API puis le serveur (port libéré, clients déconnectés). Dans un fil à part : la mise à jour appelle cette
/// fonction depuis une tâche asynchrone, où attendre directement ferait planter l'application.
fn stop_server(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::spawn(move || {
        let state = app.state::<AppState>();
        state.api.lock().unwrap_or_else(|e| e.into_inner()).stop();
        tauri::async_runtime::block_on(async { state.ctl.lock().await.shutdown().await });
    })
    .join();
}

/// Laissé juste avant une mise à jour : l'installeur relance l'application avec les mêmes arguments (donc `--hidden` si
/// Windows l'avait lancée), or l'administrateur, qui vient de cliquer, doit revoir la fenêtre.
fn updated_marker() -> std::path::PathBuf {
    host::default_data_dir().join("update_installed")
}

fn before_update(app: &AppHandle) {
    let _ = std::fs::write(updated_marker(), "");
    stop_server(app);
}

/// Entrées du menu de l'icône (leur texte change avec la langue).
struct TrayItems {
    open: MenuItem<tauri::Wry>,
    port: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

fn tray_labels(lang: &str) -> [&'static str; 3] {
    match lang {
        "en" => ["Open Riftcom Server", "Change port…", "Quit (stops the server)"],
        "es" => ["Abrir Riftcom Server", "Cambiar el puerto…", "Salir (detiene el servidor)"],
        "it" => ["Apri Riftcom Server", "Cambia porta…", "Esci (arresta il server)"],
        "de" => ["Riftcom Server öffnen", "Port ändern …", "Beenden (stoppt den Server)"],
        _ => ["Ouvrir Riftcom Server", "Changer le port…", "Quitter (arrête le serveur)"],
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<Status, String> {
    Ok(state.ctl.lock().await.status())
}

/// Applique les réglages (assistant du premier lancement ou changement de port) : pare-feu, redémarrage.
#[tauri::command]
async fn apply_settings(app: AppHandle, state: State<'_, AppState>, change: Change) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut ctl = state.ctl.lock().await;
    let result = ctl.apply(change, host::open_firewall, move |on| host::set_autostart(&exe, on)).await;
    drop(ctl);
    sync_api(&app).await; // le serveur a pu redémarrer (port, mot de passe) : l'API se reconnecte
    result
}

#[tauri::command]
fn api_status(state: State<'_, AppState>) -> ApiStatus {
    state.api.lock().unwrap_or_else(|e| e.into_inner()).status()
}

#[tauri::command]
async fn api_apply(app: AppHandle, enabled: bool, port: u16, expose_network: bool) -> Result<(), String> {
    let server = running_server(&app).await;
    let api = app.state::<AppState>().api.clone();
    tauri::async_runtime::spawn_blocking(move || api.lock().unwrap_or_else(|e| e.into_inner()).apply(ApiSettings { enabled, port, expose_network }, server))
        .await
        .map_err(|e| e.to_string())?
}

/// Crée une clé d'API : renvoyée une seule fois.
#[tauri::command]
async fn api_key_new(app: AppHandle, name: String, role: String) -> Result<String, String> {
    let server = running_server(&app).await;
    let api = app.state::<AppState>().api.clone();
    tauri::async_runtime::spawn_blocking(move || api.lock().unwrap_or_else(|e| e.into_inner()).key_new(&name, &role, server)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn api_key_remove(app: AppHandle, name: String) -> Result<(), String> {
    let server = running_server(&app).await;
    let api = app.state::<AppState>().api.clone();
    tauri::async_runtime::spawn_blocking(move || api.lock().unwrap_or_else(|e| e.into_inner()).key_remove(&name, server)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn firewall_status(state: State<'_, AppState>) -> Result<bool, String> {
    let port = state.ctl.lock().await.settings.port;
    Ok(host::firewall_is_open(port))
}

/// Bouton « Ouvrir le port » : refait la règle pour le port actuel.
#[tauri::command]
async fn open_firewall(state: State<'_, AppState>) -> Result<(), String> {
    let port = state.ctl.lock().await.settings.port;
    host::open_firewall(port)?;
    state.ctl.lock().await.firewall_done(port);
    Ok(())
}

/// L'interface annonce le choix de langue (`pref` : auto, fr, en…) et la langue effectivement utilisée (`lang`).
#[tauri::command]
async fn set_language(app: AppHandle, state: State<'_, AppState>, pref: String, lang: String) -> Result<(), String> {
    state.ctl.lock().await.set_language(&pref);
    if let Some(items) = app.try_state::<TrayItems>() {
        let [open, port, quit] = tray_labels(&lang);
        let _ = items.open.set_text(open);
        let _ = items.port.set_text(port);
        let _ = items.quit.set_text(quit);
    }
    Ok(())
}

#[tauri::command]
fn list_roles() -> Vec<(String, String)> {
    host::role_names(&host::default_data_dir())
}

#[tauri::command]
fn create_token(group: String) -> Result<String, String> {
    host::create_token(&host::default_data_dir(), &group).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_logs() -> Vec<String> {
    LOGS.lock().map(|l| l.iter().cloned().collect()).unwrap_or_default()
}

#[tauri::command]
fn open_data_dir() {
    let _ = std::process::Command::new("explorer").arg(host::default_data_dir()).spawn();
}

/// Bouton « Ouvrir le dossier des journaux » (créé s'il n'existe pas encore).
#[tauri::command]
fn open_logs_dir() {
    let dir = logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

fn update_prefs_path() -> std::path::PathBuf {
    host::default_data_dir().join("update_prefs.json")
}

/// Préférences de la notification de nouvelle version : vérifier ou non, et version ignorée.
#[tauri::command]
fn update_prefs_get() -> serde_json::Value {
    let v: serde_json::Value = std::fs::read_to_string(update_prefs_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(serde_json::Value::Null);
    serde_json::json!({
        "check": v.get("check").and_then(|x| x.as_bool()).unwrap_or(true),
        "skipped": v.get("skipped").and_then(|x| x.as_str()).unwrap_or(""),
    })
}

#[tauri::command]
fn update_prefs_set(check: bool, skipped: String) -> Result<(), String> {
    if skipped.len() > 32 || skipped.chars().any(|c| !(c.is_ascii_digit() || c == '.')) {
        return Err("Valeur refusée.".into());
    }
    let dir = host::default_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(update_prefs_path(), serde_json::json!({ "check": check, "skipped": skipped }).to_string()).map_err(|e| e.to_string())
}

/// Ouvre une page web dans le navigateur par défaut. Seules les pages de github.com sont acceptées.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://github.com/") || url.chars().any(|c| c.is_control() || c == ' ' || c == '"' || c == '^' || c == '&' || c == '|' || c == '<' || c == '>') {
        return Err("Adresse refusée.".into());
    }
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| format!("Impossible d'ouvrir le navigateur : {e}"))
}

#[tauri::command]
fn app_info(app: AppHandle) -> serde_json::Value {
    serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "protocol": riftcom_server::PROTOCOL_VERSION, "auto_update": update::available(&app) })
}

fn main() {
    // Le journal du serveur va dans une petite mémoire (affichée dans la fenêtre), pas dans une console.
    if let Ok(mut f) = LOG_FILE.lock() {
        *f = Some(riftcom_server::logfile::RotatingLog::with_defaults(logs_dir()));
    }
    riftcom_server::set_log_sink(|line| {
        if let Ok(mut f) = LOG_FILE.lock() {
            if let Some(log) = f.as_mut() {
                log.write_line(riftcom_server::unix_now(), line);
            }
        }
        if let Ok(mut l) = LOGS.lock() {
            if l.len() >= MAX_LOG_LINES {
                l.pop_front();
            }
            l.push_back(line.to_string());
        }
    });
    let just_updated = std::fs::remove_file(updated_marker()).is_ok(); // toujours retiré, même sans `--hidden`
    let hidden = !just_updated && std::env::args().any(|a| a == "--hidden");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::UpdateState::new(before_update))
        // La croix cache la fenêtre : le serveur continue de tourner. On quitte par le menu de l'icône.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            let ctl = Controller::new(host::default_data_dir());
            let setup_done = ctl.settings.setup_done;
            let language = ctl.settings.language.clone();
            // Remet à jour le démarrage avec Windows (chemin après une mise à jour ; remplace aussi la valeur laissée par OpenVox Server).
            if setup_done {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = host::set_autostart(&exe, ctl.settings.autostart);
                }
            }
            app.manage(AppState { ctl: Mutex::new(ctl), api: Arc::new(StdMutex::new(ApiHost::new(host::default_data_dir()))) });

            // Démarrage du serveur en arrière-plan (s'il y a déjà une configuration).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                handle.state::<AppState>().ctl.lock().await.boot().await;
                sync_api(&handle).await;
            });

            // Fenêtre : cachée au démarrage avec Windows ; toujours visible tant que l'assistant n'est pas terminé.
            if !hidden || !setup_done {
                show_main(app.handle());
            }

            let [open_label, port_label, quit_label] = tray_labels(&language);
            let open = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
            let port = MenuItem::with_id(app, "port", port_label, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &port, &quit])?;
            app.manage(TrayItems { open: open.clone(), port: port.clone(), quit: quit.clone() });
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Riftcom Server")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "port" => {
                        show_main(app);
                        let _ = app.emit("goto-settings", ());
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                });
            // Icône simplifiée de la zone de notification (64×64, RGBA brut) ; l'icône détaillée sert au bureau et à la barre des tâches.
            tray = tray.icon(tauri::image::Image::new(include_bytes!("../icons/tray.rgba"), 64, 64));
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            apply_settings,
            firewall_status,
            open_firewall,
            list_roles,
            set_language,
            create_token,
            get_logs,
            open_data_dir,
            open_logs_dir,
            hide_window,
            quit_app,
            app_info,
            update_prefs_get,
            update_prefs_set,
            update::update_download,
            update::update_install,
            open_url,
            api_status,
            api_apply,
            api_key_new,
            api_key_remove,
        ])
        .build(tauri::generate_context!())
        .expect("erreur au lancement de Riftcom Server");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            stop_server(handle);
        }
    });
}
