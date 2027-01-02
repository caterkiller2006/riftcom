//! Push-to-talk : lecture de l'état du clavier et de la souris, même quand une autre fenêtre (un jeu)
//! est au premier plan. Sous Windows, c'est `GetAsyncKeyState` (via `device_query`) ; aucun hook installé. Sous Linux : `x11keys`.
//!
//! Limite connue : Windows peut ne pas transmettre ces touches si le jeu est lancé « en tant
//! qu'administrateur » alors que Riftcom ne l'est pas ; dans ce cas, lance Riftcom en administrateur aussi.

use std::collections::HashSet;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use device_query::Keycode;
#[cfg(not(target_os = "linux"))]
use device_query::{DeviceQuery, DeviceState};
use riftcom_client::net::TxControls;

/// Source de l'état des touches ; remplaçable dans les tests.
pub trait KeySource {
    /// Noms des touches et boutons enfoncés à l'instant : « LControl », « V », « F5 », « Mouse4 »…
    fn pressed(&mut self) -> HashSet<String>;
    /// Ce qui va être surveillé, redonné à chaque lecture : certaines sources doivent le demander au système.
    fn watch(&mut self, _wanted: &[Watched]) {}
}

/// À quoi sert une combinaison surveillée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Talk,
    /// Profil de chuchotement (1 à 8).
    Whisper(u8),
    Shortcut(Shortcut),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub role: Role,
    pub combo: String,
}

/// Message affiché à la connexion quand `keys_are_limited`.
pub const LIMITED_KEYS: &str = "Session Wayland : le push-to-talk et les raccourcis peuvent ne pas répondre quand une autre fenêtre est au premier plan. Utilise la détection de voix, ou choisis une session Xorg (X11) à l'écran de connexion.";

