// Pas de fenêtre de console derrière l'application en version finale (Windows).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Enveloppe Tauri : chaque commande appelle directement le moteur (`riftcom-app`) ;
//! chaque événement du moteur est transmis tel quel à la page, sous le nom « riftcom ».

#[cfg(target_os = "linux")]
mod linux;
#[path = "../../../tray_icon.rs"]
mod tray_icon;
mod update;

use riftcom_app::{Board, config_dir, ConnectRequest, DevicesDto, Engine, EngineConfig, Settings, StateDto};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

/// Un événement du moteur, avec l'onglet concerné.
#[derive(Clone, serde::Serialize)]
struct TabEvent {
    tab: usize,
    #[serde(flatten)]
    event: riftcom_app::UiEvent,
}

struct AppState {
    engine: Engine,
}

/// Entrées du menu de l'icône (leur texte change avec la langue).
struct TrayItems {
    open: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

fn tray_labels(lang: &str) -> (&'static str, &'static str) {
    match lang {
        "en" => ("Open Riftcom", "Quit"),
        "es" => ("Abrir Riftcom", "Salir"),
        "it" => ("Apri Riftcom", "Esci"),
        "de" => ("Riftcom öffnen", "Beenden"),
        _ => ("Ouvrir Riftcom", "Quitter"),
    }
}

/// L'interface annonce la langue choisie : le menu de l'icône suit.
#[tauri::command]
fn set_ui_language(app: AppHandle, lang: String) {
    riftcom_app::ptt::set_language(&lang);
    if let Some(items) = app.try_state::<TrayItems>() {
        let (open, quit) = tray_labels(&lang);
        let _ = items.open.set_text(open);
        let _ = items.quit.set_text(quit);
    }
}

/// Thèmes créés par l'utilisateur (dossier « themes » de la configuration).
#[tauri::command]
fn user_themes() -> Vec<riftcom_app::themes::UserTheme> {
    riftcom_app::themes::list_user_themes(&config_dir())
}

/// Ouvre une page web dans le navigateur par défaut. Seules les pages du dépôt GitHub du projet sont acceptées.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://github.com/") || url.chars().any(|c| c.is_control() || c == ' ' || c == '"' || c == '^' || c == '&' || c == '|' || c == '<' || c == '>') {
        return Err("Adresse refusée.".into());
    }
    browse(&url)
}

/// Adresse déjà vérifiée par l'appelant.
fn browse(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = linux::system_command("xdg-open").arg(url).spawn();
    r.map(|_| ()).map_err(|e| format!("Impossible d'ouvrir le navigateur : {e}"))
}

/// Ouvre le lien de la bannière du serveur affiché. L'interface ne fournit pas l'adresse : c'est celle que le serveur a annoncée,
/// vérifiée (page web seulement). Elle a été montrée en entier et confirmée avant.
#[tauri::command]
fn open_server_link(app: State<'_, AppState>, shown: String) -> Result<(), String> {
    let url = app.engine.server_link();
    if url.is_empty() || url != shown {
        return Err("Ce lien n'est plus valable.".into());
    }
    browse(&url)
}

/// Ouvre le dossier des thèmes de l'utilisateur dans l'explorateur de fichiers (il est créé au besoin).
#[tauri::command]
fn open_themes_dir() -> Result<String, String> {
    let dir = riftcom_app::themes::themes_dir(&config_dir());
    std::fs::create_dir_all(&dir).map_err(|e| format!("Impossible de créer le dossier des thèmes : {e}"))?;
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    #[cfg(target_os = "linux")]
    let mut opener = linux::system_command(opener);
    #[cfg(not(target_os = "linux"))]
    let mut opener = std::process::Command::new(opener);
    opener.arg(&dir).spawn().map_err(|e| format!("Impossible d'ouvrir le dossier : {e}"))?;
    Ok(dir.display().to_string())
}

