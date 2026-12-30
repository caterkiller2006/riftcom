//! Soundboard : une grille de boutons, chacun avec son fichier, sa destination, sa touche et son volume.
//!
//! La grille est dans `soundboard.json`, les sons dans `soundboard/` (WAV 48 kHz mono, nommés par leur empreinte : le même
//! fichier utilisé deux fois n'est gardé qu'une fois). L'envoi se fait par `TxControls::start_sound`, comme une voix.

use std::fs;
use std::path::{Path, PathBuf};

use riftcom_client::codec::SAMPLE_RATE;
use serde::{Deserialize, Serialize};

use crate::avatars::{hash_to_hex, hex_to_hash};
use crate::settings::{WhisperProfileCfg, MAX_PROFILES};
use crate::sounds;

/// Durée maximale d'un son envoyé sans le droit « Sons longs ».
pub const MAX_SECONDS: usize = 30;
/// Avec ce droit. C'est aussi la limite de ce que la grille accepte de garder : le droit dépend du serveur, pas la grille.
pub const MAX_LONG_SECONDS: usize = 300;
/// La grille va de 1 × 1 à 8 × 8.
pub const MAX_SIDE: u8 = 8;
/// Destination à choisir : le profil visé n'existe plus, ou la grille vient de quelqu'un d'autre.
pub const DEST_NONE: u8 = 255;
const FILE: &str = "soundboard.json";
const DIR: &str = "soundboard";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    pub row: u8,
    pub col: u8,
    pub name: String,
    /// « #rrggbb ».
    pub color: String,
    /// Nom du fichier d'origine, pour l'affichage.
    pub file: String,
    /// Empreinte du son dans `soundboard/` ; vide : pas encore de son.
    pub sound: String,
    /// 0 : mon salon ; 1 à 8 : profil de chuchotement ; `DEST_NONE` : à choisir.
    pub dest: u8,
    pub key: Option<String>,
    /// 0 à 100.
    pub volume: u32,
    /// Le micro ne passe pas pendant le son.
    pub cut_mic: bool,
}

