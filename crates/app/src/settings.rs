//! Réglages de l'utilisateur, conservés dans `settings.json` (dossier de configuration de Riftcom).
//! Le mot de passe d'un serveur n'y est JAMAIS enregistré.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

/// Type d'un destinataire de chuchotement.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    User,
    Channel,
    Role,
}

/// Destinataire d'un profil de chuchotement, désigné par un **identifiant** qui ne change pas quand quelqu'un modifie son
/// pseudo ou qu'un salon est renommé :
/// - `user` : identifiant de la personne sur ce serveur (16 chiffres hexadécimaux, donné par le serveur) ;
/// - `channel` : numéro du salon (fichier des salons du serveur) ;
/// - `role` : nom interne du rôle (fichier des rôles du serveur).
///
/// `label` est le dernier nom connu (pseudo, nom du salon, nom affiché du rôle) : il sert à l'affichage hors connexion et
/// reste à jour tant qu'on est connecté. Un `id` vide désigne un destinataire repris d'un ancien profil, trouvé par son nom
/// et converti en identifiant dès qu'il est reconnu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WhisperTargetCfg {
    pub kind: TargetKind,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
}

/// Ancien format (avant les identifiants) : destinataire désigné par son nom.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LegacyTarget {
    pub kind: TargetKind,
    pub value: String,
}

/// Un profil de chuchotement : une touche (au choix), des destinataires, et éventuellement « forcé » (annonce audible même
/// casque coupé, réservée aux rôles qui en ont la permission).
///
/// Nom, touche et « forcé » valent pour tous les serveurs ; les destinataires, eux, sont propres à chaque serveur (leurs
/// identifiants n'ont de sens que là) : `servers` les range par empreinte du serveur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WhisperProfileCfg {
    pub name: String,
    pub key: Option<String>,
    pub forced: bool,
    pub servers: BTreeMap<String, Vec<WhisperTargetCfg>>,
    /// Destinataires de l'ancien format, convertis à la prochaine connexion à un serveur puis effacés.
    #[serde(rename = "targets", skip_serializing_if = "Vec::is_empty")]
    pub legacy: Vec<LegacyTarget>,
}

impl WhisperProfileCfg {
    /// Destinataires de ce profil sur le serveur `fingerprint`.
    pub fn targets_on(&self, fingerprint: &str) -> &[WhisperTargetCfg] {
        self.servers.get(fingerprint).map_or(&[], Vec::as_slice)
    }
}

pub const MAX_TARGETS: usize = 16;
const MAX_SERVERS_PER_PROFILE: usize = 32;

/// Identifiant d'utilisateur tel qu'on l'écrit : 16 chiffres hexadécimaux.
pub fn uid_to_hex(uid: u64) -> String {
    format!("{uid:016x}")
}

/// Inverse de `uid_to_hex` ; `None` si le texte n'est pas exactement 16 chiffres hexadécimaux.
pub fn uid_from_hex(s: &str) -> Option<u64> {
    (s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u64::from_str_radix(s, 16).ok()).flatten()
}

/// Code de langue : « auto », ou 2 à 8 lettres minuscules, chiffres ou tirets ; sinon « auto ».
pub fn clean_language(v: &str) -> String {
    let v = v.trim().to_lowercase();
    if v == "auto" || (v.len() >= 2 && v.len() <= 8 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) { v } else { "auto".into() }
}

