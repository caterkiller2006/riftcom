//! Raccourcis globaux sous Wayland, par le portail du bureau (`org.freedesktop.portal.GlobalShortcuts` : GNOME 48, KDE, Hyprland…).
//!
//! Le bureau ne donne pas l'état du clavier : on lui propose une liste de raccourcis, l'utilisateur l'accepte dans une fenêtre du
//! système, puis le bureau signale chaque raccourci enfoncé et relâché. Ici, un raccourci enfoncé compte comme ses touches
//! enfoncées : le reste du push-to-talk ne fait pas la différence.
//!
//! Règles du portail dont dépend ce code :
//! - il refuse une application sans identité, c'est-à-dire sans fichier `.desktop` à son nom (`application_id`) ;
//! - une session n'accepte qu'une liste : pour en changer, on rouvre tout, connexion comprise ;
//! - la touche proposée ne compte que la première fois qu'il voit un identifiant : celui-ci contient donc la combinaison.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::{connection::Builder, Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::ptt::{Role, Shortcut, Watched};
use crate::x11keys::X11Keys;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

/// Temps sans changement avant de proposer la liste : on n'ouvre pas une fenêtre du système à chaque réglage touché.
const SETTLE: Duration = Duration::from_millis(700);
/// Le portail répond vite ; seule l'acceptation par l'utilisateur (attendue à part) peut être longue.
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

const REFUSED: &str = "Raccourcis refusés : le push-to-talk et les raccourcis ne répondront pas quand une autre fenêtre est au premier plan. Relance Riftcom pour que ton bureau les propose à nouveau.";
const FAILED: &str = "Ton bureau n'a pas accepté les raccourcis : le push-to-talk et les raccourcis peuvent ne pas répondre quand une autre fenêtre est au premier plan.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Langue des noms affichés dans la fenêtre du système.
static LANGUAGE: Mutex<String> = Mutex::new(String::new());

pub fn set_language(lang: &str) {
    *lock(&LANGUAGE) = lang.to_string();
}

fn describe(role: Role, lang: &str) -> String {
    let [talk, whisper, mute, deafen, tab, sound] = match lang {
        "en" => ["Push-to-talk", "Whisper", "Mute microphone", "Deafen", "Switch tab", "Sound"],
        "es" => ["Pulsar para hablar", "Susurro", "Silenciar el micrófono", "Ensordecer", "Cambiar de pestaña", "Sonido"],
        "it" => ["Premi per parlare", "Sussurro", "Disattiva il microfono", "Disattiva l'audio", "Cambia scheda", "Suono"],
        "de" => ["Push-to-Talk", "Flüstern", "Mikrofon stummschalten", "Ton ausschalten", "Tab wechseln", "Sound"],
        _ => ["Parler (push-to-talk)", "Chuchoter", "Couper le micro", "Sourdine (casque)", "Changer d'onglet", "Son"],
    };
    match role {
        Role::Talk => talk.into(),
        Role::Whisper(n) => format!("{whisper} {n}"),
        Role::Shortcut(Shortcut::ToggleMute) => mute.into(),
        Role::Shortcut(Shortcut::ToggleDeafen) => deafen.into(),
        Role::Shortcut(Shortcut::SwitchTab) => tab.into(),
        Role::Shortcut(Shortcut::Sound(row, col)) => format!("{sound} {}-{}", row + 1, col + 1),
    }
}

/// Identifiant d'un raccourci : rôle et combinaison.
fn id(w: &Watched) -> String {
    let role = match w.role {
        Role::Talk => "talk".into(),
        Role::Whisper(n) => format!("whisper{n}"),
        Role::Shortcut(Shortcut::ToggleMute) => "mute".into(),
        Role::Shortcut(Shortcut::ToggleDeafen) => "deafen".into(),
        Role::Shortcut(Shortcut::SwitchTab) => "tab".into(),
        Role::Shortcut(Shortcut::Sound(row, col)) => format!("sound{row}x{col}"),
    };
    format!("{role}:{}", w.combo)
}

