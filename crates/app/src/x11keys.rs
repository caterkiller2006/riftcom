//! Lecture du clavier et de la souris sous Linux, par X11 : l'état des touches est lu quelle que soit la fenêtre au premier plan.
//!
//! On n'utilise pas `device_query` ici : sous X11, il confond le clic droit et la molette, prend la molette qui tourne pour les
//! boutons 4 et 5 et ne voit pas les boutons latéraux (numérotés 8 et 9 par X11, que seule l'extension XInput2 donne).
//!
//! Sous Wayland, une application ne voit pas les touches tapées dans une autre : par XWayland, celles des programmes X11 (Riftcom
//! compris) restent lisibles, pas celles des programmes Wayland. Voir `ptt::keys_are_limited`.

use std::collections::HashSet;
use std::os::raw::{c_char, c_int};
use std::ptr;

use x11::{xinput2, xlib};

/// Code de touche du noyau Linux (`input-event-codes.h`) et nom interne. X11 ajoute 8 à ce code.
/// C'est la position de la touche, nommée comme sur un clavier américain ; l'inscription réelle est donnée par `label`.
const KEYS: &[(u8, &str)] = &[
    (1, "Escape"), (2, "Key1"), (3, "Key2"), (4, "Key3"), (5, "Key4"), (6, "Key5"), (7, "Key6"), (8, "Key7"), (9, "Key8"), (10, "Key9"), (11, "Key0"),
    (12, "Minus"), (13, "Equal"), (14, "Backspace"), (15, "Tab"),
    (16, "Q"), (17, "W"), (18, "E"), (19, "R"), (20, "T"), (21, "Y"), (22, "U"), (23, "I"), (24, "O"), (25, "P"), (26, "LeftBracket"), (27, "RightBracket"),
    (28, "Enter"), (29, "LControl"),
    (30, "A"), (31, "S"), (32, "D"), (33, "F"), (34, "G"), (35, "H"), (36, "J"), (37, "K"), (38, "L"), (39, "Semicolon"), (40, "Apostrophe"), (41, "Grave"),
    (42, "LShift"), (43, "BackSlash"),
    (44, "Z"), (45, "X"), (46, "C"), (47, "V"), (48, "B"), (49, "N"), (50, "M"), (51, "Comma"), (52, "Dot"), (53, "Slash"), (54, "RShift"),
    (55, "NumpadMultiply"), (56, "LAlt"), (57, "Space"), (58, "CapsLock"),
    (59, "F1"), (60, "F2"), (61, "F3"), (62, "F4"), (63, "F5"), (64, "F6"), (65, "F7"), (66, "F8"), (67, "F9"), (68, "F10"), (87, "F11"), (88, "F12"),
    (183, "F13"), (184, "F14"), (185, "F15"), (186, "F16"), (187, "F17"), (188, "F18"), (189, "F19"), (190, "F20"),
    (69, "NumLock"), (70, "ScrollLock"),
    (71, "Numpad7"), (72, "Numpad8"), (73, "Numpad9"), (74, "NumpadSubtract"), (75, "Numpad4"), (76, "Numpad5"), (77, "Numpad6"), (78, "NumpadAdd"),
    (79, "Numpad1"), (80, "Numpad2"), (81, "Numpad3"), (82, "Numpad0"), (83, "NumpadDecimal"), (96, "NumpadEnter"), (98, "NumpadDivide"), (117, "NumpadEquals"),
    (86, "Oem102"), (97, "RControl"), (99, "PrintScreen"), (100, "RAlt"),
    (102, "Home"), (103, "Up"), (104, "PageUp"), (105, "Left"), (106, "Right"), (107, "End"), (108, "Down"), (109, "PageDown"), (110, "Insert"), (111, "Delete"),
    (119, "Pause"), (125, "LMeta"), (126, "RMeta"), (127, "Apps"),
    (163, "MediaNext"), (164, "MediaPlayPause"), (165, "MediaPrev"), (166, "MediaStop"),
];

/// Numéro X11 des boutons utilisables pour parler, et nom interne (celui de Windows). 4 à 7 sont la molette qui tourne.
const BUTTONS: &[(usize, &str)] = &[(2, "Mouse3"), (8, "Mouse4"), (9, "Mouse5")];

fn bit(mask: &[u8], n: usize) -> bool {
    mask.get(n / 8).is_some_and(|b| b & (1 << (n % 8)) != 0)
}