/// Remet la fenêtre principale au premier plan (depuis la zone de notification, ou si on relance l'application).
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Le bureau affiche-t-il les icônes de notification ? Sous Linux, pas toujours (GNOME sans extension).
fn has_tray() -> bool {
    #[cfg(target_os = "linux")]
    {
        let ask = || -> zbus::Result<bool> {
            let bus = zbus::blocking::Connection::session()?;
            let dbus = "org.freedesktop.DBus";
            bus.call_method(Some(dbus), "/org/freedesktop/DBus", Some(dbus), "NameHasOwner", &"org.kde.StatusNotifierWatcher")?.body().deserialize()
        };
        ask().unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    true
}

/// Cache la fenêtre dans la zone de notification ; sans icône pour la rouvrir, elle est seulement réduite.
fn hide_window(w: &tauri::Window) {
    if let Some(s) = w.app_handle().try_state::<AppState>() {
        s.engine.stop_mic_test(); // pas de micro ouvert pour une fenêtre qu'on ne voit plus
    }
    let _ = if has_tray() { w.hide() } else { w.minimize() };
}

/// Quitte vraiment (le serveur est prévenu à la sortie, voir `RunEvent::Exit`).
fn quit_app(app: &AppHandle) {
    app.exit(0);
}

/// Réduit la fenêtre dans la zone de notification ; la voix, le push-to-talk et les chuchotements continuent de fonctionner.
#[tauri::command]
fn hide_to_tray(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        hide_window(&w.as_ref().window());
    }
}

#[tauri::command]
fn request_bans(app: State<'_, AppState>) -> Result<(), String> {
    app.engine.request_bans()
}

#[tauri::command]
fn unban(app: State<'_, AppState>, uid: String) -> Result<(), String> {
    app.engine.unban(&uid)
}

#[tauri::command]
fn set_welcome(app: State<'_, AppState>, popup: bool, text: String) -> Result<(), String> {
    app.engine.set_welcome(popup, &text)
}

#[tauri::command]
fn set_server_profile(app: State<'_, AppState>, name: String, link: String, slots: u16, reserved: u16) -> Result<(), String> {
    app.engine.set_server_profile(&name, &link, slots, reserved)
}

#[tauri::command]
fn set_server_image(app: State<'_, AppState>, kind: String, data: String) -> Result<(), String> {
    app.engine.set_server_image(&kind, &data)
}

#[tauri::command]
fn known_servers(app: State<'_, AppState>) -> riftcom_app::servers::Known {
    app.engine.known_servers()
}

#[tauri::command]
fn preview_sound(app: State<'_, AppState>, kind: String, sounds: riftcom_app::sounds::SoundSettings, device: Option<String>, custom: Option<String>) -> Result<(), String> {
    app.engine.preview_sound(&kind, sounds, device, custom.as_deref())
}

#[tauri::command]
fn set_sound_file(app: State<'_, AppState>, kind: String, data: String) -> Result<(), String> {
    app.engine.set_sound_file(&kind, &data)
}

#[tauri::command]
fn create_token(app: State<'_, AppState>, group: String) -> Result<(), String> {
    app.engine.create_token(&group)
}

#[tauri::command]
fn export_channels(app: State<'_, AppState>, passwords: bool) -> Result<(), String> {
    app.engine.export_channels(passwords)
}

#[tauri::command]
fn import_channels(app: State<'_, AppState>, json: String, replace: bool) -> Result<(), String> {
    app.engine.import_channels(&json, replace)
}

#[tauri::command]
fn get_settings(app: State<'_, AppState>) -> Settings {
    app.engine.settings()
}

#[tauri::command]
fn save_settings(app: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    app.engine.update_settings(settings)
}

#[tauri::command]
fn get_board(app: State<'_, AppState>) -> Board {
    app.engine.board()
}

#[tauri::command]
fn save_board(app: State<'_, AppState>, board: Board) -> Result<Board, String> {
    app.engine.save_board(board)
}

#[tauri::command]
fn add_board_sound(app: State<'_, AppState>, data: String) -> Result<String, String> {
    app.engine.add_board_sound(&data)
}

#[tauri::command]
fn play_pad(app: State<'_, AppState>, row: u8, col: u8, solo: bool) -> Result<(), String> {
    app.engine.play_pad(row, col, solo)
}