/// La combinaison dans l'écriture du portail (« CTRL+SHIFT+v »). `None` si elle n'y existe pas (bouton de souris, modificateur
/// seul, deux touches ordinaires…) : l'utilisateur choisit alors une touche dans la fenêtre du système.
fn trigger(combo: &str, keysym: impl Fn(&str) -> Option<String>) -> Option<String> {
    let (mut mods, mut keys) = (Vec::new(), Vec::new());
    for k in combo.split('+') {
        match k {
            "LControl" | "RControl" => mods.push("CTRL"),
            "LShift" | "RShift" => mods.push("SHIFT"),
            "LAlt" => mods.push("ALT"),
            "LMeta" | "RMeta" => mods.push("LOGO"),
            "RAlt" | "CapsLock" | "NumLock" => return None, // Alt Gr et verrouillages : sans équivalent
            k => keys.push(keysym(k)?),
        }
    }
    mods.dedup();
    let [key] = keys.as_slice() else { return None };
    Some(mods.into_iter().chain([key.as_str()]).collect::<Vec<_>>().join("+"))
}

/// Nom du fichier `.desktop` qui présente Riftcom au bureau : celui du paquet .deb ou, pour une AppImage (qui n'en installe pas),
/// un fichier écrit ici, absent du menu des applications.
fn application_id() -> &'static str {
    const PACKAGE: &str = "Riftcom";
    const APPIMAGE: &str = "org.riftcom.client";
    let Some(program) = std::env::var_os("APPIMAGE") else { return PACKAGE };
    let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(std::path::PathBuf::from);
    let Some(data) = data.or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))) else { return PACKAGE };
    let (dir, file) = (data.join("applications"), format!("{APPIMAGE}.desktop"));
    let text = desktop_file(&program.to_string_lossy());
    if std::fs::read_to_string(dir.join(&file)).ok().as_deref() != Some(&text) {
        let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(&file), &text));
        thread::sleep(Duration::from_millis(500)); // le portail surveille ce dossier : le temps qu'il voie le fichier
    }
    APPIMAGE
}

fn desktop_file(program: &str) -> String {
    let mut exec = String::new();
    for c in program.chars() {
        match c {
            '\\' => exec.push_str(r"\\\\"), // protégé deux fois : pour la commande, puis pour le fichier
            '"' | '`' | '$' => exec.extend(['\\', '\\', c]),
            '%' => exec.push_str("%%"),
            c if c.is_control() => {}
            c => exec.push(c),
        }
    }
    format!("[Desktop Entry]\nType=Application\nName=Riftcom\nExec=\"{exec}\"\nNoDisplay=true\n")
}

enum Event {
    /// Liste voulue (vide : plus rien à surveiller).
    Want(Vec<Watched>),
    /// Réponse du portail à une demande : chemin, code (0 : accepté), contenu.
    Response(OwnedObjectPath, u32, HashMap<String, OwnedValue>),
    /// Le portail s'est relancé : tout est à refaire.
    Restarted,
}

/// Unique pour tout le programme : plusieurs onglets partagent les mêmes touches, et le bureau ne connaît qu'une application.
struct Hub {
    events: Mutex<Sender<Event>>,
    shared: Arc<HubState>,
}

#[derive(Default)]
struct HubState {
    /// Combinaisons enfoncées, par identifiant.
    active: Mutex<HashMap<String, String>>,
    users: Mutex<usize>,
    #[allow(clippy::type_complexity)]
    notice: Mutex<Option<Box<dyn Fn(&str) + Send>>>,
}

static HUB: OnceLock<Hub> = OnceLock::new();

fn hub() -> &'static Hub {
    HUB.get_or_init(|| {
        let (tx, rx) = channel();
        let shared = Arc::new(HubState::default());
        let (events, state) = (tx.clone(), shared.clone());
        let _ = thread::Builder::new().name("riftcom-portail".into()).spawn(move || run(rx, events, state));
        Hub { events: Mutex::new(tx), shared }
    })
}

/// Touches des raccourcis du système enfoncés en ce moment.
pub fn pressed() -> HashSet<String> {
    let Some(hub) = HUB.get() else { return HashSet::new() };
    lock(&hub.shared.active).values().flat_map(|combo| combo.split('+').map(String::from)).collect()
}

fn connect() -> zbus::Result<Connection> {
    let conn = Builder::session()?.method_timeout(CALL_TIMEOUT).build()?;
    // Avant tout autre appel au portail. Un portail plus ancien n'a pas ce registre : il reconnaît l'application lancée par le menu.
    let none: HashMap<&str, Value> = HashMap::new();
    let _ = conn.call_method(Some(PORTAL), PATH, Some("org.freedesktop.host.portal.Registry"), "Register", &(application_id(), none));
    Ok(conn)
}

