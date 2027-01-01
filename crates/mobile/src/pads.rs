//! Soundboard du téléphone : une liste de sons, chacun avec son nom, sa couleur, son volume et qui l'entend.
//!
//! La liste est dans `soundboard.json`, les sons dans `soundboard/` (PCM 16 bits mono à `RATE`, nommés par leur empreinte).
//! L'envoi se fait par `TxControls::start_sound`, comme sur ordinateur.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use riftcom_client::avatars::{hash_to_hex, hex_to_hash};
use riftcom_client::session::Session;
use riftcom_protocol::{avatar_hash, perm, MAX_WHISPER_SLOTS};
use serde_json::{json, Value};

use crate::whispers::{targets, To, VOICE_SLOTS};
use crate::{lock, RATE};

/// Durée maximale sans le droit « Sons longs », puis avec (mêmes limites que sur ordinateur).
const MAX_SECONDS: usize = 30;
pub const MAX_LONG_SECONDS: usize = 300;
const MAX_PADS: usize = 64;
const FILE: &str = "soundboard.json";
const DIR: &str = "soundboard";
/// Silence devant un son chuchoté : le serveur doit connaître les destinataires avant la première note.
const WHISPER_LEAD: usize = RATE as usize / 10;

fn clean(v: &Value, max: usize) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

/// Rien de ce qui est relu n'est cru sur parole : ces valeurs arrivent ensuite dans la page.
fn sanitize(v: &Value) -> Value {
    let mut ids = Vec::new();
    let pads: Vec<Value> = v["pads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = p["id"].as_u64().filter(|id| *id > 0 && !ids.contains(id))?;
            let sound = clean(&p["sound"], 64);
            hex_to_hash(&sound)?;
            ids.push(id);
            let color = clean(&p["color"], 7);
            let fine = color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit());
            let to = clean(&p["to"], 100);
            let to = if To::parse(&to).is_some() { to } else { String::new() };
            Some(json!({
                "id": id, "name": clean(&p["name"], 30), "color": if fine { &color } else { "#1d4ed8" }, "file": clean(&p["file"], 80),
                "sound": sound, "seconds": p["seconds"].as_f64().unwrap_or(0.0), "volume": p["volume"].as_u64().unwrap_or(80).min(100),
                "cut": p["cut"].as_bool().unwrap_or(true), "to": to, "to_name": clean(&p["to_name"], 100), "server": clean(&p["server"], 100),
            }))
        })
        .take(MAX_PADS)
        .collect();
    json!({"cols": if v["cols"] == 3 { 3 } else { 2 }, "pads": pads})
}