fn clean_text(v: &str, max: usize) -> String {
    v.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

fn id_is_valid(kind: TargetKind, id: &str) -> bool {
    match kind {
        TargetKind::User => uid_from_hex(id).is_some(),
        TargetKind::Channel => !id.is_empty() && id.len() <= 10 && id.bytes().all(|b| b.is_ascii_digit()) && id.parse::<u32>().is_ok(),
        TargetKind::Role => !id.is_empty() && id.chars().count() <= 24 && !id.chars().any(char::is_control),
    }
}

pub(crate) fn fingerprint_is_valid(fp: &str) -> bool {
    !fp.is_empty() && fp.len() <= 64 && fp.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

pub const MAX_PROFILES: usize = 8;
pub const MAX_SAVED_SERVERS: usize = 50;

/// Un serveur gardé dans le Serveur Hub. Jamais de mot de passe ni de clé ici : seulement de quoi le retrouver.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SavedServer {
    pub name: String,
    /// Adresse ou adresse:port.
    pub address: String,
    /// Pseudo à utiliser sur ce serveur ; vide : celui des réglages.
    pub nick: String,
    /// Un mot de passe est retenu pour ce serveur. Seulement l'indication : le mot de passe est dans le coffre de mots de passe du système.
    pub remembered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub nick: String,
    /// Dernier serveur utilisé (adresse ou adresse:port).
    pub address: String,
    /// Nom (ou début de nom) du micro ; `None` = celui par défaut du système.
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Seuil de détection de voix (0 = toujours émettre).
    pub vad: f32,
    /// Niveau du micro en pour cent (100 = inchangé), 0 à 300.
    pub mic_gain: u32,
    /// Réduction de bruit du micro (RNNoise) ; activée par défaut : sous Linux surtout, le micro est souvent réglé très fort.
    pub noise_suppression: bool,
    /// Anti-écho, pour qui joue le son sur haut-parleurs ; désactivé par défaut.
    pub echo_cancel: bool,
    /// Volume général, 0 à 100.
    pub master_volume: u32,
    /// Push-to-talk : n'émettre que la touche choisie enfoncée (au lieu de la détection de voix).
    pub ptt_enabled: bool,
    /// Touche ou combinaison de touches (« V », « Mouse4 », « LControl+V »…).
    pub ptt_key: Option<String>,
    /// Raccourcis qui coupent / rétablissent le micro et le son (touche ou combinaison, comme `ptt_key`).
    pub mute_key: Option<String>,
    pub deafen_key: Option<String>,
    /// Raccourci qui passe d'un onglet à l'autre.
    pub tab_key: Option<String>,
    /// Volume des salons de l'onglet en retrait, 0 à 100.
    pub other_tab_volume: u32,
    /// Montrer la bannière des serveurs au-dessus du chat.
    pub show_banner: bool,
    /// Profils de chuchotement (au plus 8) ; le numéro de profil est la position dans la liste.
    pub whisper_profiles: Vec<WhisperProfileCfg>,
    /// La croix de la fenêtre réduit l'application dans la zone de notification au lieu de la fermer.
    pub close_to_tray: bool,
    /// Serveurs du Serveur Hub.
    pub servers: Vec<SavedServer>,
    /// Serveur préféré du Hub (son adresse) ; vide : aucun.
    pub favorite_server: String,
    /// Se connecter automatiquement au serveur préféré au lancement.
    pub auto_connect: bool,
    /// Langue de l'interface : « auto » (langue du système) ou un code (« fr », « en »…).
    pub language: String,
    /// Thème d'interface : identifiant d'un thème fourni (« riftcom-sombre »…) ou d'un thème de l'utilisateur.
    pub theme: String,
    /// Vérifier au lancement (au plus une fois par jour) si une nouvelle version existe sur GitHub.
    pub check_updates: bool,
    /// Version dont l'utilisateur a refusé la notification (« Ignorer cette version ») ; vide : aucune.
    pub skipped_version: String,
    /// Sons d'événements (arrivées, départs, déconnexion, messages privés).
    pub sounds: crate::sounds::SoundSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            nick: std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(),
            address: String::new(),
            input_device: None,
            output_device: None,
            vad: 0.01,
            mic_gain: 100,
            noise_suppression: true,
            echo_cancel: false,
            master_volume: 100,
            ptt_enabled: false,
            ptt_key: None,
            mute_key: None,
            deafen_key: None,
            tab_key: None,
            other_tab_volume: 60,
            show_banner: true,
            whisper_profiles: Vec::new(),
            close_to_tray: false,
            servers: Vec::new(),
            favorite_server: String::new(),
            auto_connect: false,
            language: "auto".into(),
            theme: crate::themes::DEFAULT_THEME.into(),
            check_updates: true,
            skipped_version: String::new(),
            sounds: Default::default(),
        }
    }
}