/// Le bureau sait-il gérer des raccourcis globaux ? (Demandé une seule fois.)
pub fn available() -> bool {
    static ANSWER: OnceLock<bool> = OnceLock::new();
    *ANSWER.get_or_init(|| {
        let ask = || -> zbus::Result<u32> {
            let reply = connect()?.call_method(Some(PORTAL), PATH, Some("org.freedesktop.DBus.Properties"), "Get", &(SHORTCUTS, "version"))?;
            let version: OwnedValue = reply.body().deserialize()?;
            Ok(u32::try_from(version)?)
        };
        ask().is_ok_and(|v| v >= 1)
    })
}

/// Un utilisateur du portail (un onglet connecté). Quand il n'y en a plus, les touches sont rendues au bureau.
pub struct PortalKeys {
    last: Option<Vec<Watched>>,
}

impl PortalKeys {
    /// `notice` : message à montrer si les raccourcis sont refusés.
    pub fn new(notice: Box<dyn Fn(&str) + Send>) -> Self {
        let hub = hub();
        *lock(&hub.shared.users) += 1;
        *lock(&hub.shared.notice) = Some(notice);
        PortalKeys { last: None }
    }

    /// Ce qu'il faut surveiller ; appelé sans cesse, ne fait rien tant que la liste ne change pas.
    pub fn watch(&mut self, wanted: &[Watched]) {
        if self.last.as_deref() != Some(wanted) {
            self.last = Some(wanted.to_vec());
            let _ = lock(&hub().events).send(Event::Want(wanted.to_vec()));
        }
    }
}

impl Drop for PortalKeys {
    fn drop(&mut self) {
        let hub = hub();
        let mut users = lock(&hub.shared.users);
        *users -= 1;
        if *users == 0 {
            let _ = lock(&hub.events).send(Event::Want(Vec::new()));
        }
    }
}

/// Le thread qui parle au portail.
fn run(rx: Receiver<Event>, events: Sender<Event>, state: Arc<HubState>) {
    let mut wanted: Vec<Watched> = Vec::new();
    let mut bound: Vec<Watched> = Vec::new();
    let mut refused: Option<Vec<Watched>> = None;
    let mut open: Option<Connection> = None;
    let mut change: Option<Instant> = None;
    loop {
        let event = match change {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(at) => rx.recv_timeout(SETTLE.saturating_sub(at.elapsed())),
        };
        match event {
            Ok(Event::Want(list)) => {
                wanted = list;
                change = Some(Instant::now());
            }
            Ok(Event::Restarted) => {
                bound.clear();
                change = Some(Instant::now());
            }
            Ok(Event::Response(..)) => {} // demande abandonnée
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                change = None;
                if wanted == bound {
                    continue;
                }
                if let Some(conn) = open.take() {
                    let _ = conn.close(); // le portail ferme la session avec elle
                }
                lock(&state.active).clear();
                bound.clear();
                if wanted.is_empty() || refused.as_ref() == Some(&wanted) {
                    continue;
                }
                let say = |text: &str| {
                    if let Some(notice) = &*lock(&state.notice) {
                        notice(text);
                    }
                };
                match bind(&wanted, &rx, &events, &state) {
                    Ok(Bound::Yes(conn)) => {
                        open = Some(conn);
                        bound = wanted.clone();
                    }
                    Ok(Bound::Refused) => {
                        refused = Some(wanted.clone());
                        say(REFUSED);
                    }
                    Ok(Bound::Interrupted(event)) => {
                        if let Event::Want(list) = event {
                            wanted = list;
                        }
                        change = Some(Instant::now());
                    }
                    Err(e) => {
                        eprintln!("Raccourcis du bureau : {e}");
                        say(FAILED);
                    }
                }
            }
        }
    }
}

enum Bound {
    Yes(Connection),
    Refused,
    /// La liste a changé (ou le portail s'est relancé) avant la réponse.
    Interrupted(Event),
}