/// Sous Wayland, les touches ne sont lisibles que lorsque la fenêtre au premier plan est Riftcom ou un programme X11.
pub fn keys_are_limited() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// Sous Wayland, le bureau peut-il signaler lui-même les raccourcis ?
pub fn system_shortcuts() -> bool {
    #[cfg(target_os = "linux")]
    return keys_are_limited() && crate::portal::available();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Langue des raccourcis présentés par le bureau (sans effet ailleurs que sous Linux).
pub fn set_language(lang: &str) {
    #[cfg(target_os = "linux")]
    crate::portal::set_language(lang);
    #[cfg(not(target_os = "linux"))]
    let _ = lang;
}

/// X11 pour toutes les touches ; en plus, sous Wayland, les raccourcis du bureau.
#[cfg(target_os = "linux")]
pub struct SystemKeys {
    x11: Option<crate::x11keys::X11Keys>,
    portal: Option<crate::portal::PortalKeys>,
}

#[cfg(target_os = "linux")]
impl SystemKeys {
    /// Pour choisir une touche. `None` sans serveur X (ni XWayland).
    pub fn new() -> Option<Self> {
        Some(SystemKeys { x11: Some(crate::x11keys::X11Keys::new()?), portal: None })
    }

    /// Pour surveiller les touches configurées. `notice` : message à montrer si le bureau les refuse.
    pub fn watching(notice: impl Fn(&str) + Send + 'static) -> Option<Self> {
        if system_shortcuts() { Self::with_portal(Box::new(notice)) } else { Self::new() }
    }

    pub(crate) fn with_portal(notice: Box<dyn Fn(&str) + Send>) -> Option<Self> {
        Some(SystemKeys { x11: crate::x11keys::X11Keys::new(), portal: Some(crate::portal::PortalKeys::new(notice)) })
    }
}

#[cfg(target_os = "linux")]
impl KeySource for SystemKeys {
    fn pressed(&mut self) -> HashSet<String> {
        // Le bureau garde pour lui les touches de ses raccourcis : X11 ne les voit plus, même pour en choisir une.
        let mut set = crate::portal::pressed();
        if let Some(x11) = &self.x11 {
            set.extend(x11.pressed());
        }
        set
    }

    fn watch(&mut self, wanted: &[Watched]) {
        if let Some(portal) = &mut self.portal {
            portal.watch(wanted);
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub struct SystemKeys(DeviceState);

#[cfg(not(target_os = "linux"))]
impl SystemKeys {
    /// `None` si le système ne permet pas de lire le clavier (session sans affichage, par exemple).
    pub fn new() -> Option<Self> {
        DeviceState::checked_new().map(SystemKeys)
    }

    pub fn watching(_notice: impl Fn(&str) + Send + 'static) -> Option<Self> {
        Self::new()
    }
}

#[cfg(not(target_os = "linux"))]
impl KeySource for SystemKeys {
    fn pressed(&mut self) -> HashSet<String> {
        let mut set: HashSet<String> = self.0.get_keys().iter().map(|k| k.to_string()).collect();
        #[cfg(windows)]
        for (name, vk) in EXTRA_KEYS {
            if (unsafe { sys::GetAsyncKeyState(*vk as i32) } as u16) & 0x8000 != 0 {
                set.insert((*name).to_string());
            }
        }
        let mouse = self.0.get_mouse();
        for (i, down) in mouse.button_pressed.iter().enumerate() {
            if i >= 1 && *down {
                set.insert(format!("Mouse{i}"));
            }
        }
        set
    }
}

/// Touches que `device_query` ne connaît pas (Windows les ignore donc) : nom interne et code virtuel Windows. « Oem8 » est
/// la touche « ! » d'un clavier AZERTY, « Oem102 » la touche « < > » ; leur libellé réel dépend de la disposition du clavier.
const EXTRA_KEYS: &[(&str, u32)] = &[
    ("Oem8", 0xDF), ("Oem102", 0xE2), ("Pause", 0x13), ("PrintScreen", 0x2C), ("NumLock", 0x90), ("ScrollLock", 0x91), ("Apps", 0x5D),
    ("MediaNext", 0xB0), ("MediaPrev", 0xB1), ("MediaStop", 0xB2), ("MediaPlayPause", 0xB3),
];

/// Touches dont le nom interne est celui d'un clavier américain, mais dont l'inscription réelle dépend de la disposition
/// (« Key1 » est « & » sur un AZERTY, « Slash » est « : »…). Nom interne et code virtuel Windows.
const LAYOUT_KEYS: &[(&str, u32)] = &[
    ("Key0", 0x30), ("Key1", 0x31), ("Key2", 0x32), ("Key3", 0x33), ("Key4", 0x34), ("Key5", 0x35), ("Key6", 0x36), ("Key7", 0x37), ("Key8", 0x38), ("Key9", 0x39),
    ("Grave", 0xC0), ("Minus", 0xBD), ("Equal", 0xBB), ("LeftBracket", 0xDB), ("RightBracket", 0xDD), ("BackSlash", 0xDC), ("Semicolon", 0xBA),
    ("Apostrophe", 0xDE), ("Comma", 0xBC), ("Dot", 0xBE), ("Slash", 0xBF), ("Oem8", 0xDF), ("Oem102", 0xE2),
    ("A", 0x41), ("B", 0x42), ("C", 0x43), ("D", 0x44), ("E", 0x45), ("F", 0x46), ("G", 0x47), ("H", 0x48), ("I", 0x49), ("J", 0x4A), ("K", 0x4B), ("L", 0x4C), ("M", 0x4D),
    ("N", 0x4E), ("O", 0x4F), ("P", 0x50), ("Q", 0x51), ("R", 0x52), ("S", 0x53), ("T", 0x54), ("U", 0x55), ("V", 0x56), ("W", 0x57), ("X", 0x58), ("Y", 0x59), ("Z", 0x5A),
];

#[cfg(windows)]
mod sys {
    #[link(name = "user32")]
    extern "system" {
        pub fn GetAsyncKeyState(vkey: i32) -> i16;
        pub fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
        pub fn GetKeyNameTextW(lparam: i32, buf: *mut u16, size: i32) -> i32;
    }
}

/// Libellé d'une touche selon la disposition de clavier en cours, à partir de `vk_to_char` (code virtuel → caractère non
/// décalé, comme `MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR)` : le bit de poids fort signale une touche morte, « ^ » par exemple).
#[cfg_attr(not(windows), allow(dead_code))]
fn layout_label_with(name: &str, vk_to_char: impl Fn(u32) -> u32) -> Option<String> {
    let vk = LAYOUT_KEYS.iter().find(|(n, _)| *n == name)?.1;
    let ch = char::from_u32(vk_to_char(vk) & 0x7FFF_FFFF)?;
    (ch > ' ' && !ch.is_control()).then(|| ch.to_uppercase().collect())
}

/// Libellé de la touche sur le clavier de l'utilisateur (« & » pour `Key1` sur un AZERTY), `None` si on ne le sait pas.
pub fn layout_label(name: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use sys::*;
        let from_char = layout_label_with(name, |vk| unsafe { MapVirtualKeyW(vk, 2) });
        if from_char.is_some() {
            return from_char;
        }
        // Touche sans caractère : on demande son nom à Windows (dans la langue du système).
        let vk = LAYOUT_KEYS.iter().find(|(n, _)| *n == name)?.1;
        let scan = unsafe { MapVirtualKeyW(vk, 0) };
        if scan == 0 {
            return None;
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetKeyNameTextW((scan << 16) as i32, buf.as_mut_ptr(), buf.len() as i32) };
        return (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]));
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        None
    }
}

/// Libellés de toutes les touches dont l'inscription dépend de la disposition (vide ailleurs que sous Windows et Linux).
#[cfg(target_os = "linux")]
pub fn layout_labels() -> std::collections::BTreeMap<String, String> {
    let Some(keys) = crate::x11keys::X11Keys::new() else { return Default::default() };
    LAYOUT_KEYS.iter().filter_map(|(n, _)| keys.label(n).map(|l| (n.to_string(), l))).collect()
}

#[cfg(not(target_os = "linux"))]
pub fn layout_labels() -> std::collections::BTreeMap<String, String> {
    LAYOUT_KEYS.iter().filter_map(|(n, _)| layout_label(n).map(|l| (n.to_string(), l))).collect()
}

/// Une touche ou un bouton utilisable pour parler. Les clics gauche et droit (Mouse1, Mouse2) sont exclus :
/// ils servent à l'interface.
pub fn is_valid_key(name: &str) -> bool {
    match name.strip_prefix("Mouse") {
        Some(n) => matches!(n, "3" | "4" | "5"),
        None => Keycode::from_str(name).is_ok() || EXTRA_KEYS.iter().any(|(n, _)| *n == name),
    }
}

/// Nombre maximal de touches dans une combinaison.
pub const MAX_COMBO: usize = 4;

fn is_modifier(k: &str) -> bool {
    matches!(k, "LControl" | "RControl" | "LShift" | "RShift" | "LAlt" | "RAlt" | "LOption" | "ROption" | "LMeta" | "RMeta" | "Command" | "RCommand")
}

/// Une combinaison s'écrit « LControl+V » : les touches séparées par « + ». Une touche seule reste valide (« F5 »).
/// Renvoie la forme canonique (modificateurs d'abord, puis le reste par ordre alphabétique, sans doublon), ou `None`
/// si elle est vide, trop longue ou contient une touche inconnue.
pub fn normalize_combo(combo: &str) -> Option<String> {
    let mut keys: Vec<&str> = combo.split('+').map(str::trim).collect();
    if keys.is_empty() || keys.len() > MAX_COMBO || keys.iter().any(|k| !is_valid_key(k)) {
        return None;
    }
    keys.sort_by(|a, b| (!is_modifier(a), *a).cmp(&(!is_modifier(b), *b)));
    keys.dedup();
    Some(keys.join("+"))
}

pub fn is_valid_combo(combo: &str) -> bool {
    normalize_combo(combo).is_some_and(|n| n == combo)
}

fn combo_keys(combo: &str) -> impl Iterator<Item = &str> {
    combo.split('+')
}

/// Toutes les touches de la combinaison sont-elles enfoncées ?
pub fn combo_held(combo: &str, pressed: &HashSet<String>) -> bool {
    combo_keys(combo).all(|k| pressed.contains(k))
}

/// Parmi les combinaisons actives en même temps, ne garde que les plus précises : « V » (parler) et « LControl+V »
/// (chuchoter) tenues ensemble ne déclenchent que le chuchotement.
fn most_specific<'a>(active: Vec<(usize, &'a str)>) -> Vec<(usize, &'a str)> {
    let sets: Vec<HashSet<&str>> = active.iter().map(|(_, c)| combo_keys(c).collect()).collect();
    active
        .iter()
        .enumerate()
        .filter(|(i, _)| !sets.iter().enumerate().any(|(j, other)| j != *i && other.len() > sets[*i].len() && sets[*i].is_subset(other)))
        .map(|(_, a)| *a)
        .collect()
}