impl Settings {
    /// Ramène les valeurs dans des bornes raisonnables (fichier édité à la main, ancienne version…).
    pub fn sanitized(mut self) -> Self {
        self.language = clean_language(&self.language);
        self.theme = crate::themes::clean_theme(&self.theme);
        if !self.vad.is_finite() || self.vad < 0.0 {
            self.vad = 0.01;
        }
        self.vad = self.vad.min(1.0);
        self.master_volume = self.master_volume.min(100);
        self.other_tab_volume = self.other_tab_volume.min(100);
        self.sounds = self.sounds.sanitized();
        self.mic_gain = self.mic_gain.min(riftcom_client::net::MAX_MIC_GAIN_PERCENT);
        self.nick = self.nick.trim().to_string();
        self.input_device = self.input_device.filter(|d| !d.trim().is_empty());
        self.output_device = self.output_device.filter(|d| !d.trim().is_empty());
        self.ptt_key = self.ptt_key.as_deref().and_then(crate::ptt::normalize_combo);
        if self.ptt_key.is_none() {
            self.ptt_enabled = false; // pas de touche valide : on reste en détection de voix
        }
        let mut seen: Vec<String> = Vec::new();
        self.servers = std::mem::take(&mut self.servers)
            .into_iter()
            .filter_map(|v| {
                let address = clean_text(&v.address, 100);
                let key = address.to_lowercase();
                if address.is_empty() || seen.contains(&key) {
                    return None; // pas d'adresse, ou déjà présent
                }
                seen.push(key);
                let name = clean_text(&v.name, 40);
                Some(SavedServer { name: if name.is_empty() { address.clone() } else { name }, address, nick: clean_text(&v.nick, riftcom_protocol::MAX_NICK), remembered: v.remembered })
            })
            .take(MAX_SAVED_SERVERS)
            .collect();
        // Le serveur préféré doit être dans la liste (c'est l'adresse qui fait le lien) ; sinon, plus de connexion automatique.
        let fav = self.favorite_server.trim().to_lowercase();
        match self.servers.iter().find(|v| v.address.to_lowercase() == fav) {
            Some(v) => self.favorite_server = v.address.clone(),
            None => {
                self.favorite_server.clear();
                self.auto_connect = false;
            }
        }
        self.whisper_profiles.truncate(MAX_PROFILES);
        // Une combinaison n'a qu'un seul usage : la parole, un chuchotement, ou un raccourci (pas deux fois la même).
        let mut used: Vec<String> = self.ptt_key.clone().into_iter().collect();
        for slot in [&mut self.mute_key, &mut self.deafen_key, &mut self.tab_key] {
            *slot = slot.as_deref().and_then(crate::ptt::normalize_combo).filter(|k| !used.contains(k));
            used.extend(slot.clone());
        }
        for (i, p) in self.whisper_profiles.iter_mut().enumerate() {
            p.name = p.name.trim().chars().take(24).collect();
            if p.name.is_empty() {
                p.name = format!("Profil {}", i + 1);
            }
            // Une touche valide, et utilisée une seule fois (le push-to-talk compte aussi).
            p.key = p.key.take().and_then(|k| crate::ptt::normalize_combo(&k));
            if let Some(k) = &p.key {
                if used.contains(k) {
                    p.key = None;
                } else {
                    used.push(k.clone());
                }
            }
            p.legacy = std::mem::take(&mut p.legacy)
                .into_iter()
                .filter_map(|t| {
                    let value = clean_text(&t.value, 48);
                    (!value.is_empty()).then_some(LegacyTarget { kind: t.kind, value })
                })
                .take(MAX_TARGETS)
                .collect();
            let servers = std::mem::take(&mut p.servers);
            p.servers = servers
                .into_iter()
                .filter(|(fp, _)| fingerprint_is_valid(fp))
                .take(MAX_SERVERS_PER_PROFILE)
                .map(|(fp, targets)| {
                    let mut clean: Vec<WhisperTargetCfg> = Vec::new();
                    for t in targets {
                        let label = clean_text(&t.label, 48);
                        let id = t.id.trim().to_string();
                        // Ni identifiant valide ni nom à retrouver : rien à garder. Un identifiant invalide mais un nom
                        // présent redevient un destinataire « à retrouver par son nom ».
                        let id = if id_is_valid(t.kind, &id) { id } else { String::new() };
                        if id.is_empty() && label.is_empty() {
                            continue;
                        }
                        let same = |o: &WhisperTargetCfg| o.kind == t.kind && if id.is_empty() { o.id.is_empty() && o.label.eq_ignore_ascii_case(&label) } else { o.id == id };
                        if clean.iter().any(same) {
                            continue;
                        }
                        clean.push(WhisperTargetCfg { kind: t.kind, id, label });
                    }
                    clean.truncate(MAX_TARGETS);
                    (fp, clean)
                })
                .filter(|(_, t)| !t.is_empty())
                .collect();
        }
        self
    }