#[tauri::command]
fn stop_sound(app: State<'_, AppState>) {
    app.engine.stop_sound();
}

#[tauri::command]
fn export_board(app: State<'_, AppState>) -> Result<String, String> {
    app.engine.export_board()
}

#[tauri::command]
fn import_board(app: State<'_, AppState>, text: String) -> Result<Board, String> {
    app.engine.import_board(&text)
}

#[tauri::command]
fn select_tab(app: State<'_, AppState>, tab: usize) {
    app.engine.select_tab(tab);
}

/// Ordre des onglets choisi à la souris : le raccourci « onglet suivant » le suit.
#[tauri::command]
fn set_tab_order(app: State<'_, AppState>, order: Vec<usize>) {
    app.engine.set_tab_order(&order);
}

#[tauri::command]
fn disconnect_tab(app: State<'_, AppState>, tab: usize) {
    app.engine.disconnect_tab(tab);
}

#[tauri::command]
fn connect_twin(app: State<'_, AppState>, source: usize) -> Result<(), String> {
    app.engine.connect_twin(source)
}

#[tauri::command]
fn set_other_tab_volume(app: State<'_, AppState>, percent: u32) {
    app.engine.set_other_tab_volume(percent);
}

#[tauri::command]
fn list_devices(app: State<'_, AppState>) -> DevicesDto {
    app.engine.list_devices()
}

#[tauri::command]
fn get_state(app: State<'_, AppState>) -> StateDto {
    app.engine.state()
}

#[tauri::command]
fn connect(app: State<'_, AppState>, req: ConnectRequest) {
    app.engine.connect(req);
}

/// Libellés des touches selon la disposition réelle du clavier (« Key1 » → « & » sur un AZERTY).
#[tauri::command]
fn key_labels() -> std::collections::BTreeMap<String, String> {
    riftcom_app::ptt::layout_labels()
}

#[tauri::command]
fn capture_key(app: State<'_, AppState>) {
    app.engine.capture_key();
}

#[tauri::command]
fn disconnect(app: State<'_, AppState>) {
    app.engine.disconnect();
}

#[tauri::command]
fn trust_decision(app: State<'_, AppState>, tab: usize, accept: bool) {
    app.engine.trust_decision_for(tab, accept);
}

#[tauri::command]
fn say(app: State<'_, AppState>, text: String) -> Result<(), String> {
    app.engine.say(&text)
}

#[tauri::command]
fn join_channel(app: State<'_, AppState>, channel: u32, password: String) -> Result<(), String> {
    app.engine.join_channel(channel, &password)
}

#[tauri::command]
fn kick(app: State<'_, AppState>, session: u32, reason: String) -> Result<(), String> {
    app.engine.kick(session, &reason)
}

#[tauri::command]
fn ban(app: State<'_, AppState>, session: u32, reason: String) -> Result<(), String> {
    app.engine.ban(session, &reason)
}

#[tauri::command]
fn rename_user(app: State<'_, AppState>, session: u32, nick: String) -> Result<(), String> {
    app.engine.rename_user(session, &nick)
}