pub fn load(dir: &Path) -> Value {
    sanitize(&fs::read_to_string(dir.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// Enregistre la liste, puis efface les sons qui ne servent plus.
pub fn save(dir: &Path, text: &str) -> Result<(), String> {
    let board = sanitize(&serde_json::from_str(text).map_err(|e| e.to_string())?);
    // Écrit à côté puis renommé : une coupure ne laisse jamais une liste à moitié écrite.
    let tmp = dir.join(format!("{FILE}.tmp"));
    fs::write(&tmp, board.to_string()).and_then(|_| fs::rename(&tmp, dir.join(FILE))).map_err(|e| format!("Impossible d'enregistrer le soundboard : {e}"))?;
    let used: Vec<&str> = board["pads"].as_array().into_iter().flatten().filter_map(|p| p["sound"].as_str()).collect();
    for f in fs::read_dir(dir.join(DIR)).into_iter().flatten().flatten() {
        if f.file_name().to_str().is_some_and(|n| !used.contains(&n)) {
            let _ = fs::remove_file(f.path());
        }
    }
    Ok(())
}

fn path(dir: &Path, sound: &str) -> Option<PathBuf> {
    hex_to_hash(sound).map(|h| dir.join(DIR).join(hash_to_hex(&h)))
}

/// Ajoute le son que le téléphone vient de décoder (PCM 16 bits mono à `rate`) : `(empreinte, durée en secondes)`.
pub fn add(dir: &Path, pcm: &[u8], rate: u32) -> Result<(String, f32), String> {
    if !(4_000..=384_000).contains(&rate) || pcm.len() < 2 {
        return Err("Son illisible.".into());
    }
    if pcm.len() / 2 > MAX_LONG_SECONDS * rate as usize {
        return Err(format!("Ce son est trop long ({} minutes au plus).", MAX_LONG_SECONDS / 60));
    }
    let samples: Vec<f32> = pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32).collect();
    let out: Vec<u8> = resample(&samples, rate).iter().flat_map(|x| (x.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
    let id = hash_to_hex(&avatar_hash(&out));
    let path = path(dir, &id).ok_or("Son illisible.")?;
    fs::create_dir_all(dir.join(DIR)).and_then(|_| fs::write(path, &out)).map_err(|e| format!("Impossible d'enregistrer ce son : {e}"))?;
    Ok((id, (out.len() / 2) as f32 / RATE as f32))
}

/// Conversion vers `RATE` par sinus cardinal fenêtré : la conversion linéaire du micro ternirait la musique.
fn resample(input: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE {
        return input.to_vec();
    }
    const PHASES: usize = 512;
    let step = rate as f64 / RATE as f64;
    let cutoff = (1.0 / step).min(1.0) * 0.95; // vers le bas, ce qui ne tient pas dans la nouvelle fréquence est retiré
    let half = (16.0 / cutoff).ceil() as isize;
    let kernel: Vec<Vec<f32>> = (0..PHASES)
        .map(|p| {
            let frac = p as f64 / PHASES as f64;
            let mut k: Vec<f64> = (1 - half..=half)
                .map(|i| {
                    let x = i as f64 - frac;
                    let a = std::f64::consts::PI * x * cutoff;
                    let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                    sinc * (0.5 + 0.5 * (std::f64::consts::PI * x / (half as f64 + 1.0)).cos())
                })
                .collect();
            let sum: f64 = k.iter().sum();
            k.iter_mut().for_each(|v| *v /= sum);
            k.into_iter().map(|v| v as f32).collect()
        })
        .collect();
    (0..(input.len() as f64 / step) as usize)
        .map(|n| {
            let at = ((n as f64 * step) * PHASES as f64).round() as usize;
            let first = (at / PHASES) as isize + 1 - half;
            kernel[at % PHASES].iter().enumerate().map(|(i, k)| input.get((first + i as isize) as usize).map_or(0.0, |s| s * k)).sum()
        })
        .collect()
}

struct Playing {
    id: u64,
    solo: bool,
    /// Numéro de la liste de destinataires (0 : mon salon).
    slot: u8,
    end: Instant,
    seconds: f32,
    long: bool,
}

/// Le son en cours : un seul à la fois.
#[derive(Default)]
pub struct Board {
    playing: Option<Playing>,
    last: u8,
}

impl Board {
    pub fn play(&mut self, dir: &Path, s: &Session, id: u64, solo: bool) -> Result<(), String> {
        let st = s.snapshot();
        if !st.can(perm::SOUNDBOARD) {
            return Err("Tu n'as pas la permission d'utiliser le soundboard.".into());
        }
        let board = load(dir);
        let pad = board["pads"].as_array().into_iter().flatten().find(|p| p["id"] == id).ok_or("Cette case est vide.")?;
        let name = pad["name"].as_str().unwrap_or("");
        let mut list = Vec::new();
        if !solo {
            if st.silenced.contains(&st.me) {
                return Err("Un administrateur t'a réduit au silence : le son ne serait entendu par personne.".into());
            }
            if s.is_muted() {
                return Err("Ton micro est coupé : rétablis-le pour envoyer un son.".into());
            }
            if let Some(to) = To::parse(pad["to"].as_str().unwrap_or("")) {
                if !st.can(perm::WHISPER) {
                    return Err("Tu n'as pas la permission de chuchoter.".into());
                }
                // Un salon n° 4 ou un rôle « staff » ne désignent pas les mêmes personnes sur un autre serveur.
                if pad["server"] != s.server_fingerprint() || !matches!(to, To::Person(_)) && !to.exists(&st) {
                    return Err(format!("Choisis d'abord qui entend « {name} »."));
                }
                list = targets(&[to], &st);
                if list.is_empty() {
                    return Err(format!("{} n'est pas connecté.", pad["to_name"].as_str().unwrap_or("?")));
                }
            }
        }
        let pcm = path(dir, pad["sound"].as_str().unwrap_or("")).and_then(|p| fs::read(p).ok());
        let pcm = pcm.ok_or("Le fichier de ce son est introuvable : choisis-le de nouveau.")?;
        let long = !solo && pcm.len() / 2 > MAX_SECONDS * RATE as usize;
        if long && !st.can(perm::LONG_SOUNDS) {
            return Err(format!("« {name} » dépasse 30 secondes : ton rôle sur ce serveur n'a pas le droit « Sons longs »."));
        }
        let gain = pad["volume"].as_u64().unwrap_or(80) as f32 / 100.0 / 32768.0;
        let mut samples = vec![0.0; if list.is_empty() { 0 } else { WHISPER_LEAD }];
        samples.extend(pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 * gain));
        let seconds = samples.len() as f32 / RATE as f32;
        let samples = Arc::new(samples);

        self.stop(Some(s));
        let mut slot = 0;
        if !list.is_empty() {
            // Numéros réservés aux sons, pris à tour de rôle : ni la voix ni le son d'avant ne peuvent partir vers cette liste.
            self.last = (self.last + 1) % (MAX_WHISPER_SLOTS - VOICE_SLOTS);
            slot = VOICE_SLOTS + 1 + self.last;
            s.set_whisper(slot, false, list);
        }
        lock(&s.playout()).set_board_sound(Some(samples.clone()));
        if !solo {
            s.tx_controls().start_sound(samples, slot, pad["cut"].as_bool().unwrap_or(true));
        }
        self.playing = Some(Playing { id, solo, slot, end: Instant::now() + Duration::from_secs_f32(seconds), seconds, long });
        Ok(())
    }

    /// `None` : la liaison est tombée, le son est parti avec elle.
    pub fn stop(&mut self, s: Option<&Session>) {
        let (Some(p), Some(s)) = (self.playing.take(), s) else { return };
        s.tx_controls().stop_sound();
        lock(&s.playout()).set_board_sound(None);
        if p.slot != 0 {
            s.set_whisper(p.slot, false, Vec::new());
        }
    }

    /// Fin d'un son : terminé, arrêté par le micro coupé, ou droit retiré entre-temps.
    pub fn watch(&mut self, s: &Session) {
        let Some(p) = &self.playing else { return };
        let (now, st, active) = (Instant::now(), s.snapshot(), s.tx_controls().sound_active());
        // Un son envoyé suit l'horloge du micro : on attend qu'il soit vraiment parti, avec une limite si elle s'est arrêtée.
        let done = now >= p.end && (p.solo || !active || now >= p.end + Duration::from_secs(2));
        let cut = !p.solo && (s.is_muted() || st.silenced.contains(&st.me) || !active && now + Duration::from_millis(500) < p.end);
        if done || cut || !st.can(perm::SOUNDBOARD) || p.long && !st.can(perm::LONG_SOUNDS) {
            self.stop(Some(s));
        }
    }

    pub fn state(&self, s: &Session) -> Value {
        let playing = self.playing.as_ref().map(|p| {
            json!({"id": p.id, "solo": p.solo, "seconds": p.seconds, "left": p.end.saturating_duration_since(Instant::now()).as_secs_f32()})
        });
        json!({"can": s.snapshot().can(perm::SOUNDBOARD), "server": s.server_fingerprint(), "cut": s.tx_controls().mic_cut(), "playing": playing})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f64::consts::PI * f * i as f64 / rate as f64).sin() as f32).collect()
    }

    fn level(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn resampling_keeps_the_music_and_removes_what_does_not_fit() {
        for rate in [22_050, 44_100, 96_000] {
            for f in [440.0, 9_000.0] {
                let out = resample(&tone(f, rate, rate as usize), rate);
                assert!((out.len() as i64 - RATE as i64).abs() < 3);
                let want = tone(f, RATE, out.len());
                let gap: Vec<f32> = out.iter().zip(&want).map(|(a, b)| a - b).collect();
                assert!(level(&gap[2000..40_000]) < 0.01, "{rate} Hz, {f} Hz : {}", level(&gap[2000..40_000]));
            }
        }
        let high = resample(&tone(30_000.0, 96_000, 96_000), 96_000);
        assert!(level(&high[2000..40_000]) < 0.01, "un son inaudible ne devient pas un sifflement");
    }

    #[test]
    fn what_is_read_back_is_checked() {
        let ok = "ab".repeat(avatar_hash(b"x").len());
        let pad = |id: u64, sound: &str| json!({"id": id, "name": "  <b>\n ", "color": "red;x:url(1)", "sound": sound, "volume": 900, "to": "x:1"});
        let b = sanitize(&json!({"cols": 9, "pads": [pad(1, &ok), pad(1, &ok), pad(2, "../../identity.key"), pad(0, &ok)]}));
        assert_eq!((b["cols"].as_u64(), b["pads"].as_array().unwrap().len()), (Some(2), 1));
        let p = &b["pads"][0];
        assert_eq!((&p["name"], &p["color"], &p["volume"], &p["to"], &p["cut"]), (&json!("<b>"), &json!("#1d4ed8"), &json!(100), &json!(""), &json!(true)));
        assert_eq!(sanitize(&Value::Null)["pads"], json!([]));
    }
}