/// Attend qu'une touche, ou une combinaison, soit enfoncée puis relâchée, et renvoie son nom canonique (« V »,
/// « LControl+V »). `None` : délai dépassé, annulation (Échap) ou arrêt demandé. Ce qui est déjà enfoncé au départ
/// (le clic sur « Choisir ») est ignoré tant que ce n'est pas relâché.
pub fn capture_combo(src: &mut dyn KeySource, timeout: Duration, poll: Duration, cancel: &AtomicBool) -> Option<String> {
    let start = Instant::now();
    let mut ignored = src.pressed();
    let mut peak: Vec<String> = Vec::new();
    while start.elapsed() < timeout && !cancel.load(Ordering::Relaxed) {
        let now = src.pressed();
        ignored.retain(|k| now.contains(k)); // une touche relâchée redevient capturable
        let fresh: Vec<&String> = now.iter().filter(|k| !ignored.contains(*k) && is_capturable(k)).collect();
        if fresh.iter().any(|k| k.as_str() == "Escape") {
            return None;
        }
        if fresh.is_empty() {
            if !peak.is_empty() {
                return normalize_combo(&peak.join("+"));
            }
        } else {
            let mut fresh = fresh;
            fresh.sort();
            for k in fresh {
                if peak.len() < MAX_COMBO && !peak.contains(k) {
                    peak.push(k.clone());
                }
            }
        }
        thread::sleep(poll);
    }
    None
}

