// Pas de fenêtre de console : c'est tout l'intérêt de cette application (Windows).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Application serveur Riftcom : le serveur tourne dans ce processus, sans console ; une icône de la zone de
//! notifications le représente. Il peut y en avoir plusieurs, chacun avec son dossier et son port. Toute la logique (réglages, démarrage,
//! changement de port, pare-feu) est dans `riftcom_server::host` et `riftcom_server::fleet` (testés) ; ce fichier ne fait que relier la fenêtre, l'icône et ces fonctions.

/// Mise à jour en un clic : le même module que le client (une seule vérification de signature à maintenir).
#[path = "../../../desktop/src-tauri/src/update.rs"]
mod update;
#[path = "../../../tray_icon.rs"]
mod tray_icon;
#[path = "../../../../crates/client/src/b64.rs"]
#[allow(dead_code)]
mod b64;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex as StdMutex};

use riftcom_api::host::{ApiHost, ApiSettings, ApiStatus};

use riftcom_server::fleet::{Fleet, NewServer};
use riftcom_server::host::{self, Change, Status};
use riftcom_server::logfile::RotatingLog;
use tauri::async_runtime::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

const MAX_LOG_LINES: usize = 400;

/// Journal d'un serveur : dernières lignes (affichées dans la fenêtre) et fichiers `<données du serveur>\logs\riftcom_server.log`,
/// avec rotation : 6 fichiers de 5 Mo au plus.
struct ServerLog {
    lines: VecDeque<String>,
    file: RotatingLog,
}
static LOGS: StdMutex<BTreeMap<u32, ServerLog>> = StdMutex::new(BTreeMap::new());

/// Dossier des données d'un serveur (le même calcul que `Fleet`, sans attendre son verrou : le journal peut écrire n'importe quand).
fn server_dir(id: u32) -> std::path::PathBuf {
    let base = host::default_data_dir();
    if id == 1 { base } else { base.join("servers").join(id.to_string()) }
}

struct AppState {
    fleet: Mutex<Fleet>,
    /// L'API REST de chaque serveur (connexion au serveur et service HTTPS : opérations bloquantes, donc verrou standard et fil dédié).
    apis: StdMutex<BTreeMap<u32, Arc<StdMutex<ApiHost>>>>,
}

fn unpoisoned<T>(m: &StdMutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl AppState {
    fn api(&self, id: u32) -> Arc<StdMutex<ApiHost>> {
        unpoisoned(&self.apis).entry(id).or_insert_with(|| Arc::new(StdMutex::new(ApiHost::new(server_dir(id))))).clone()
    }
}

/// Un serveur qui tourne dans l'application : (port, mot de passe, empreinte), s'il est démarré.
async fn running_server(app: &AppHandle, id: u32) -> Option<(u16, Option<String>, String)> {
    let state = app.state::<AppState>();
    let fleet = state.fleet.lock().await;
    let ctl = fleet.get(id).ok()?;
    let st = ctl.status();
    st.running.then(|| (ctl.settings.port, ctl.settings.password.clone(), st.fingerprint.unwrap_or_default()))
}

/// Opération bloquante sur l'API d'un serveur, dans un fil dédié.
async fn with_api<R: Send + 'static>(app: &AppHandle, id: u32, f: impl FnOnce(&mut ApiHost) -> R + Send + 'static) -> Result<R, String> {
    let api = app.state::<AppState>().api(id);
    tauri::async_runtime::spawn_blocking(move || riftcom_server::logging_as_sync(id, || f(&mut unpoisoned(&api)))).await.map_err(|e| e.to_string())
}

/// Aligne l'API sur l'état du serveur (démarrage, changement de port ou de mot de passe, arrêt).
async fn sync_api(app: &AppHandle, id: u32) {
    let server = running_server(app, id).await;
    let _ = with_api(app, id, move |api| api.sync(server)).await;
}