/// Touches enfoncées d'après la carte de 256 bits de `XQueryKeymap`.
fn keys_in(map: &[u8]) -> impl Iterator<Item = &'static str> + '_ {
    KEYS.iter().filter(|(code, _)| bit(map, *code as usize + 8)).map(|(_, n)| *n)
}

fn buttons_in(mask: &[u8]) -> impl Iterator<Item = &'static str> + '_ {
    BUTTONS.iter().filter(|(n, _)| bit(mask, *n)).map(|(_, n)| *n)
}

/// Caractère d'un symbole X11, accents seuls (touches mortes) compris.
fn keysym_char(sym: u64) -> Option<char> {
    let c = match sym {
        0xFE50 => '`',
        0xFE51 => '´',
        0xFE52 => '^',
        0xFE53 => '~',
        0xFE57 => '¨',
        0x21..=0x7E | 0xA1..=0xFF => char::from_u32(sym as u32)?,
        0x0100_0100..=0x0110_FFFF => char::from_u32(sym as u32 - 0x0100_0000)?,
        _ => return None,
    };
    (!c.is_control()).then_some(c)
}

/// Connexion au serveur X ; elle reste dans le thread qui l'a ouverte.
pub struct X11Keys {
    display: *mut xlib::Display,
    /// Pointeur principal selon XInput2, `None` si l'extension manque (pas de boutons de souris alors).
    pointer: Option<c_int>,
}

impl X11Keys {
    pub fn new() -> Option<Self> {
        unsafe {
            let display = xlib::XOpenDisplay(ptr::null());
            if display.is_null() {
                return None;
            }
            let (mut opcode, mut event, mut error) = (0, 0, 0);
            let (mut major, mut minor) = (2, 0);
            let xi2 = xlib::XQueryExtension(display, c"XInputExtension".as_ptr(), &mut opcode, &mut event, &mut error) != 0
                && xinput2::XIQueryVersion(display, &mut major, &mut minor) == 0;
            Some(X11Keys { display, pointer: if xi2 { Self::master_pointer(display) } else { None } })
        }
    }

    /// Le pointeur principal, qui réunit toutes les souris. (`XIGetClientPointer` ne répond que si un programme l'a choisi.)
    unsafe fn master_pointer(display: *mut xlib::Display) -> Option<c_int> {
        let mut n = 0;
        let list = xinput2::XIQueryDevice(display, xinput2::XIAllMasterDevices, &mut n);
        if list.is_null() {
            return None;
        }
        let id = std::slice::from_raw_parts(list, n.max(0) as usize).iter().find(|d| d._use == xinput2::XIMasterPointer).map(|d| d.deviceid);
        xinput2::XIFreeDeviceInfo(list);
        id
    }

    pub fn pressed(&self) -> HashSet<String> {
        let mut map = [0u8; 32];
        unsafe { xlib::XQueryKeymap(self.display, map.as_mut_ptr() as *mut c_char) };
        let mut set: HashSet<String> = keys_in(&map).map(String::from).collect();
        if let Some(id) = self.pointer {
            set.extend(buttons_in(&self.buttons(id)).map(String::from));
        }
        set
    }

    fn buttons(&self, id: c_int) -> Vec<u8> {
        unsafe {
            let (mut root, mut child) = (0, 0);
            let (mut x, mut y, mut wx, mut wy) = (0.0, 0.0, 0.0, 0.0);
            let mut buttons = xinput2::XIButtonState { mask_len: 0, mask: ptr::null_mut() };
            let mut mods: xinput2::XIModifierState = std::mem::zeroed();
            let mut group: xinput2::XIModifierState = std::mem::zeroed();
            let window = xlib::XDefaultRootWindow(self.display);
            xinput2::XIQueryPointer(self.display, id, window, &mut root, &mut child, &mut x, &mut y, &mut wx, &mut wy, &mut buttons, &mut mods, &mut group);
            if buttons.mask.is_null() {
                return Vec::new();
            }
            let mask = std::slice::from_raw_parts(buttons.mask, buttons.mask_len.max(0) as usize).to_vec();
            xlib::XFree(buttons.mask.cast());
            mask
        }
    }

    /// Symbole de la touche avec la disposition en cours ; `level` 1 : avec Maj (ou Verr. num. pour le pavé numérique).
    fn keysym(&self, name: &str, level: c_int) -> Option<u64> {
        let code = KEYS.iter().find(|(_, n)| *n == name)?.0 + 8;
        let sym = unsafe {
            let mut state: xlib::_XkbStateRec = std::mem::zeroed();
            let group = if xlib::XkbGetState(self.display, 0x100, &mut state) == 0 { state.group } else { 0 }; // 0x100 : clavier principal
            xlib::XkbKeycodeToKeysym(self.display, code, group as c_int, level)
        };
        Some(sym as u64)
    }