fn is_capturable(k: &str) -> bool {
    k == "Escape" || is_valid_key(k)
}

/// Action déclenchée par un raccourci (une pression = un basculement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shortcut {
    ToggleMute,
    ToggleDeafen,
    /// Le micro passe à l'onglet suivant.
    SwitchTab,
    /// Case du soundboard (ligne, colonne).
    Sound(u8, u8),
}

/// Thread qui recopie l'état de la touche choisie dans `TxControls` (10 ms de précision).
pub struct PttWatcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl PttWatcher {
    /// `make_source` est exécuté DANS le thread de surveillance (certaines sources, comme celle de Linux, ne peuvent
    /// pas changer de thread). S'il renvoie `None`, `on_unavailable` est appelé et le push-to-talk reste inactif.
    /// `key` : la touche ou combinaison à surveiller, modifiable à tout moment ; `None` désactive le push-to-talk.
    /// `shortcuts` : raccourcis de bascule (micro, casque), modifiables à tout moment ; `on_shortcut` est appelé une fois
    /// à chaque fois que la combinaison devient enfoncée (pas en continu).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        make_source: impl FnOnce() -> Option<Box<dyn KeySource>> + Send + 'static,
        on_unavailable: impl FnOnce() + Send + 'static,
        key: Arc<Mutex<Option<String>>>,
        whisper_keys: Arc<Mutex<Vec<(u8, String)>>>,
        shortcuts: Arc<Mutex<Vec<(Shortcut, String)>>>,
        on_shortcut: impl Fn(Shortcut) + Send + 'static,
        controls: Arc<TxControls>,
        poll: Duration,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = thread::Builder::new()
            .name("riftcom-ptt".into())
            .spawn(move || {
                let Some(mut source) = make_source() else {
                    on_unavailable();
                    return;
                };
                // Raccourcis déjà enfoncés au démarrage : ils ne déclenchent rien tant qu'ils ne sont pas relâchés.
                let mut was_down: HashSet<Shortcut> = HashSet::new();
                let mut first = true;
                while !s.load(Ordering::Relaxed) {
                    let wanted = key.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let whispers = whisper_keys.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let toggles = shortcuts.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let watched: Vec<Watched> = wanted.iter().map(|k| (Role::Talk, k))
                        .chain(whispers.iter().map(|(n, k)| (Role::Whisper(*n), k)))
                        .chain(toggles.iter().map(|(s, k)| (Role::Shortcut(*s), k)))
                        .map(|(role, k)| Watched { role, combo: k.clone() })
                        .collect();
                    source.watch(&watched);
                    if wanted.is_none() && whispers.is_empty() && toggles.is_empty() {
                        controls.set_ptt_mode(false);
                        controls.set_ptt_held(false);
                        controls.set_whisper_slot(0);
                        was_down.clear();
                        thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                    let pressed = source.pressed();
                    // Toutes les combinaisons configurées, avec leur rôle : 0 = parler, 1..=8 = chuchoter, 100+ = raccourcis.
                    let mut all: Vec<(usize, &str)> = Vec::new();
                    if let Some(k) = &wanted {
                        all.push((0, k));
                    }
                    all.extend(whispers.iter().map(|(n, k)| (*n as usize, k.as_str())));
                    all.extend(toggles.iter().enumerate().map(|(i, (_, k))| (100 + i, k.as_str())));
                    let active = most_specific(all.into_iter().filter(|(_, c)| combo_held(c, &pressed)).collect());
                    controls.set_ptt_mode(wanted.is_some());
                    controls.set_ptt_held(active.iter().any(|(r, _)| *r == 0));
                    // Plusieurs profils de chuchotement actifs : le plus petit numéro l'emporte.
                    let slot = active.iter().filter(|(r, _)| (1..=8).contains(r)).map(|(r, _)| *r as u8).min().unwrap_or(0);
                    controls.set_whisper_slot(slot);
                    let down_now: HashSet<Shortcut> = active.iter().filter(|(r, _)| *r >= 100).map(|(r, _)| toggles[r - 100].0).collect();
                    if !first {
                        for sc in down_now.difference(&was_down) {
                            on_shortcut(*sc);
                        }
                    }
                    first = false;
                    was_down = down_now;
                    thread::sleep(poll);
                }
                controls.set_ptt_mode(false);
                controls.set_ptt_held(false);
                controls.set_whisper_slot(0);
            })
            .ok();
        PttWatcher { stop, thread }
    }
}