/// Arrête les API puis les serveurs (ports libérés, clients déconnectés). Dans un fil à part : la mise à jour appelle cette
/// fonction depuis une tâche asynchrone, où attendre directement ferait planter l'application.
fn stop_servers(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::spawn(move || {
        let state = app.state::<AppState>();
        for api in unpoisoned(&state.apis).values() {
            unpoisoned(api).stop();
        }
        tauri::async_runtime::block_on(async { state.fleet.lock().await.shutdown().await });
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
    stop_servers(app);
}

/// Entrées du menu de l'icône (leur texte change avec la langue).
struct TrayItems {
    open: MenuItem<tauri::Wry>,
    port: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

fn tray_labels(lang: &str) -> [&'static str; 3] {
    match lang {
        "en" => ["Open Riftcom Server", "Change port…", "Quit (stops the servers)"],
        "es" => ["Abrir Riftcom Server", "Cambiar el puerto…", "Salir (detiene los servidores)"],
        "it" => ["Apri Riftcom Server", "Cambia porta…", "Esci (arresta i server)"],
        "de" => ["Riftcom Server öffnen", "Port ändern …", "Beenden (stoppt die Server)"],
        _ => ["Ouvrir Riftcom Server", "Changer le port…", "Quitter (arrête les serveurs)"],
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
async fn get_status(state: State<'_, AppState>) -> Result<Vec<Status>, String> {
    Ok(state.fleet.lock().await.status())
}

/// Icône d'un serveur (choisie dans l'Admin Node), en URL « data: » ; vide s'il n'en a pas.
#[tauri::command]
fn server_icon(id: u32) -> String {
    let icon = riftcom_server::branding::Branding::load(&server_dir(id).join(riftcom_server::branding::PROFILE_FILE)).icon;
    icon.and_then(|d| Some(format!("data:{};base64,{}", riftcom_server::branding::image_kind(&d)?, b64::encode(&d)))).unwrap_or_default()
}

/// Bouton « Nouveau serveur ». Renvoie son numéro et une remarque éventuelle.
#[tauri::command]
async fn server_create(app: AppHandle, new: NewServer) -> Result<(u32, String), String> {
    let (id, note) = app.state::<AppState>().fleet.lock().await.create(new, host::open_firewall).await?;
    // Port d'API libre d'avance : deux serveurs ne peuvent pas partager le même.
    let _ = ApiSettings { port: free_api_port(&app), ..ApiSettings::default() }.save(&server_dir(id));
    Ok((id, note))
}

/// Retire un serveur de l'application ; son dossier est gardé de côté. Renvoie ce dossier.
#[tauri::command]
async fn server_remove(app: AppHandle, id: u32) -> Result<String, String> {
    if id == 1 {
        return Err("Le premier serveur ne peut pas être retiré : il porte les réglages de l'application. Tu peux l'arrêter.".into());
    }
    with_api(&app, id, |api| api.stop()).await?;
    let state = app.state::<AppState>();
    let mut fleet = state.fleet.lock().await;
    fleet.get_mut(id)?.shutdown().await;
    unpoisoned(&LOGS).remove(&id); // ferme son fichier journal, sinon Windows refuserait de déplacer le dossier
    let kept = fleet.remove(id).await?;
    unpoisoned(&state.apis).remove(&id);
    Ok(kept.display().to_string())
}

/// Boutons « Démarrer » et « Arrêter ».
#[tauri::command]
async fn server_power(app: AppHandle, id: u32, on: bool) -> Result<(), String> {
    if !on {
        with_api(&app, id, |api| api.stop()).await?;
    }
    let result = {
        let state = app.state::<AppState>();
        let mut fleet = state.fleet.lock().await;
        let ctl = fleet.get_mut(id)?;
        if on {
            ctl.start_now().await
        } else {
            ctl.shutdown().await;
            Ok(())
        }
    };
    sync_api(&app, id).await;
    result
}

#[tauri::command]
async fn set_start_with_app(state: State<'_, AppState>, id: u32, on: bool) -> Result<(), String> {
    state.fleet.lock().await.get_mut(id)?.set_start_with_app(on);
    Ok(())
}

/// Lancer l'application avec Windows.
#[tauri::command]
async fn set_app_autostart(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    host::set_autostart(&exe, on)?;
    state.fleet.lock().await.first().set_autostart_pref(on);
    Ok(())
}

/// Port d'API qu'aucun serveur n'a dans ses réglages.
fn free_api_port(app: &AppHandle) -> u16 {
    let state = app.state::<AppState>();
    let used: Vec<u16> = unpoisoned(&state.apis).values().map(|a| unpoisoned(a).settings.port).collect();
    (riftcom_api::host::DEFAULT_API_PORT..).find(|p| !used.contains(p)).unwrap_or(riftcom_api::host::DEFAULT_API_PORT)
}

/// Applique les réglages (assistant du premier lancement ou changement de port) : pare-feu, redémarrage.
#[tauri::command]
async fn apply_settings(app: AppHandle, state: State<'_, AppState>, id: u32, change: Change) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut fleet = state.fleet.lock().await;
    let result = fleet.apply(id, change, host::open_firewall, move |on| host::set_autostart(&exe, on)).await;
    drop(fleet);
    sync_api(&app, id).await; // le serveur a pu redémarrer (port, mot de passe) : l'API se reconnecte
    result
}

#[tauri::command]
async fn api_status(app: AppHandle, id: u32) -> Result<ApiStatus, String> {
    with_api(&app, id, |api| api.status()).await
}

/// Nombre de programmes reliés par l'API, tous serveurs confondus (à ne pas compter parmi les personnes).
#[tauri::command]
async fn api_programs(app: AppHandle) -> Result<usize, String> {
    let ids = app.state::<AppState>().fleet.lock().await.ids();
    let mut n = 0;
    for id in ids {
        n += with_api(&app, id, |api| api.status().keys.iter().filter(|k| k.connected).count()).await?;
    }
    Ok(n)
}

#[tauri::command]
async fn api_apply(app: AppHandle, id: u32, enabled: bool, port: u16, expose_network: bool) -> Result<(), String> {
    // Vérifié ici : Windows laisse parfois deux programmes écouter sur le même port, et l'un des deux ne répondrait jamais.
    let others: Vec<_> = unpoisoned(&app.state::<AppState>().apis).iter().filter(|(n, _)| **n != id).map(|(_, a)| a.clone()).collect();
    if enabled && others.iter().any(|a| { let a = unpoisoned(a); a.settings.enabled && a.settings.port == port }) {
        return Err(format!("Le port TCP {port} est déjà celui de l'API d'un autre de tes serveurs."));
    }
    let server = running_server(&app, id).await;
    with_api(&app, id, move |api| api.apply(ApiSettings { enabled, port, expose_network }, server)).await?
}

/// Crée une clé d'API : renvoyée une seule fois.
#[tauri::command]
async fn api_key_new(app: AppHandle, id: u32, name: String, role: String) -> Result<String, String> {
    let server = running_server(&app, id).await;
    with_api(&app, id, move |api| api.key_new(&name, &role, server)).await?
}

#[tauri::command]
async fn api_key_remove(app: AppHandle, id: u32, name: String) -> Result<(), String> {
    let server = running_server(&app, id).await;
    with_api(&app, id, move |api| api.key_remove(&name, server)).await?
}

#[tauri::command]
async fn firewall_status(state: State<'_, AppState>, id: u32) -> Result<bool, String> {
    let port = state.fleet.lock().await.get(id)?.settings.port;
    Ok(riftcom_server::logging_as_sync(id, || host::firewall_is_open(id, port)))
}

/// Bouton « Ouvrir le port » : refait la règle pour le port actuel.
#[tauri::command]
async fn open_firewall(state: State<'_, AppState>, id: u32) -> Result<(), String> {
    let port = state.fleet.lock().await.get(id)?.settings.port;
    host::open_firewall(id, port)?;
    state.fleet.lock().await.get_mut(id)?.firewall_done(port);
    Ok(())
}

/// L'interface annonce le choix de langue (`pref` : auto, fr, en…) et la langue effectivement utilisée (`lang`).
#[tauri::command]
async fn set_language(app: AppHandle, state: State<'_, AppState>, pref: String, lang: String) -> Result<(), String> {
    state.fleet.lock().await.first().set_language(&pref);
    if let Some(items) = app.try_state::<TrayItems>() {
        let [open, port, quit] = tray_labels(&lang);
        let _ = items.open.set_text(open);
        let _ = items.port.set_text(port);
        let _ = items.quit.set_text(quit);
    }
    Ok(())
}

#[tauri::command]
fn list_roles(id: u32) -> Vec<(String, String)> {
    host::role_names(&server_dir(id))
}

#[tauri::command]
fn create_token(id: u32, group: String) -> Result<String, String> {
    host::create_token(&server_dir(id), &group).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_logs(id: u32) -> Vec<String> {
    unpoisoned(&LOGS).get(&id).map(|l| l.lines.iter().cloned().collect()).unwrap_or_default()
}

#[tauri::command]
fn open_data_dir(id: u32) {
    let _ = std::process::Command::new("explorer").arg(server_dir(id)).spawn();
}

/// Bouton « Ouvrir le dossier des journaux » (créé s'il n'existe pas encore).
#[tauri::command]
fn open_logs_dir(id: u32) {
    let dir = server_dir(id).join("logs");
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
    riftcom_server::set_log_sink(|line| {
        let id = riftcom_server::log_server();
        let mut logs = unpoisoned(&LOGS);
        let log = logs.entry(id).or_insert_with(|| ServerLog { lines: VecDeque::new(), file: RotatingLog::with_defaults(server_dir(id).join("logs")) });
        log.file.write_line(riftcom_server::unix_now(), line);
        if log.lines.len() >= MAX_LOG_LINES {
            log.lines.pop_front();
        }
        log.lines.push_back(line.to_string());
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
            let mut fleet = Fleet::new(host::default_data_dir());
            let ctl = fleet.first();
            let setup_done = ctl.settings.setup_done;
            let language = ctl.settings.language.clone();
            // Remet à jour le démarrage avec Windows (chemin après une mise à jour ; remplace aussi la valeur laissée par OpenVox Server).
            if setup_done {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = host::set_autostart(&exe, ctl.settings.autostart);
                }
            }
            let apis = fleet.ids().into_iter().map(|id| (id, Arc::new(StdMutex::new(ApiHost::new(server_dir(id)))))).collect();
            app.manage(AppState { fleet: Mutex::new(fleet), apis: StdMutex::new(apis) });

            // Démarrage des serveurs en arrière-plan (s'il y a déjà une configuration).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                handle.state::<AppState>().fleet.lock().await.boot().await;
                let ids = handle.state::<AppState>().fleet.lock().await.ids();
                for id in ids {
                    sync_api(&handle, id).await;
                }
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
            tray = tray.icon(tray_icon::tray_icon(include_bytes!("../icons/tray.rgba")));
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            server_icon,
            server_create,
            server_remove,
            server_power,
            set_start_with_app,
            set_app_autostart,
            api_programs,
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
            stop_servers(handle);
        }
    });
}