fn bind(wanted: &[Watched], rx: &Receiver<Event>, events: &Sender<Event>, state: &Arc<HubState>) -> zbus::Result<Bound> {
    let conn = connect()?;
    for rule in [
        format!("type='signal',sender='{PORTAL}'"),
        format!("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{PORTAL}'"),
    ] {
        conn.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "AddMatch", &rule)?;
    }
    let combos = wanted.iter().map(|w| (id(w), w.combo.clone())).collect();
    let (messages, tx, st) = (MessageIterator::from(&conn), events.clone(), state.clone());
    thread::Builder::new().name("riftcom-portail-lecture".into()).spawn(move || listen(messages, combos, tx, st)).map_err(|e| zbus::Error::Failure(e.to_string()))?;

    let options = HashMap::from([("handle_token", Value::from("riftcom_session")), ("session_handle_token", Value::from("riftcom"))]);
    let request: OwnedObjectPath = conn.call_method(Some(PORTAL), PATH, Some(SHORTCUTS), "CreateSession", &(options,))?.body().deserialize()?;
    let results = match answer(&request, wanted, rx) {
        Ok((0, results)) => results,
        Ok(_) => return Err(zbus::Error::Failure("session refusée".into())),
        Err(event) => return interrupted(conn, event),
    };
    let handle = results.get("session_handle").and_then(|v| String::try_from(v.clone()).ok()).ok_or(zbus::Error::Failure("session sans nom".into()))?;
    let session = OwnedObjectPath::try_from(handle)?;

    let keys = X11Keys::new();
    let lang = lock(&LANGUAGE).clone();
    let list: Vec<(String, HashMap<&str, Value>)> = wanted
        .iter()
        .map(|w| {
            let mut about = HashMap::from([("description", Value::from(describe(w.role, &lang)))]);
            if let Some(t) = trigger(&w.combo, |k| keys.as_ref()?.keysym_name(k)) {
                about.insert("preferred_trigger", Value::from(t));
            }
            (id(w), about)
        })
        .collect();
    let options = HashMap::from([("handle_token", Value::from("riftcom_bind"))]);
    let request: OwnedObjectPath = conn.call_method(Some(PORTAL), PATH, Some(SHORTCUTS), "BindShortcuts", &(&session, list, "", options))?.body().deserialize()?;
    match answer(&request, wanted, rx) {
        Ok((0, _)) => Ok(Bound::Yes(conn)),
        Ok(_) => {
            let _ = conn.close();
            Ok(Bound::Refused)
        }
        Err(event) => interrupted(conn, event),
    }
}

fn interrupted(conn: Connection, event: Event) -> zbus::Result<Bound> {
    let _ = conn.close();
    Ok(Bound::Interrupted(event))
}

/// Attend la réponse à une demande, aussi longtemps que l'utilisateur laisse la fenêtre du système ouverte.
fn answer(request: &OwnedObjectPath, wanted: &[Watched], rx: &Receiver<Event>) -> Result<(u32, HashMap<String, OwnedValue>), Event> {
    loop {
        match rx.recv() {
            Ok(Event::Response(path, code, results)) if path == *request => return Ok((code, results)),
            Ok(Event::Response(..)) => {}
            Ok(Event::Want(list)) if list == wanted => {} // un autre onglet, mêmes touches
            Ok(other) => return Err(other),
            Err(_) => return Err(Event::Restarted),
        }
    }
}