#[tauri::command]
fn set_group(app: State<'_, AppState>, session: u32, group: String, member: bool) -> Result<(), String> {
    app.engine.set_group(session, &group, member)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn save_channel(app: State<'_, AppState>, id: u32, parent: Option<u32>, name: String, max_users: u16, bitrate_kbps: u16, password: Option<String>, groups: Vec<String>) -> Result<(), String> {
    app.engine.save_channel(id, parent, &name, max_users, bitrate_kbps, password.as_deref(), groups)
}

#[tauri::command]
fn move_channel(app: State<'_, AppState>, id: u32, parent: Option<u32>, index: u16) -> Result<(), String> {
    app.engine.move_channel(id, parent, index)
}

#[tauri::command]
fn delete_channel(app: State<'_, AppState>, id: u32) -> Result<(), String> {
    app.engine.delete_channel(id)
}

#[tauri::command]
fn set_default_channel(app: State<'_, AppState>, id: u32) -> Result<(), String> {
    app.engine.set_default_channel(id)
}

#[tauri::command]
fn save_group(app: State<'_, AppState>, is_new: bool, name: String, display: String, color: String, priority: u16, permissions: Vec<String>) -> Result<(), String> {
    app.engine.save_group(is_new, &name, &display, &color, priority, permissions)
}

#[tauri::command]
fn delete_group(app: State<'_, AppState>, name: String) -> Result<(), String> {
    app.engine.delete_group(&name)
}

#[tauri::command]
fn move_users(app: State<'_, AppState>, sessions: Vec<u32>, channel: u32) -> Result<(), String> {
    app.engine.move_users(sessions, channel)
}

#[tauri::command]
fn move_group(app: State<'_, AppState>, group: String, channel: u32) -> Result<(), String> {
    app.engine.move_group(&group, channel)
}

#[tauri::command]
fn set_nick(app: State<'_, AppState>, nick: String) -> Result<(), String> {
    app.engine.set_nick(&nick)
}

#[tauri::command]
fn set_avatar(app: State<'_, AppState>, data: String) -> Result<(), String> {
    app.engine.set_avatar(&data)
}

#[tauri::command]
fn clear_avatar(app: State<'_, AppState>) {
    app.engine.clear_avatar()
}

#[tauri::command]
fn remove_avatar(app: State<'_, AppState>, session: u32) -> Result<(), String> {
    app.engine.remove_avatar(session)
}

#[tauri::command]
fn own_avatar(app: State<'_, AppState>) -> Option<String> {
    app.engine.own_avatar()
}

#[tauri::command]
fn avatar_data(app: State<'_, AppState>, hash: String) -> Option<String> {
    app.engine.avatar_data(&hash)
}

#[tauri::command]
fn silence(app: State<'_, AppState>, kind: String, id: String, on: bool) -> Result<(), String> {
    app.engine.silence(&kind, &id, on)
}

#[tauri::command]
fn set_muted(app: State<'_, AppState>, muted: bool) -> Result<(), String> {
    app.engine.set_muted(muted)
}

#[tauri::command]
fn set_deafened(app: State<'_, AppState>, deafened: bool) -> Result<(), String> {
    app.engine.set_deafened(deafened)
}

#[tauri::command]
fn set_user_volume(app: State<'_, AppState>, session: u32, percent: u32) -> Result<(), String> {
    app.engine.set_user_volume(session, percent)
}

#[tauri::command]
fn set_user_muted(app: State<'_, AppState>, session: u32, muted: bool) -> Result<(), String> {
    app.engine.set_user_muted(session, muted)
}

#[tauri::command]
fn preview_noise_suppression(app: State<'_, AppState>, on: bool) {
    app.engine.preview_noise_suppression(on);
}

/// Ouvre le micro choisi dans les Réglages pour l'essayer, hors connexion.
#[tauri::command(async)]
fn start_mic_test(app: State<'_, AppState>, device: Option<String>, gain: u32, noise: bool) -> Result<(), String> {
    app.engine.start_mic_test(device, gain, noise)
}

#[tauri::command(async)]
fn stop_mic_test(app: State<'_, AppState>) {
    app.engine.stop_mic_test();
}

/// Baisse d'un cran le volume du micro dans Linux, à la demande : (ancien, nouveau) en pour cent. `device` : micro utilisé.
#[tauri::command(async)]
fn lower_system_mic(device: Option<String>) -> Result<(u32, u32), String> {
    #[cfg(target_os = "linux")]
    let command = linux::system_command;
    #[cfg(not(target_os = "linux"))]
    let command = |program: &str| std::process::Command::new(program);
    riftcom_app::mic_volume::lower(device.as_deref(), command)
}

#[tauri::command]
fn preview_echo_cancel(app: State<'_, AppState>, on: bool) {
    app.engine.preview_echo_cancel(on);
}

#[tauri::command]
fn preview_mic_gain(app: State<'_, AppState>, percent: u32) {
    app.engine.preview_mic_gain(percent);
}

#[tauri::command]
fn set_master_volume(app: State<'_, AppState>, percent: u32) {
    app.engine.set_master_volume(percent);
}

#[tauri::command]
fn send_private(app: State<'_, AppState>, uid: String, text: String) -> Result<(), String> {
    app.engine.send_private(&uid, &text)
}

/// Version de l'application et du protocole réseau (pour l'affichage).
/// Server Hub : retient le mot de passe d'un serveur dans le coffre de mots de passe du système (jamais dans les réglages).
#[tauri::command]
fn hub_password_set(address: String, password: String) -> Result<(), String> {
    riftcom_app::secrets::save(&address, &password)
}

#[tauri::command]
fn hub_password_get(address: String) -> Result<Option<String>, String> {
    riftcom_app::secrets::load(&address)
}

#[tauri::command]
fn hub_password_forget(address: String) {
    riftcom_app::secrets::forget(&address);
}

#[tauri::command]
fn app_info(app: AppHandle) -> serde_json::Value {
    serde_json::json!({ "version": riftcom_app::VERSION, "protocol": riftcom_app::PROTOCOL, "auto_update": update::available(&app), "linux": cfg!(target_os = "linux"), "limited_keys": riftcom_app::ptt::keys_are_limited() && !riftcom_app::ptt::system_shortcuts(), "system_shortcuts": riftcom_app::ptt::system_shortcuts() })
}

fn main() {
    #[cfg(target_os = "linux")]
    linux::prepare();
    let app = tauri::Builder::default()
        // Une seule instance : relancer l'application depuis le menu Démarrer ramène la fenêtre cachée.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::UpdateState::new(|app| app.state::<AppState>().engine.shutdown()))
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window.app_handle().try_state::<AppState>().is_some_and(|s| s.engine.settings().close_to_tray);
                if to_tray {
                    api.prevent_close();
                    hide_window(window);
                }
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let engine = Engine::start(EngineConfig { config_dir: config_dir(), audio: true }, move |tab, event| {
                let _ = handle.emit("riftcom", TabEvent { tab, event });
            });
            app.manage(AppState { engine });

            // Icône de la zone de notification : clic gauche = ouvrir ; clic droit = menu.
            let (open_label, quit_label) = tray_labels(&app.state::<AppState>().engine.settings().language);
            let open = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            app.manage(TrayItems { open: open.clone(), quit: quit.clone() });
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Riftcom")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => quit_app(app),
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
            hide_to_tray,
            preview_mic_gain,
            preview_noise_suppression,
            lower_system_mic,
            start_mic_test,
            stop_mic_test,
            preview_echo_cancel,
            hub_password_set,
            hub_password_get,
            hub_password_forget,
            set_ui_language,
            user_themes,
            open_themes_dir,
            open_url,
            request_bans,
            unban,
            create_token,
            set_welcome,
            set_server_profile,
            set_server_image,
            known_servers,
            open_server_link,
            preview_sound,
            set_sound_file,
            get_board,
            save_board,
            add_board_sound,
            play_pad,
            stop_sound,
            export_board,
            import_board,
            export_channels,
            import_channels,
            get_settings,
            save_settings,
            list_devices,
            get_state,
            connect,
            disconnect,
            trust_decision,
            select_tab, set_tab_order, disconnect_tab, connect_twin, set_other_tab_volume, capture_key,
            key_labels,
            say,
            send_private,
            app_info,
            update::update_download,
            update::update_install,
            join_channel,
            kick,
            ban,
            rename_user,
            set_group,
            move_users,
            move_group,
            set_nick,
            set_avatar,
            clear_avatar,
            remove_avatar,
            avatar_data,
            own_avatar,
            silence,
            save_channel,
            move_channel,
            delete_channel,
            set_default_channel,
            save_group,
            delete_group,
            set_muted,
            set_deafened,
            set_user_volume,
            set_user_muted,
            set_master_volume,
        ])
        .build(tauri::generate_context!())
        .expect("erreur au lancement de Riftcom");

    app.run(|handle, event| {
        // À la fermeture : prévenir le serveur proprement.
        if let tauri::RunEvent::Exit = event {
            handle.state::<AppState>().engine.shutdown();
        }
    });
}