    /// Touches de chuchotement actives : (numéro de profil, touche).
    pub fn whisper_keys(&self) -> Vec<(u8, String)> {
        self.whisper_profiles.iter().enumerate().filter_map(|(i, p)| p.key.clone().map(|k| (i as u8 + 1, k))).collect()
    }

    /// Raccourcis de bascule actifs (micro, son).
    pub fn shortcuts(&self) -> Vec<(crate::ptt::Shortcut, String)> {
        let mut v = Vec::new();
        if let Some(k) = &self.mute_key {
            v.push((crate::ptt::Shortcut::ToggleMute, k.clone()));
        }
        if let Some(k) = &self.deafen_key {
            v.push((crate::ptt::Shortcut::ToggleDeafen, k.clone()));
        }
        if let Some(k) = &self.tab_key {
            v.push((crate::ptt::Shortcut::SwitchTab, k.clone()));
        }
        v
    }

    /// La touche à surveiller, si le push-to-talk est actif.
    pub fn effective_ptt_key(&self) -> Option<String> {
        self.ptt_enabled.then(|| self.ptt_key.clone()).flatten()
    }

    /// Charge les réglages ; un fichier absent ou illisible donne les valeurs par défaut.
    pub fn load(dir: &Path) -> Self {
        fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        fs::write(&tmp, serde_json::to_string_pretty(self).expect("sérialisation") + "\n")?;
        fs::rename(&tmp, dir.join(FILE))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_server_hub_list_is_cleaned_and_never_holds_secrets() {
        let mut st = Settings::default();
        st.servers = vec![
            SavedServer { name: "  Course 24H  ".into(), address: " vox.exemple.org:9999 ".into(), nick: "Pilote\n1".into(), remembered: true },
            SavedServer { name: "doublon".into(), address: "VOX.exemple.org:9999".into(), nick: String::new(), remembered: false },
            SavedServer { name: "sans adresse".into(), address: "  ".into(), nick: String::new(), remembered: false },
            SavedServer { name: String::new(), address: "10.0.0.2".into(), nick: "x".repeat(100), remembered: false },
        ];
        st.servers.extend((0..80).map(|i| SavedServer { name: format!("s{i}"), address: format!("h{i}.test"), nick: String::new(), remembered: false }));
        let mut st = st.sanitized();
        assert_eq!(st.servers.len(), MAX_SAVED_SERVERS);
        assert_eq!(st.servers[0], SavedServer { name: "Course 24H".into(), address: "vox.exemple.org:9999".into(), nick: "Pilote1".into(), remembered: true });
        assert_eq!(st.servers[1].name, "10.0.0.2", "sans nom : l'adresse sert de nom");
        assert_eq!(st.servers[1].nick.len(), riftcom_protocol::MAX_NICK);
        // Serveur préféré : retrouvé par son adresse (casse libre) ; s'il n'est pas dans la liste, tout est remis à zéro.
        st.favorite_server = " VOX.exemple.org:9999 ".into();
        st.auto_connect = true;
        let st = st.sanitized();
        assert_eq!((st.favorite_server.as_str(), st.auto_connect), ("vox.exemple.org:9999", true));
        let mut gone = st.clone();
        gone.favorite_server = "inconnu.test".into();
        let gone = gone.sanitized();
        assert!(gone.favorite_server.is_empty() && !gone.auto_connect);
        let json = serde_json::to_string(&st).unwrap();
        assert!(!json.contains("password") && !json.contains("token"), "aucun secret dans les réglages");
        // Ancien fichier de réglages : les nouveaux champs prennent leur valeur par défaut.
        let old: Settings = serde_json::from_str(r#"{"nick":"a"}"#).unwrap();
        assert!(!old.close_to_tray && old.servers.is_empty());
        assert!(old.check_updates && old.skipped_version.is_empty(), "ancien fichier : vérification des mises à jour activée par défaut");
        assert_eq!(old.language, "auto", "ancien fichier : langue automatique");
        assert_eq!(old.theme, crate::themes::DEFAULT_THEME, "ancien fichier : thème par défaut");
        assert_eq!(clean_language(" EN "), "en");
        assert_eq!(clean_language("../../x"), "auto");
        assert_eq!(clean_language(""), "auto");
    }

    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("riftcom-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn roundtrip_and_defaults() {
        let dir = temp("rt");
        assert_eq!(Settings::load(&dir), Settings::default().sanitized());
        let s = Settings { nick: "David".into(), address: "10.0.0.2:9987".into(), input_device: Some("HyperX".into()), vad: 0.02, master_volume: 70, ..Settings::default() };
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), s);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_or_partial_files_are_tolerated() {
        let dir = temp("bad");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), "{ pas du json").unwrap();
        assert_eq!(Settings::load(&dir).vad, 0.01);
        // Fichier partiel / ancien : les champs absents prennent leur valeur par défaut.
        fs::write(dir.join(FILE), r#"{ "nick": "Zoé" }"#).unwrap();
        let s = Settings::load(&dir);
        assert_eq!((s.nick.as_str(), s.vad, s.master_volume), ("Zoé", 0.01, 100));
        // Valeurs absurdes ramenées dans les bornes.
        fs::write(dir.join(FILE), r#"{ "vad": -3, "master_volume": 900, "input_device": "  " }"#).unwrap();
        let s = Settings::load(&dir);
        assert_eq!((s.vad, s.master_volume, s.input_device), (0.01, 100, None));
        assert_eq!(s.mic_gain, 100, "réglage absent (ancienne version) : micro inchangé");
        assert!(s.noise_suppression, "réglage absent : réduction de bruit active");
        assert!(!s.echo_cancel, "réglage absent : pas d'anti-écho");
        fs::write(dir.join(FILE), r#"{ "noise_suppression": false, "mic_gain": 9000 }"#).unwrap();
        assert!(!Settings::load(&dir).noise_suppression, "coupée par l'utilisateur : elle le reste");
        assert_eq!(Settings::load(&dir).mic_gain, 300, "plafonné à 300 %");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn combinations_are_normalised_and_each_one_has_a_single_use() {
        let s = Settings {
            ptt_enabled: true,
            ptt_key: Some("V+LControl".into()),
            mute_key: Some("LControl+V".into()), // déjà prise par la parole
            deafen_key: Some("LShift+F9".into()),
            whisper_profiles: vec![
                WhisperProfileCfg { key: Some("LShift+F9".into()), ..Default::default() }, // déjà prise par le raccourci
                WhisperProfileCfg { key: Some("LControl+LShift+F5".into()), ..Default::default() },
                WhisperProfileCfg { key: Some("V".into()), ..Default::default() }, // incluse dans une autre : permis
                WhisperProfileCfg { key: Some("Mouse1+V".into()), ..Default::default() }, // clic gauche interdit
            ],
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.ptt_key.as_deref(), Some("LControl+V"));
        assert_eq!((s.mute_key.clone(), s.deafen_key.as_deref()), (None, Some("LShift+F9")));
        let keys: Vec<_> = s.whisper_profiles.iter().map(|p| p.key.as_deref()).collect();
        assert_eq!(keys, vec![None, Some("LControl+LShift+F5"), Some("V"), None]);
        assert_eq!(s.shortcuts(), vec![(crate::ptt::Shortcut::ToggleDeafen, "LShift+F9".to_string())]);
    }

    #[test]
    fn push_to_talk_settings_are_validated() {
        let mut s = Settings { ptt_enabled: true, ptt_key: Some("LControl".into()), ..Settings::default() }.sanitized();
        assert_eq!(s.effective_ptt_key().as_deref(), Some("LControl"));
        s.ptt_enabled = false;
        assert_eq!(s.effective_ptt_key(), None, "touche gardée mais mode désactivé");
        assert_eq!(s.ptt_key.as_deref(), Some("LControl"));
        // Touche inconnue ou clic gauche : refusés, et le mode retombe sur la détection de voix.
        for bad in ["Mouse1", "n'importe quoi", ""] {
            let s = Settings { ptt_enabled: true, ptt_key: Some(bad.into()), ..Settings::default() }.sanitized();
            assert_eq!((s.ptt_enabled, s.ptt_key), (false, None), "{bad}");
        }
        // Activé sans touche : désactivé.
        assert!(!Settings { ptt_enabled: true, ..Settings::default() }.sanitized().ptt_enabled);
    }

    #[test]
    fn whisper_profiles_are_sanitized() {
        use TargetKind::*;
        let lg = |kind, v: &str| LegacyTarget { kind, value: v.into() };
        let p = |name: &str, key: Option<&str>, legacy: Vec<LegacyTarget>| WhisperProfileCfg { name: name.into(), key: key.map(String::from), legacy, ..Default::default() };
        let s = Settings {
            ptt_enabled: true,
            ptt_key: Some("LControl".into()),
            whisper_profiles: vec![
                p("  Annonce pilotes  ", Some("F5"), vec![lg(Channel, "Jeux"), lg(User, "  "), lg(Role, "pilote")]),
                p("", Some("F5"), vec![lg(User, "Zoé")]),                       // touche déjà prise
                p("Direction", Some("LControl"), vec![lg(Role, "directeur")]),     // = push-to-talk
                p("Cassée", Some("Mouse1"), vec![]),                                   // clic gauche interdit
                p(&"x".repeat(60), Some("F6"), (0..40).map(|i| lg(User, &format!("u{i}"))).collect()),
            ],
            ..Settings::default()
        }
        .sanitized();
        let names: Vec<_> = s.whisper_profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names[0], "Annonce pilotes");
        assert_eq!(names[1], "Profil 2");
        assert_eq!(names[4].len(), 24);
        let keys: Vec<_> = s.whisper_profiles.iter().map(|p| p.key.as_deref()).collect();
        assert_eq!(keys, vec![Some("F5"), None, None, None, Some("F6")]);
        assert_eq!(s.whisper_profiles[0].legacy, vec![lg(Channel, "Jeux"), lg(Role, "pilote")], "destinataire vide retiré");
        assert_eq!(s.whisper_profiles[4].legacy.len(), 16);
        assert_eq!(s.whisper_keys(), vec![(1, "F5".to_string()), (5, "F6".to_string())]);
        // Plus de 8 profils : les premiers seulement.
        let many = Settings { whisper_profiles: (0..12).map(|i| p(&format!("p{i}"), None, vec![])).collect(), ..Settings::default() }.sanitized();
        assert_eq!(many.whisper_profiles.len(), MAX_PROFILES);
        // Aller-retour JSON.
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
        assert!(json.contains(r#""kind":"channel""#), "{json}");
    }

    #[test]
    fn the_password_is_not_a_setting() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!json.to_lowercase().contains("password"));
    }
}