/// Lit les signaux du portail jusqu'à la fermeture de la connexion.
fn listen(messages: MessageIterator, combos: HashMap<String, String>, events: Sender<Event>, state: Arc<HubState>) {
    for msg in messages {
        let Ok(msg) = msg else { break };
        let header = msg.header();
        if header.message_type() != Type::Signal {
            continue;
        }
        let (interface, member) = (header.interface().map(|i| i.as_str()), header.member().map(|m| m.as_str()));
        match (interface, member) {
            (Some("org.freedesktop.portal.Request"), Some("Response")) => {
                if let (Some(path), Ok((code, results))) = (header.path(), msg.body().deserialize()) {
                    let _ = events.send(Event::Response(path.to_owned().into(), code, results));
                }
            }
            (Some(SHORTCUTS), Some(member @ ("Activated" | "Deactivated"))) => {
                let Ok((_, id, _, _)) = msg.body().deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>() else { continue };
                let mut active = lock(&state.active);
                match combos.get(&id) {
                    Some(combo) if member == "Activated" => active.insert(id, combo.clone()),
                    _ => active.remove(&id),
                };
            }
            (Some("org.freedesktop.portal.Session"), Some("Closed")) => lock(&state.active).clear(),
            (Some("org.freedesktop.DBus"), Some("NameOwnerChanged")) => {
                lock(&state.active).clear(); // plus personne pour signaler qu'une touche est relâchée
                if msg.body().deserialize::<(String, String, String)>().is_ok_and(|(_, _, new)| !new.is_empty()) {
                    let _ = events.send(Event::Restarted);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riftcom_client::net::TxControls;
    use zbus::message::Header;

    fn sym(k: &str) -> Option<String> {
        Some(match k {
            "V" => "v".into(),
            "Key1" => "ampersand".into(), // clavier français
            "F5" => "F5".into(),
            _ => return None,
        })
    }

    #[test]
    fn combinations_are_written_the_way_the_portal_reads_them() {
        assert_eq!(trigger("F5", sym).as_deref(), Some("F5"));
        assert_eq!(trigger("LControl+LShift+V", sym).as_deref(), Some("CTRL+SHIFT+v"));
        assert_eq!(trigger("LControl+RControl+Key1", sym).as_deref(), Some("CTRL+ampersand"));
        for none in ["Mouse4", "LControl", "F5+V", "RAlt+V", "LControl+Mouse4"] {
            assert_eq!(trigger(none, sym), None, "{none}");
        }
    }

    #[test]
    fn an_appimage_path_survives_the_desktop_file() {
        let text = desktop_file("/home/a b/100%/Rift$com\".AppImage");
        assert!(text.contains("Exec=\"/home/a b/100%%/Rift\\\\$com\\\\\".AppImage\"\n"), "{text}");
    }

    #[test]
    fn each_role_and_each_combination_has_its_own_identifier() {
        let w = |role, combo: &str| id(&Watched { role, combo: combo.into() });
        assert_eq!(w(Role::Whisper(2), "LControl+V"), "whisper2:LControl+V");
        assert_ne!(w(Role::Talk, "V"), w(Role::Talk, "F5"));
        assert_ne!(w(Role::Talk, "V"), w(Role::Whisper(1), "V"));
    }

    /// Ce que le faux portail a reçu.
    #[derive(Default)]
    struct Seen {
        app: Option<String>,
        client: String,
        shortcuts: Vec<(String, Option<String>)>,
        binds: usize,
        refuse: bool,
    }
    struct FakeRegistry(Arc<Mutex<Seen>>);
    #[zbus::interface(name = "org.freedesktop.host.portal.Registry")]
    impl FakeRegistry {
        fn register(&self, app_id: String, _options: HashMap<String, OwnedValue>) {
            lock(&self.0).app = Some(app_id);
        }
    }
    struct FakeShortcuts(Arc<Mutex<Seen>>);
    const SESSION: &str = "/org/freedesktop/portal/desktop/session/x/riftcom";
    /// La réponse part avant le retour de l'appel : le client ne doit pas la manquer.
    async fn respond(conn: &zbus::Connection, to: &str, token: &str, code: u32, results: HashMap<&str, Value<'_>>) -> OwnedObjectPath {
        let path = format!("/org/freedesktop/portal/desktop/request/x/{token}");
        conn.emit_signal(Some(to), path.as_str(), "org.freedesktop.portal.Request", "Response", &(code, results)).await.unwrap();
        OwnedObjectPath::try_from(path).unwrap()
    }
    #[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
    impl FakeShortcuts {
        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            1
        }
        async fn create_session(&self, _options: HashMap<String, OwnedValue>, #[zbus(header)] h: Header<'_>, #[zbus(connection)] conn: &zbus::Connection) -> zbus::fdo::Result<OwnedObjectPath> {
            if lock(&self.0).app.is_none() {
                return Err(zbus::fdo::Error::AccessDenied("An app id is required".into()));
            }
            let to = h.sender().unwrap().to_string();
            lock(&self.0).client = to.clone();
            Ok(respond(conn, &to, "s", 0, HashMap::from([("session_handle", Value::from(SESSION))])).await)
        }
        async fn bind_shortcuts(
            &self, _session: OwnedObjectPath, shortcuts: Vec<(String, HashMap<String, OwnedValue>)>, _parent: String, _options: HashMap<String, OwnedValue>,
            #[zbus(header)] h: Header<'_>, #[zbus(connection)] conn: &zbus::Connection,
        ) -> OwnedObjectPath {
            let refuse = {
                let mut seen = lock(&self.0);
                seen.binds += 1;
                seen.shortcuts = shortcuts.into_iter().map(|(id, mut d)| (id, d.remove("preferred_trigger").and_then(|v| String::try_from(v).ok()))).collect();
                seen.refuse
            };
            respond(conn, h.sender().unwrap().as_str(), "b", refuse as u32, HashMap::new()).await
        }
    }

    /// De bout en bout avec un faux portail (lancé par le workflow « Client Linux », sous un bus à part et un serveur X).
    #[test]
    #[ignore = "demande un bus de session à part et un serveur X"]
    fn a_shortcut_held_in_another_window_opens_the_microphone() {
        use crate::ptt::{KeySource, PttWatcher, SystemKeys};
        let seen = Arc::new(Mutex::new(Seen::default()));
        let server = Builder::session().unwrap().name(PORTAL).unwrap()
            .serve_at(PATH, FakeRegistry(seen.clone())).unwrap()
            .serve_at(PATH, FakeShortcuts(seen.clone())).unwrap()
            .build().unwrap();
        assert!(available());
        let wait = |what: &str, cond: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !cond() {
                assert!(t.elapsed() < Duration::from_secs(5), "{what}");
                thread::sleep(Duration::from_millis(10));
            }
        };
        let signal = |member: &str, id: &str| {
            let to = lock(&seen).client.clone();
            let none: HashMap<&str, Value> = HashMap::new();
            server.emit_signal(Some(to.as_str()), PATH, SHORTCUTS, member, &(OwnedObjectPath::try_from(SESSION).unwrap(), id, 0u64, none)).unwrap();
        };
        let notices = Arc::new(Mutex::new(Vec::new()));
        let key = Arc::new(Mutex::new(Some("F5".to_string())));
        let whispers = Arc::new(Mutex::new(vec![(1u8, "LControl+F1".to_string()), (2, "Mouse4".to_string())]));
        let controls = TxControls::new(0.01, 32_000);
        let spawn = || {
            let n = notices.clone();
            let source = move || SystemKeys::with_portal(Box::new(move |t| lock(&n).push(t.to_string()))).map(|s| Box::new(s) as Box<dyn KeySource>);
            PttWatcher::spawn(source, || panic!("clavier"), key.clone(), whispers.clone(), Default::default(), |_| {}, controls.clone(), Duration::from_millis(5))
        };
        let watcher = spawn();
        wait("liste proposée", &|| lock(&seen).binds == 1);
        assert_eq!(lock(&seen).app.as_deref(), Some("Riftcom"));
        assert_eq!(lock(&seen).shortcuts, [
            ("talk:F5".to_string(), Some("F5".to_string())),
            ("whisper1:LControl+F1".into(), Some("CTRL+F1".into())),
            ("whisper2:Mouse4".into(), None),
        ]);
        signal("Activated", "talk:F5");
        wait("micro ouvert", &|| controls.ptt_held());
        signal("Deactivated", "talk:F5");
        wait("micro fermé", &|| !controls.ptt_held());
        signal("Activated", "whisper2:Mouse4");
        wait("chuchotement", &|| controls.whisper_slot() == 2);

        // Un deuxième onglet ne repropose rien ; une touche changée, si, et ce qui était tenu est relâché.
        let second = spawn();
        thread::sleep(SETTLE * 2);
        assert_eq!(lock(&seen).binds, 1);
        drop(second);
        *lock(&key) = Some("F6".into());
        wait("nouvelle liste", &|| lock(&seen).binds == 2);
        wait("chuchotement fini", &|| controls.whisper_slot() == 0);

        // Refus : un message, et pas de nouvelle fenêtre à chaque reconnexion.
        lock(&seen).refuse = true;
        *lock(&key) = Some("F7".into());
        wait("message de refus", &|| lock(&notices).len() == 1);
        drop(watcher);
        thread::sleep(SETTLE * 2);
        let _again = spawn();
        thread::sleep(SETTLE * 2);
        assert_eq!(lock(&seen).binds, 3);
        assert_eq!(*lock(&notices), [REFUSED]);
    }
}