impl Drop for PttWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Source scriptée : chaque appel à `pressed` renvoie l'état suivant (le dernier est répété).
    struct Script(VecDeque<Vec<&'static str>>);
    impl KeySource for Script {
        fn pressed(&mut self) -> HashSet<String> {
            let v = if self.0.len() > 1 { self.0.pop_front().unwrap() } else { self.0.front().cloned().unwrap_or_default() };
            v.into_iter().map(String::from).collect()
        }
    }
    fn script(states: &[&[&'static str]]) -> Script {
        Script(states.iter().map(|s| s.to_vec()).collect())
    }
    const FAST: Duration = Duration::from_millis(1);
    fn no_shortcuts() -> Arc<Mutex<Vec<(Shortcut, String)>>> {
        Arc::new(Mutex::new(Vec::new()))
    }

    #[test]
    fn watcher_reports_an_unavailable_keyboard() {
        let (tx, rx) = std::sync::mpsc::channel();
        let _w = PttWatcher::spawn(|| None, move || tx.send(()).unwrap(), Arc::new(Mutex::new(None)), Arc::new(Mutex::new(Vec::new())), no_shortcuts(), |_| {}, TxControls::new(0.01, 32_000), FAST);
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
    }

    #[test]
    fn watcher_selects_the_whisper_profile_whose_key_is_held() {
        struct Shared(Arc<Mutex<HashSet<String>>>);
        impl KeySource for Shared {
            fn pressed(&mut self) -> HashSet<String> {
                self.0.lock().unwrap().clone()
            }
        }
        let pressed = Arc::new(Mutex::new(HashSet::new()));
        let whispers = Arc::new(Mutex::new(vec![(1u8, "F5".to_string()), (2, "F6".to_string())]));
        let controls = TxControls::new(0.01, 32_000);
        let p2 = pressed.clone();
        let _w = PttWatcher::spawn(move || Some(Box::new(Shared(p2)) as Box<dyn KeySource>), || {}, Arc::new(Mutex::new(None)), whispers.clone(), no_shortcuts(), |_| {}, controls.clone(), FAST);
        let wait = |cond: &dyn Fn() -> bool| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(2) && !cond() {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(cond());
        };
        assert_eq!(controls.whisper_slot(), 0);
        pressed.lock().unwrap().insert("F6".into());
        wait(&|| controls.whisper_slot() == 2);
        pressed.lock().unwrap().insert("F5".into());
        wait(&|| controls.whisper_slot() == 1); // deux touches : le plus petit numéro
        pressed.lock().unwrap().clear();
        wait(&|| controls.whisper_slot() == 0);
        // Touche reconfigurée à chaud.
        *whispers.lock().unwrap() = vec![(3, "Mouse4".to_string())];
        pressed.lock().unwrap().insert("Mouse4".into());
        wait(&|| controls.whisper_slot() == 3);
        // Plus aucun profil : retour à la voix normale.
        whispers.lock().unwrap().clear();
        wait(&|| controls.whisper_slot() == 0);
        assert!(!controls.ptt_mode());
    }

    #[test]
    fn valid_keys() {
        for ok in ["LControl", "V", "F5", "Key1", "Space", "Mouse3", "Mouse4", "Mouse5", "CapsLock"] {
            assert!(is_valid_key(ok), "{ok}");
        }
        for bad in ["", "Mouse1", "Mouse2", "Mouse9", "Pas une touche", "lcontrol"] {
            assert!(!is_valid_key(bad), "{bad}");
        }
    }

    #[test]
    fn capture_returns_a_single_key_once_released_and_ignores_what_was_already_down() {
        // Le clic sur « Choisir » (Mouse1) et une touche déjà tenue (LShift) ne comptent pas ; puis V, relâchée.
        let mut s = script(&[&["LShift", "Mouse1"], &["LShift"], &["LShift", "V"], &["LShift"]]);
        assert_eq!(capture_combo(&mut s, Duration::from_secs(1), FAST, &AtomicBool::new(false)), Some("V".into()));
    }

    #[test]
    fn capture_builds_a_combination_with_modifiers_first() {
        let mut s = script(&[&[], &["V"], &["V", "LControl"], &["LControl"], &[]]);
        assert_eq!(capture_combo(&mut s, Duration::from_secs(1), FAST, &AtomicBool::new(false)), Some("LControl+V".into()));
        // Souris latérale + clavier, dans n'importe quel ordre.
        let mut s = script(&[&[], &["Mouse4"], &["Mouse4", "LShift"], &[]]);
        assert_eq!(capture_combo(&mut s, Duration::from_secs(1), FAST, &AtomicBool::new(false)), Some("LShift+Mouse4".into()));
        // Une touche de modificateur seule reste un choix valide (comme avant).
        let mut s = script(&[&[], &["LControl"], &[]]);
        assert_eq!(capture_combo(&mut s, Duration::from_secs(1), FAST, &AtomicBool::new(false)), Some("LControl".into()));
    }

    #[test]
    fn capture_stops_adding_keys_after_the_limit() {
        let mut s = script(&[&[], &["A", "B", "C", "D", "E", "F"], &[]]);
        let got = capture_combo(&mut s, Duration::from_secs(1), FAST, &AtomicBool::new(false)).unwrap();
        assert_eq!(got.split('+').count(), MAX_COMBO);
    }

    #[test]
    fn capture_can_be_cancelled_or_time_out() {
        let mut s = script(&[&[], &["LControl"], &["LControl", "Escape"]]);
        assert_eq!(capture_combo(&mut s, Duration::from_secs(1), FAST, &AtomicBool::new(false)), None, "Échap annule même au milieu d'une combinaison");
        let mut s = script(&[&[]]);
        assert_eq!(capture_combo(&mut s, Duration::from_millis(30), FAST, &AtomicBool::new(false)), None);
        let cancel = AtomicBool::new(true);
        assert_eq!(capture_combo(&mut script(&[&[]]), Duration::from_secs(5), FAST, &cancel), None);
    }

    #[test]
    fn combos_are_normalised_and_validated() {
        assert_eq!(normalize_combo("V+LControl").as_deref(), Some("LControl+V"));
        assert_eq!(normalize_combo("LShift+LControl+F5").as_deref(), Some("LControl+LShift+F5"));
        assert_eq!(normalize_combo("V+V").as_deref(), Some("V"), "doublon retiré");
        assert_eq!(normalize_combo("F5").as_deref(), Some("F5"));
        for bad in ["", "+", "V+", "+V", "V+Mouse1", "A+B+C+D+E", "Pas+une touche"] {
            assert_eq!(normalize_combo(bad), None, "{bad}");
        }
        assert!(is_valid_combo("LControl+V"));
        assert!(!is_valid_combo("V+LControl"), "pas sous forme canonique");
    }

    #[test]
    fn the_more_specific_combination_wins() {
        let held: HashSet<String> = ["LControl", "V"].iter().map(|s| s.to_string()).collect();
        assert!(combo_held("LControl+V", &held) && combo_held("V", &held) && !combo_held("LShift+V", &held));
        let all = vec![(0usize, "V"), (1, "LControl+V"), (2, "F5")];
        let active = most_specific(all.into_iter().filter(|(_, c)| combo_held(c, &held)).collect());
        assert_eq!(active, vec![(1, "LControl+V")], "V seule est masquée par LControl+V");
    }

    #[test]
    fn watcher_handles_combinations_and_one_shot_shortcuts() {
        struct Shared(Arc<Mutex<HashSet<String>>>);
        impl KeySource for Shared {
            fn pressed(&mut self) -> HashSet<String> {
                self.0.lock().unwrap().clone()
            }
        }
        let pressed = Arc::new(Mutex::new(HashSet::new()));
        let key = Arc::new(Mutex::new(Some("V".to_string())));
        let whispers = Arc::new(Mutex::new(vec![(1u8, "LControl+V".to_string())]));
        let shortcuts = Arc::new(Mutex::new(vec![(Shortcut::ToggleMute, "LControl+M".to_string()), (Shortcut::ToggleDeafen, "F9".to_string())]));
        let fired = Arc::new(Mutex::new(Vec::new()));
        let controls = TxControls::new(0.01, 32_000);
        let (p2, f2) = (pressed.clone(), fired.clone());
        let _w = PttWatcher::spawn(move || Some(Box::new(Shared(p2)) as Box<dyn KeySource>), || {}, key, whispers, shortcuts.clone(), move |sc| f2.lock().unwrap().push(sc), controls.clone(), FAST);
        let wait = |cond: &dyn Fn() -> bool| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(2) && !cond() {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(cond());
        };
        let set = |keys: &[&str]| *pressed.lock().unwrap() = keys.iter().map(|k| k.to_string()).collect();
        // V seul : on parle, pas de chuchotement.
        set(&["V"]);
        wait(&|| controls.ptt_held());
        assert_eq!(controls.whisper_slot(), 0);
        // Ctrl+V : le chuchotement remplace la parole normale.
        set(&["LControl", "V"]);
        wait(&|| controls.whisper_slot() == 1);
        assert!(!controls.ptt_held());
        // Le chuchotement ne se déclenche pas en pressant seulement Ctrl.
        set(&["LControl"]);
        wait(&|| controls.whisper_slot() == 0 && !controls.ptt_held());
        // Un raccourci ne se déclenche qu'une fois par pression, même maintenu.
        set(&["F9"]);
        wait(&|| fired.lock().unwrap().len() == 1);
        thread::sleep(Duration::from_millis(60));
        assert_eq!(*fired.lock().unwrap(), vec![Shortcut::ToggleDeafen]);
        set(&[]);
        thread::sleep(Duration::from_millis(30));
        set(&["LControl", "M"]);
        wait(&|| fired.lock().unwrap().len() == 2);
        assert_eq!(fired.lock().unwrap()[1], Shortcut::ToggleMute);
        // Raccourci retiré à chaud : plus rien.
        shortcuts.lock().unwrap().clear();
        set(&[]);
        thread::sleep(Duration::from_millis(30));
        set(&["F9"]);
        thread::sleep(Duration::from_millis(120));
        assert_eq!(fired.lock().unwrap().len(), 2);
    }

    #[test]
    fn watcher_reports_an_unavailable_keyboard_and_leaves_voice_mode() {
        let (tx, rx) = std::sync::mpsc::channel();
        let controls = TxControls::new(0.01, 32_000);
        let key = Arc::new(Mutex::new(Some("V".to_string())));
        let _w = PttWatcher::spawn(|| None, move || tx.send(()).unwrap(), key, Arc::new(Mutex::new(Vec::new())), no_shortcuts(), |_| {}, controls.clone(), FAST);
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
        assert!(!controls.ptt_mode(), "sans clavier lisible, on reste en détection de voix");
    }

    #[test]
    fn watcher_mirrors_the_key_into_the_controls() {
        struct Shared(Arc<Mutex<HashSet<String>>>);
        impl KeySource for Shared {
            fn pressed(&mut self) -> HashSet<String> {
                self.0.lock().unwrap().clone()
            }
        }
        let pressed = Arc::new(Mutex::new(HashSet::new()));
        let key = Arc::new(Mutex::new(None));
        let controls = TxControls::new(0.01, 32_000);
        let src = Shared(pressed.clone());
        let _w = PttWatcher::spawn(move || Some(Box::new(src) as Box<dyn KeySource>), || panic!("source disponible"), key.clone(), Arc::new(Mutex::new(Vec::new())), no_shortcuts(), |_| {}, controls.clone(), FAST);
        let wait = |cond: &dyn Fn() -> bool| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(2) && !cond() {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(cond());
        };

        // Aucune touche choisie : mode voix.
        pressed.lock().unwrap().insert("V".into());
        thread::sleep(Duration::from_millis(250));
        assert!(!controls.ptt_mode() && !controls.ptt_held());
        // Touche choisie : mode PTT, suit l'état.
        *key.lock().unwrap() = Some("V".into());
        wait(&|| controls.ptt_mode() && controls.ptt_held());
        pressed.lock().unwrap().clear();
        wait(&|| controls.ptt_mode() && !controls.ptt_held());
        pressed.lock().unwrap().insert("V".into());
        wait(&|| controls.ptt_held());
        // Désactivation à chaud.
        *key.lock().unwrap() = None;
        wait(&|| !controls.ptt_mode() && !controls.ptt_held());
    }

    /// Disposition AZERTY simulée : (code virtuel → caractère non décalé), comme `MapVirtualKeyW(vk, 2)`.
    fn azerty(vk: u32) -> u32 {
        match vk {
            0x31 => '&' as u32,
            0x32 => 'é' as u32,
            0xBF => ':' as u32,
            0xDF => '!' as u32,
            0xBA => '$' as u32,
            0xC0 => '²' as u32,
            0xDD => '^' as u32 | 0x8000_0000, // touche morte
            0x56 => 'V' as u32,
            _ => 0,
        }
    }

    #[test]
    fn key_labels_follow_the_keyboard_layout_not_the_internal_us_names() {
        let l = |n| layout_label_with(n, azerty);
        assert_eq!(l("Key1").as_deref(), Some("&"));
        assert_eq!(l("Key2").as_deref(), Some("É"), "mis en majuscule comme sur la touche");
        assert_eq!(l("Slash").as_deref(), Some(":"));
        assert_eq!(l("Oem8").as_deref(), Some("!"));
        assert_eq!(l("Semicolon").as_deref(), Some("$"));
        assert_eq!(l("Grave").as_deref(), Some("²"));
        assert_eq!(l("RightBracket").as_deref(), Some("^"), "touche morte reconnue");
        assert_eq!(l("V").as_deref(), Some("V"));
        assert_eq!(l("Key3"), None, "caractère inconnu : on laisse l'interface choisir");
        assert_eq!(l("F5"), None, "touche sans rapport avec la disposition");
    }

    #[test]
    fn extra_keys_are_valid_and_combinable() {
        for k in ["Oem8", "Oem102", "Pause", "MediaPlayPause", "NumLock"] {
            assert!(is_valid_key(k), "{k}");
        }
        assert_eq!(normalize_combo("Oem8+LControl").as_deref(), Some("LControl+Oem8"));
        assert!(!is_valid_key("Oem9") && !is_valid_key("VK_DF"));
        // Chaque nom de disposition est connu de l'application (sinon la touche ne pourrait pas être enregistrée).
        for (n, _) in LAYOUT_KEYS {
            assert!(is_valid_key(n), "{n}");
        }
    }
}