impl Default for Pad {
    fn default() -> Self {
        Self { row: 0, col: 0, name: String::new(), color: "#38bdf8".into(), file: String::new(), sound: String::new(), dest: 0, key: None, volume: 80, cut_mic: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub rows: u8,
    pub cols: u8,
    pub pads: Vec<Pad>,
}

impl Default for Board {
    fn default() -> Self {
        Self { rows: 3, cols: 4, pads: Vec::new() }
    }
}

fn clean(v: &str, max: usize) -> String {
    v.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

impl Board {
    pub fn sanitized(mut self) -> Self {
        self.rows = self.rows.clamp(1, MAX_SIDE);
        self.cols = self.cols.clamp(1, MAX_SIDE);
        let mut cells: Vec<(u8, u8)> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        // Une case hors de la grille affichée est gardée : agrandir la grille la fait réapparaître.
        self.pads.retain(|p| {
            let fresh = p.row < MAX_SIDE && p.col < MAX_SIDE && !cells.contains(&(p.row, p.col));
            cells.push((p.row, p.col));
            fresh
        });
        for p in &mut self.pads {
            p.name = clean(&p.name, 30);
            p.file = clean(&p.file, 80);
            if !(p.color.len() == 7 && p.color.starts_with('#') && p.color[1..].bytes().all(|b| b.is_ascii_hexdigit())) {
                p.color = Pad::default().color;
            }
            if hex_to_hash(&p.sound).is_none() {
                p.sound.clear();
            }
            if p.dest as usize > MAX_PROFILES {
                p.dest = DEST_NONE;
            }
            p.volume = p.volume.min(100);
            p.key = p.key.as_deref().and_then(crate::ptt::normalize_combo).filter(|k| !keys.contains(k));
            keys.extend(p.key.clone());
        }
        self
    }

    pub fn load(config: &Path) -> Self {
        fs::read_to_string(config.join(FILE)).ok().and_then(|t| serde_json::from_str::<Board>(&t).ok()).unwrap_or_default().sanitized()
    }

    pub fn save(&self, config: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Écrit à côté puis renommé : une coupure ne laisse jamais une grille à moitié écrite.
        let tmp = config.join(format!("{FILE}.tmp"));
        fs::create_dir_all(config).and_then(|_| fs::write(&tmp, text)).and_then(|_| fs::rename(&tmp, config.join(FILE))).map_err(|e| format!("Impossible d'enregistrer le soundboard : {e}"))
    }

    pub fn pad(&self, row: u8, col: u8) -> Option<&Pad> {
        self.pads.iter().find(|p| p.row == row && p.col == col)
    }

    /// Touches des cases visibles, sauf celles qui servent déjà ailleurs (parler, chuchoter, couper le micro…).
    pub fn keys(&self, used: &[String]) -> Vec<((u8, u8), String)> {
        self.pads
            .iter()
            .filter(|p| p.row < self.rows && p.col < self.cols && !p.sound.is_empty())
            .filter_map(|p| p.key.clone().filter(|k| !used.contains(k)).map(|k| ((p.row, p.col), k)))
            .collect()
    }

    /// Les profils de chuchotement ont changé : une case suit son profil s'il a changé de place, et demande une nouvelle
    /// destination s'il a été supprimé. Jamais d'envoi à d'autres personnes que prévu. Renvoie `true` si la grille a changé.
    pub fn follow_profiles(&mut self, old: &[WhisperProfileCfg], new: &[WhisperProfileCfg]) -> bool {
        let mut changed = false;
        for p in self.pads.iter_mut().filter(|p| p.dest != 0 && p.dest != DEST_NONE) {
            let i = p.dest as usize - 1;
            let dest = match old.get(i) {
                None => DEST_NONE,
                Some(o) if new.get(i).is_some_and(|n| n.name == o.name) => p.dest,
                Some(o) => match new.iter().position(|n| n.name == o.name) {
                    Some(j) => j as u8 + 1,
                    None if new.len() == old.len() => p.dest, // seulement renommé
                    None => DEST_NONE,
                },
            };
            changed |= dest != p.dest;
            p.dest = dest;
        }
        changed
    }
}

// ====================================================================== fichiers des sons

fn path(config: &Path, id: &str) -> Option<PathBuf> {
    hex_to_hash(id).map(|h| config.join(DIR).join(format!("{}.wav", hash_to_hex(&h))))
}

/// Enregistre un son (48 kHz mono 16 bits) et renvoie son empreinte.
pub fn add_sound(config: &Path, pcm: &[u8]) -> Result<String, String> {
    sounds::pcm_within(pcm, MAX_LONG_SECONDS)?;
    let id = hash_to_hex(&riftcom_protocol::avatar_hash(pcm));
    let path = path(config, &id).ok_or("Son illisible.")?;
    if !path.exists() {
        fs::create_dir_all(config.join(DIR)).and_then(|_| fs::write(path, sounds::wav(pcm))).map_err(|e| format!("Impossible d'enregistrer ce son : {e}"))?;
    }
    Ok(id)
}

fn read_pcm(config: &Path, id: &str) -> Option<Vec<u8>> {
    let wav = fs::read(path(config, id)?).ok()?;
    wav.starts_with(b"RIFF").then(|| wav.get(44..).map(<[u8]>::to_vec))?
}

/// Le son d'une case, volume appliqué.
pub fn samples(config: &Path, pad: &Pad) -> Result<Vec<f32>, String> {
    if pad.sound.is_empty() {
        return Err("Cette case n'a pas encore de son.".into());
    }
    let pcm = read_pcm(config, &pad.sound).ok_or("Le fichier de ce son est introuvable : choisis-le de nouveau.")?;
    Ok(sounds::at_volume(sounds::pcm_within(&pcm, MAX_LONG_SECONDS)?, pad.volume))
}

/// Ce son demande-t-il le droit « Sons longs » ?
pub fn is_long(samples: usize) -> bool {
    samples > MAX_SECONDS * SAMPLE_RATE as usize
}

pub fn seconds(samples: usize) -> f32 {
    samples as f32 / SAMPLE_RATE as f32
}

/// Efface les sons qui ne servent plus à aucune case (au lancement : jamais pendant qu'on règle une case).
pub fn forget_unused(config: &Path, board: &Board) {
    for f in fs::read_dir(config.join(DIR)).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(".wav").is_some_and(|id| hex_to_hash(id).is_some() && !board.pads.iter().any(|p| p.sound == id)) {
            let _ = fs::remove_file(f.path());
        }
    }
}

// ====================================================================== partage

#[derive(Serialize, Deserialize)]
struct SharedPad {
    #[serde(flatten)]
    pad: Pad,
    /// Nom du profil visé : les numéros de profil n'ont de sens que chez celui qui a fait la grille.
    #[serde(default)]
    profile: String,
    /// Le son (48 kHz mono 16 bits, base64).
    #[serde(default)]
    pcm: String,
}

#[derive(Serialize, Deserialize)]
struct SharedBoard {
    riftcom_soundboard: u32,
    rows: u8,
    cols: u8,
    pads: Vec<SharedPad>,
}

/// La grille et ses sons dans un seul texte. Ni serveur, ni personnes, ni touches (comme pour les profils de chuchotement,
/// chacun choisit les siennes) : seulement le nom des profils.
pub fn export(config: &Path, board: &Board, profiles: &[WhisperProfileCfg]) -> Result<String, String> {
    let pads = board
        .pads
        .iter()
        .map(|p| SharedPad {
            pad: Pad { key: None, ..p.clone() },
            profile: (p.dest as usize).checked_sub(1).and_then(|i| profiles.get(i)).map(|w| w.name.clone()).unwrap_or_default(),
            pcm: read_pcm(config, &p.sound).map(|d| crate::b64::encode(&d)).unwrap_or_default(),
        })
        .collect();
    serde_json::to_string(&SharedBoard { riftcom_soundboard: 1, rows: board.rows, cols: board.cols, pads }).map_err(|e| e.to_string())
}

/// Lit une grille partagée et enregistre ses sons. Rien n'est écrit si un seul son est refusé.
pub fn import(config: &Path, text: &str, profiles: &[WhisperProfileCfg]) -> Result<Board, String> {
    const BAD: &str = "Ce fichier n'est pas une grille de soundboard Riftcom.";
    let shared: SharedBoard = serde_json::from_str(text).map_err(|_| BAD)?;
    if shared.riftcom_soundboard != 1 || shared.pads.len() > MAX_SIDE as usize * MAX_SIDE as usize {
        return Err(BAD.into());
    }
    let mut sounds = Vec::new();
    for p in &shared.pads {
        let pcm = crate::b64::decode(&p.pcm).ok_or(BAD)?;
        if !pcm.is_empty() {
            sounds::pcm_within(&pcm, MAX_LONG_SECONDS)?;
        }
        sounds.push(pcm);
    }
    let mut board = Board { rows: shared.rows, cols: shared.cols, pads: Vec::new() };
    for (p, pcm) in shared.pads.into_iter().zip(sounds) {
        let mut pad = p.pad;
        pad.key = None;
        pad.sound = if pcm.is_empty() { String::new() } else { add_sound(config, &pcm)? };
        if pad.dest != 0 {
            pad.dest = profiles.iter().position(|w| !p.profile.is_empty() && w.name.eq_ignore_ascii_case(&p.profile)).map_or(DEST_NONE, |i| i as u8 + 1);
        }
        board.pads.push(pad);
    }
    Ok(board.sanitized())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("riftcom_board_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }
    fn profile(name: &str) -> WhisperProfileCfg {
        WhisperProfileCfg { name: name.into(), ..Default::default() }
    }
    fn pcm(v: i16) -> Vec<u8> {
        [v; 2000].iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn a_board_survives_saving_and_bad_values_are_repaired() {
        let d = dir("save");
        let id = add_sound(&d, &pcm(1000)).unwrap();
        assert_eq!(id, add_sound(&d, &pcm(1000)).unwrap(), "le même son n'est gardé qu'une fois");
        let b = Board {
            rows: 0,
            cols: 40,
            pads: vec![
                Pad { name: " Départ\n ".into(), sound: id.clone(), key: Some("F5+LControl".into()), volume: 900, color: "red".into(), ..Default::default() },
                Pad { name: "même case".into(), ..Default::default() },
                Pad { row: 7, col: 7, key: Some("LControl+F5".into()), sound: "../../secret".into(), dest: 42, ..Default::default() },
                Pad { row: 8, ..Default::default() },
            ],
        }
        .sanitized();
        assert_eq!((b.rows, b.cols, b.pads.len()), (1, 8, 2));
        assert_eq!((b.pads[0].name.as_str(), b.pads[0].volume, b.pads[0].key.as_deref()), ("Départ", 100, Some("LControl+F5")));
        assert_eq!((b.pads[1].sound.as_str(), b.pads[1].dest, &b.pads[1].key), ("", DEST_NONE, &None));
        b.save(&d).unwrap();
        assert_eq!(Board::load(&d), b);
        assert_eq!(samples(&d, &b.pads[0]).unwrap().len(), 2000);
        assert!(samples(&d, &b.pads[1]).is_err());
        assert_eq!(b.keys(&[]).len(), 1);
        assert!(b.keys(&["LControl+F5".into()]).is_empty(), "une touche déjà prise ailleurs ne lance pas de son");
        // Nettoyage : seuls les sons inutilisés disparaissent.
        let other = add_sound(&d, &pcm(5)).unwrap();
        fs::write(d.join(DIR).join("notes.txt"), "à moi").unwrap();
        forget_unused(&d, &b);
        assert!(read_pcm(&d, &id).is_some() && read_pcm(&d, &other).is_none() && d.join(DIR).join("notes.txt").exists());
        assert!(add_sound(&d, &vec![0; MAX_LONG_SECONDS * 96_000 + 2]).unwrap_err().contains("5 minutes") && add_sound(&d, &[]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_pad_follows_its_profile_and_never_switches_to_other_people() {
        let old = [profile("A"), profile("B"), profile("C")];
        let board = |dest| Board { pads: vec![Pad { dest, ..Default::default() }], ..Default::default() };
        let after = |dest, new: &[WhisperProfileCfg]| {
            let mut b = board(dest);
            b.follow_profiles(&old, new);
            b.pads[0].dest
        };
        assert_eq!(after(3, &[profile("A"), profile("C")]), 2, "B supprimé : C a changé de place");
        assert_eq!(after(2, &[profile("A"), profile("C")]), DEST_NONE, "B supprimé");
        assert_eq!(after(2, &[profile("A"), profile("Bis"), profile("C")]), 2, "renommé");
        assert_eq!(after(0, &[]), 0);
        assert_eq!(after(1, &old), 1);
    }

    #[test]
    fn a_shared_board_brings_its_sounds_and_finds_profiles_by_name() {
        let (a, b) = (dir("export"), dir("import"));
        let id = add_sound(&a, &pcm(321)).unwrap();
        let pad = |col, dest| Pad { col, dest, name: format!("p{col}"), sound: id.clone(), key: Some(format!("F{}", col + 1)), ..Default::default() };
        let board = Board { rows: 2, cols: 3, pads: vec![pad(0, 0), pad(1, 1), pad(2, 2), Pad { row: 1, ..Default::default() }] };
        let text = export(&a, &board, &[profile("Stand"), profile("Pilotes")]).unwrap();
        let got = import(&b, &text, &[profile("x"), profile("stand")]).unwrap();
        assert_eq!(got.pads.iter().map(|p| p.dest).collect::<Vec<_>>(), [0, 2, DEST_NONE, 0]);
        assert_eq!((got.rows, got.cols), (2, 3));
        assert!(!text.contains("F2") && got.pads.iter().all(|p| p.key.is_none()), "les touches ne se partagent pas");
        assert_eq!(samples(&b, &got.pads[1]).unwrap(), samples(&a, &board.pads[1]).unwrap());
        for bad in ["", "{}", "[]", r#"{"riftcom_soundboard":9,"rows":1,"cols":1,"pads":[]}"#, r#"{"riftcom_soundboard":1,"rows":1,"cols":1,"pads":[{"pcm":"@@"}]}"#] {
            assert!(import(&b, bad, &[]).is_err(), "{bad}");
        }
        let _ = (fs::remove_dir_all(&a), fs::remove_dir_all(&b));
    }
}