    /// Nom X11 du symbole (« v », « ampersand », « KP_7 »), celui qu'attendent les raccourcis du bureau.
    pub fn keysym_name(&self, name: &str) -> Option<String> {
        let sym = self.keysym(name, name.starts_with("Numpad") as c_int)?;
        let text = unsafe { xlib::XKeysymToString(sym as xlib::KeySym) };
        (!text.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy().into_owned())
    }

    /// Ce qui est inscrit sur la touche avec la disposition en cours (« A » pour `Q` sur un AZERTY).
    pub fn label(&self, name: &str) -> Option<String> {
        let sym = self.keysym(name, 0)?;
        // « ß » en majuscule donnerait « SS » : on ne garde que les majuscules d'un seul caractère.
        let c = keysym_char(sym)?;
        let mut up = c.to_uppercase();
        Some(if up.len() == 1 { up.next().unwrap_or(c) } else { c }.to_string())
    }
}

impl Drop for X11Keys {
    fn drop(&mut self) {
        unsafe { xlib::XCloseDisplay(self.display) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(bits: &[usize]) -> [u8; 32] {
        let mut m = [0u8; 32];
        for b in bits {
            m[b / 8] |= 1 << (b % 8);
        }
        m
    }

    #[test]
    fn every_key_has_a_name_the_settings_accept_and_appears_once() {
        let mut names = HashSet::new();
        let mut codes = HashSet::new();
        for (code, name) in KEYS {
            assert!(crate::ptt::is_valid_key(name), "{name}");
            assert!(names.insert(name) && codes.insert(code), "{name} en double");
        }
    }

    #[test]
    fn the_keymap_is_read_with_the_x11_offset() {
        assert_eq!(keys_in(&mask(&[47 + 8, 29 + 8])).collect::<HashSet<_>>(), HashSet::from(["V", "LControl"]));
    }

    #[test]
    fn side_buttons_are_seen_but_neither_the_wheel_nor_the_right_click() {
        assert_eq!(buttons_in(&mask(&[1, 3, 4, 5, 6, 7])).count(), 0);
        assert_eq!(buttons_in(&mask(&[2, 8, 9])).collect::<Vec<_>>(), ["Mouse3", "Mouse4", "Mouse5"]);
        assert_eq!(buttons_in(&[0b100]).collect::<Vec<_>>(), ["Mouse3"], "masque court");
    }

    #[test]
    fn keysyms_give_the_printed_character() {
        assert_eq!(keysym_char(0x26), Some('&'));
        assert_eq!(keysym_char(0xE9), Some('é'));
        assert_eq!(keysym_char(0xFE52), Some('^'), "touche morte");
        assert_eq!(keysym_char(0x0100_0153), Some('œ'));
        assert_eq!(keysym_char(0xFFE3), None, "Ctrl n'a pas de caractère");
    }

    /// Avec un vrai serveur X et `xdotool` (lancé par le workflow « Client Linux ») : touches et boutons tenus, lus, puis relâchés.
    #[test]
    #[ignore = "demande un serveur X et xdotool"]
    fn a_real_x_server_reports_held_keys_and_side_buttons() {
        let xdo = |args: &[&str]| {
            assert!(std::process::Command::new("xdotool").args(args).status().expect("xdotool").success());
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        let keys = X11Keys::new().expect("serveur X");
        assert_eq!(keys.pressed(), HashSet::new());
        xdo(&["keydown", "F5"]);
        xdo(&["mousedown", "8"]);
        assert_eq!(keys.pressed(), HashSet::from(["F5".to_string(), "Mouse4".to_string()]));
        xdo(&["mouseup", "8"]);
        xdo(&["keyup", "F5"]);
        xdo(&["mousedown", "3"]);
        assert_eq!(keys.pressed(), HashSet::new(), "le clic droit ne compte pas");
        xdo(&["mouseup", "3"]);
        assert_eq!(keys.keysym_name("V").as_deref(), Some("v"));
        assert_eq!(keys.keysym_name("Numpad7").as_deref(), Some("KP_7"));
        assert_eq!(keys.label("Q").as_deref(), Some("Q"), "clavier américain de Xvfb");
    }
}
