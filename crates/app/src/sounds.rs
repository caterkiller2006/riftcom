//! Sons d'événements : arrivée dans un salon, départ, déconnexion, message privé.
//!
//! - Les sons fournis sont **calculés** ici (aucun fichier à livrer) ; l'utilisateur peut remplacer chacun par le sien.
//! - `Gate` décide quand jouer : cinquante personnes déplacées d'un coup ne donnent qu'un seul son.
//! - `Player` ouvre sa propre lecture sur la sortie choisie, pour qu'on entende aussi la déconnexion (l'audio de la
//!   session est alors déjà fermé) et le bouton « Écouter » sans être connecté.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use riftcom_client::audio;
use riftcom_client::codec::SAMPLE_RATE;
use riftcom_client::echo::Speakers;
use riftcom_client::playout::Playout;
use serde::{Deserialize, Serialize};

/// Durée maximale d'un son personnel.
pub const MAX_CUSTOM_SECONDS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    /// J'arrive dans un salon.
    Enter,
    /// Quelqu'un arrive dans mon salon.
    Join,
    /// Quelqu'un quitte mon salon.
    Leave,
    /// Je suis déconnecté du serveur.
    Disconnect,
    /// Message privé reçu.
    Private,
}

impl SoundKind {
    pub fn name(self) -> &'static str {
        match self {
            SoundKind::Enter => "enter",
            SoundKind::Join => "join",
            SoundKind::Leave => "leave",
            SoundKind::Disconnect => "disconnect",
            SoundKind::Private => "private",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Enter, Self::Join, Self::Leave, Self::Disconnect, Self::Private].into_iter().find(|k| k.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Petites cloches.
    #[default]
    Soft,
    Discreet,
    Radio,
    Retro,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EventSound {
    pub on: bool,
    /// Nom du fichier choisi par l'utilisateur, pour l'affichage (le son lui-même est dans `sounds/`) ; vide : son du style.
    pub file: String,
}

impl Default for EventSound {
    fn default() -> Self {
        Self { on: true, file: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    #[serde(deserialize_with = "style_or_default")]
    pub style: Style,
    /// 0 à 100, indépendant du volume général.
    pub volume: u32,
    pub enter: EventSound,
    pub join: EventSound,
    pub leave: EventSound,
    pub disconnect: EventSound,
    pub private: EventSound,
}

/// Un style inconnu (réglages d'une version plus récente) ne doit pas faire perdre tous les réglages.
fn style_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Style, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

impl Default for SoundSettings {
    fn default() -> Self {
        let on = EventSound::default;
        Self { style: Style::Soft, volume: 60, enter: on(), join: on(), leave: on(), disconnect: on(), private: EventSound { on: false, ..on() } }
    }
}

impl SoundSettings {
    pub fn event(&self, kind: SoundKind) -> &EventSound {
        match kind {
            SoundKind::Enter => &self.enter,
            SoundKind::Join => &self.join,
            SoundKind::Leave => &self.leave,
            SoundKind::Disconnect => &self.disconnect,
            SoundKind::Private => &self.private,
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.volume = self.volume.min(100);
        for e in [&mut self.enter, &mut self.join, &mut self.leave, &mut self.disconnect, &mut self.private] {
            e.file = e.file.chars().filter(|c| !c.is_control()).take(80).collect();
        }
        self
    }
}

// ====================================================================== quand jouer

/// On attend ce court instant avant de jouer : une vague de déplacements arrive en plusieurs messages.
const GATHER: Duration = Duration::from_millis(150);
/// Silence nécessaire après une vague avant qu'un nouveau son d'arrivée ou de départ soit joué.
const QUIET: Duration = Duration::from_millis(1500);
/// Mes propres changements de salon : juste de quoi ne pas doubler le son (connexion puis retour au salon d'avant).
const ENTER_GAP: Duration = Duration::from_millis(600);

#[derive(Debug, Default)]
pub struct Gate {
    pending: Option<(SoundKind, Instant)>,
    last_crowd: Option<Instant>,
    last_enter: Option<Instant>,
    last_private: Option<Instant>,
}

impl Gate {
    pub fn event(&mut self, kind: SoundKind, now: Instant) {
        let within = |t: Option<Instant>, d: Duration| t.is_some_and(|t| now.saturating_duration_since(t) < d);
        let blocked = match kind {
            SoundKind::Join | SoundKind::Leave => {
                let b = within(self.last_crowd, QUIET);
                self.last_crowd = Some(now); // la vague continue : le délai repart
                b && self.pending.is_none()
            }
            SoundKind::Enter => {
                let b = within(self.last_enter, ENTER_GAP);
                self.last_enter = Some(now);
                self.last_crowd = Some(now);
                b && self.pending.is_none()
            }
            SoundKind::Private => {
                let b = within(self.last_private, QUIET);
                self.last_private = Some(now);
                b
            }
            SoundKind::Disconnect => false,
        };
        if blocked {
            return;
        }
        // Plusieurs événements ensemble : un seul son, le plus parlant pour moi.
        let rank = |k: SoundKind| match k {
            SoundKind::Disconnect => 4,
            SoundKind::Enter => 3,
            SoundKind::Private => 2,
            SoundKind::Join => 1,
            SoundKind::Leave => 0,
        };
        self.pending = Some(match self.pending {
            Some((k, t)) => (if rank(kind) > rank(k) { kind } else { k }, t),
            None => (kind, now),
        });
    }

    /// Le son à jouer maintenant, s'il y en a un.
    pub fn due(&mut self, now: Instant) -> Option<SoundKind> {
        let (kind, since) = self.pending?;
        (now.saturating_duration_since(since) >= GATHER).then(|| {
            self.pending = None;
            kind
        })
    }
}

// ====================================================================== fabrication des sons

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Triangle,
    Square,
}

struct Synth(Vec<f32>);

impl Synth {
    fn span(&mut self, t: f32, d: f32) -> (usize, usize) {
        let (a, n) = ((t * SAMPLE_RATE as f32) as usize, (d * SAMPLE_RATE as f32) as usize);
        if self.0.len() < a + n {
            self.0.resize(a + n, 0.0);
        }
        (a, n)
    }

    /// Une note de fréquence `f` à l'instant `t`, pendant `d` secondes ; `to` : la hauteur glisse jusque-là.
    fn note(&mut self, f: f32, t: f32, d: f32, wave: Wave, g: f32, to: f32) {
        let (a, n) = self.span(t, d);
        let attack = 0.008 * SAMPLE_RATE as f32;
        let mut phase = 0.0f32;
        for i in 0..n {
            let x = i as f32 / n as f32;
            let freq = f * (to / f).powf(x);
            // Somme d'harmoniques sous la limite audible du numérique : pas de sifflement parasite (repliement).
            let odd = |amp: fn(f32) -> f32| (0..12).map(|k| (2 * k + 1) as f32).filter(|h| h * freq < 20_000.0).map(|h| amp(h) * (phase * h).sin()).sum::<f32>();
            let v = match wave {
                Wave::Sine => phase.sin(),
                Wave::Triangle => odd(|h| if (h as u32 / 2) % 2 == 0 { 0.81 / (h * h) } else { -0.81 / (h * h) }),
                Wave::Square => odd(|h| 1.27 / h),
            };
            let i = i as f32;
            let env = if i < attack { 1e-4 * (g / 1e-4).powf(i / attack) } else { g * (1e-4 / g).powf((i - attack) / (n as f32 - attack)) };
            self.0[a + i as usize] += v * env;
            phase = (phase + TAU * freq / SAMPLE_RATE as f32) % TAU;
        }
    }

    /// Souffle de radio : bruit filtré autour de 1 900 Hz.
    fn hiss(&mut self, t: f32, d: f32, g: f32) {
        let (a, n) = self.span(t, d);
        let w = TAU * 1900.0 / SAMPLE_RATE as f32;
        let alpha = w.sin() / 1.6;
        let (b0, a0, a1, a2) = (alpha, 1.0 + alpha, -2.0 * w.cos(), 1.0 - alpha);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut seed = 0x2545_F491u32;
        for i in 0..n {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let x = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let y = (b0 * (x - x2) - a1 * y1 - a2 * y2) / a0;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            self.0[a + i] += y * g * (1e-4 / g).powf(i as f32 / n as f32);
        }
    }

    fn bell(&mut self, f: f32, t: f32) {
        self.note(f, t, 0.55, Wave::Sine, 0.4, f);
        self.note(f * 2.0, t, 0.3, Wave::Sine, 0.1, f * 2.0);
        self.note(f * 3.0, t, 0.15, Wave::Sine, 0.04, f * 3.0);
    }
}

/// Le son fourni pour cet événement (48 kHz mono, volume non appliqué).
pub fn render(style: Style, kind: SoundKind) -> Vec<f32> {
    let mut s = Synth(Vec::new());
    let k = kind;
    match style {
        Style::Soft => {
            let notes: &[(f32, f32)] = match k {
                SoundKind::Enter => &[(523.0, 0.0), (659.0, 0.11), (784.0, 0.22)],
                SoundKind::Join => &[(659.0, 0.0), (880.0, 0.12)],
                SoundKind::Leave => &[(880.0, 0.0), (659.0, 0.12)],
                SoundKind::Disconnect => &[(784.0, 0.0), (659.0, 0.13), (440.0, 0.26)],
                SoundKind::Private => &[(1047.0, 0.0), (1319.0, 0.09)],
            };
            notes.iter().for_each(|&(f, t)| s.bell(f, t));
        }
        Style::Discreet => {
            let notes: &[(f32, f32)] = match k {
                SoundKind::Enter => &[(500.0, 0.0), (750.0, 0.09)],
                SoundKind::Join => &[(720.0, 0.0)],
                SoundKind::Leave => &[(400.0, 0.0)],
                SoundKind::Disconnect => &[(500.0, 0.0), (320.0, 0.1)],
                SoundKind::Private => &[(950.0, 0.0), (950.0, 0.08)],
            };
            notes.iter().for_each(|&(f, t)| s.note(f, t, 0.09, Wave::Sine, 0.5, f * 0.7));
        }
        Style::Radio => {
            let (hiss, beeps): (&[(f32, f32, f32)], &[(f32, f32, f32)]) = match k {
                SoundKind::Enter => (&[(0.0, 0.09, 0.5)], &[(1000.0, 0.1, 0.12), (1400.0, 0.23, 0.14)]),
                SoundKind::Join => (&[(0.0, 0.06, 0.45)], &[(1300.0, 0.07, 0.1)]),
                SoundKind::Leave => (&[(0.1, 0.12, 0.45)], &[(900.0, 0.0, 0.1)]),
                SoundKind::Disconnect => (&[(0.3, 0.22, 0.5)], &[(1000.0, 0.0, 0.12), (700.0, 0.14, 0.16)]),
                SoundKind::Private => (&[], &[(1600.0, 0.0, 0.06), (1600.0, 0.1, 0.06), (1600.0, 0.2, 0.06)]),
            };
            hiss.iter().for_each(|&(t, d, g)| s.hiss(t, d, g));
            beeps.iter().for_each(|&(f, t, d)| s.note(f, t, d, Wave::Triangle, 0.35, f));
        }
        Style::Retro => {
            let notes: &[(f32, f32, f32)] = match k {
                SoundKind::Enter => &[(392.0, 0.0, 0.08), (523.0, 0.08, 0.08), (659.0, 0.16, 0.08), (784.0, 0.24, 0.14)],
                SoundKind::Join => &[(523.0, 0.0, 0.08), (784.0, 0.08, 0.12)],
                SoundKind::Leave => &[(784.0, 0.0, 0.08), (523.0, 0.08, 0.12)],
                SoundKind::Disconnect => &[(659.0, 0.0, 0.08), (523.0, 0.09, 0.08), (392.0, 0.18, 0.08), (262.0, 0.27, 0.2)],
                SoundKind::Private => &[(988.0, 0.0, 0.07), (1319.0, 0.07, 0.2)],
            };
            notes.iter().for_each(|&(f, t, d)| s.note(f, t, d, Wave::Square, 0.13, f));
        }
    }
    s.0
}

/// Applique le volume du réglage (0 à 100).
pub fn at_volume(mut samples: Vec<f32>, volume: u32) -> Vec<f32> {
    let g = (volume.min(100) as f32 / 100.0).powf(1.5);
    samples.iter_mut().for_each(|s| *s *= g);
    samples
}

// ====================================================================== sons personnels

fn custom_path(config: &Path, kind: SoundKind) -> PathBuf {
    config.join("sounds").join(format!("{}.wav", kind.name()))
}

/// Échantillons envoyés par l'interface : 48 kHz mono, 16 bits petit-boutistes.
pub fn pcm_from_bytes(data: &[u8]) -> Result<Vec<f32>, String> {
    pcm_within(data, MAX_CUSTOM_SECONDS)
}

/// Même chose, avec une autre durée maximale.
pub fn pcm_within(data: &[u8], max_seconds: usize) -> Result<Vec<f32>, String> {
    if data.is_empty() || data.len() % 2 != 0 {
        return Err("Ce fichier ne contient pas de son lisible.".into());
    }
    if data.len() > max_seconds * SAMPLE_RATE as usize * 2 {
        return Err(match max_seconds {
            0..60 => format!("Ce son est trop long ({max_seconds} secondes au plus)."),
            _ => format!("Ce son est trop long ({} minutes au plus).", max_seconds / 60),
        });
    }
    Ok(data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
}

/// Fichier WAV (en-tête de 44 octets) pour ces échantillons.
pub fn wav(pcm: &[u8]) -> Vec<u8> {
    let n = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + n).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend_from_slice(&n.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

pub fn save_custom(config: &Path, kind: SoundKind, pcm: &[u8]) -> Result<(), String> {
    pcm_from_bytes(pcm)?;
    let (path, wav) = (custom_path(config, kind), wav(pcm));
    fs::create_dir_all(config.join("sounds")).and_then(|_| fs::write(path, wav)).map_err(|e| format!("Impossible d'enregistrer ce son : {e}"))
}

fn load_custom(config: &Path, kind: SoundKind) -> Option<Vec<f32>> {
    let wav = fs::read(custom_path(config, kind)).ok()?;
    wav.starts_with(b"RIFF").then(|| pcm_from_bytes(wav.get(44..)?).ok())?
}

/// Le son à jouer pour cet événement : celui de l'utilisateur s'il en a choisi un (et qu'il est lisible), sinon celui du style.
pub fn samples_for(config: &Path, s: &SoundSettings, kind: SoundKind) -> Vec<f32> {
    let custom = if s.event(kind).file.is_empty() { None } else { load_custom(config, kind) };
    at_volume(custom.unwrap_or_else(|| render(s.style, kind)), s.volume)
}

// ====================================================================== lecture

/// La sortie reste ouverte ce temps après le dernier son, pour ne pas la rouvrir à chaque fois.
const KEEP_OPEN: Duration = Duration::from_secs(MAX_CUSTOM_SECONDS as u64 + 1);

struct Play {
    samples: Vec<f32>,
    device: Option<String>,
}

/// Joue les sons depuis son propre fil : ouvrir une sortie audio peut prendre un instant, le reste ne doit pas attendre.
pub struct Player {
    tx: OnceLock<Sender<Play>>,
    /// Ces sons aussi sont notés pour l'anti-écho.
    speakers: Arc<Speakers>,
}

impl Player {
    pub fn new(speakers: Arc<Speakers>) -> Self {
        Self { tx: OnceLock::new(), speakers }
    }

    pub fn play(&self, samples: Vec<f32>, device: Option<String>) {
        let tx = self.tx.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Play>();
            let speakers = self.speakers.clone();
            let _ = thread::Builder::new().name("riftcom-sons".into()).spawn(move || {
                let mut open: Option<(Option<String>, Arc<Mutex<Playout>>, cpal::Stream)> = None;
                loop {
                    let play = match rx.recv_timeout(if open.is_some() { KEEP_OPEN } else { Duration::from_secs(3600) }) {
                        Ok(p) => p,
                        Err(RecvTimeoutError::Timeout) => {
                            open = None;
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    };
                    if open.as_ref().is_none_or(|(d, ..)| *d != play.device) {
                        open = None; // fermer l'ancienne avant d'ouvrir la nouvelle
                        let playout = Arc::new(Mutex::new(Playout::new()));
                        playout.lock().unwrap_or_else(|e| e.into_inner()).set_speakers(speakers.clone());
                        let stream = audio::pick_output(play.device.as_deref())
                            .and_then(|d| audio::start_playback(&d, &audio::output_config(&d)?, playout.clone()));
                        match stream {
                            Ok(s) => open = Some((play.device, playout, s)),
                            Err(e) => {
                                eprintln!("[audio] son d'événement impossible : {e}");
                                continue;
                            }
                        }
                    }
                    if let Some((_, playout, _)) = &open {
                        playout.lock().unwrap_or_else(|e| e.into_inner()).play_sound(play.samples);
                    }
                }
            });
            tx
        });
        let _ = tx.send(Play { samples, device });
    }
}

/// Nombre de sons joués par événement (sert aux essais automatiques, sans carte son).
pub type Played = Mutex<HashMap<SoundKind, u32>>;

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [SoundKind; 5] = [SoundKind::Enter, SoundKind::Join, SoundKind::Leave, SoundKind::Disconnect, SoundKind::Private];

    /// Fait vivre `Gate` milliseconde par milliseconde et renvoie les sons joués.
    fn run(events: &[(u64, SoundKind)]) -> Vec<SoundKind> {
        let (mut g, t0, mut out) = (Gate::default(), Instant::now(), Vec::new());
        for ms in 0..12_000u64 {
            let now = t0 + Duration::from_millis(ms);
            events.iter().filter(|(t, _)| *t == ms).for_each(|(_, k)| g.event(*k, now));
            out.extend(g.due(now));
        }
        out
    }

    #[test]
    fn a_crowd_makes_a_single_sound() {
        use SoundKind::*;
        let crowd: Vec<_> = (0..50).map(|i| (i * 40, Join)).collect(); // 50 personnes en 2 secondes
        assert_eq!(run(&crowd), [Join]);
        let mut with_me: Vec<_> = (0..50).map(|i| (i * 3, Leave)).collect(); // tout mon salon est déplacé, moi compris
        with_me.push((100, Enter));
        with_me.extend((0..50).map(|i| (160 + i * 20, Join)));
        assert_eq!(run(&with_me), [Enter]);
        assert_eq!(run(&[(0, Join), (4000, Join), (8000, Leave)]), [Join, Join, Leave], "des arrivées espacées s'entendent toutes");
        assert_eq!(run(&[(0, Enter), (200, Enter)]), [Enter], "connexion puis retour au salon d'avant");
        assert_eq!(run(&[(0, Enter), (900, Enter), (1800, Enter)]), [Enter; 3], "mes changements de salon s'entendent");
        assert_eq!(run(&[(0, Private), (300, Private), (5000, Private)]), [Private, Private]);
        assert_eq!(run(&[(0, Join), (400, Private)]), [Join, Private], "une arrivée ne masque pas un message privé");
    }

    #[test]
    fn every_built_in_sound_is_short_audible_and_never_saturates() {
        for style in [Style::Soft, Style::Discreet, Style::Radio, Style::Retro] {
            for k in KINDS {
                let s = render(style, k);
                let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!((0.05..0.97).contains(&peak), "{style:?} {k:?} : crête {peak}");
                assert!(s.len() < SAMPLE_RATE as usize, "{style:?} {k:?} dure moins d'une seconde");
                assert!(s.last().unwrap().abs() < 0.01, "{style:?} {k:?} finit sans claquement");
            }
        }
        assert!(at_volume(render(Style::Soft, SoundKind::Enter), 0).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_personal_sound_replaces_the_built_in_one_and_a_missing_file_falls_back() {
        let dir = std::env::temp_dir().join(format!("riftcom_sons_{}", std::process::id()));
        let mut s = SoundSettings { volume: 100, ..Default::default() };
        s.join.file = "klaxon.mp3".into();
        assert_eq!(samples_for(&dir, &s, SoundKind::Join), render(Style::Soft, SoundKind::Join), "fichier disparu");
        let pcm: Vec<u8> = [1000i16, -2000, 3000].iter().flat_map(|v| v.to_le_bytes()).collect();
        save_custom(&dir, SoundKind::Join, &pcm).unwrap();
        assert_eq!(samples_for(&dir, &s, SoundKind::Join), pcm_from_bytes(&pcm).unwrap());
        assert_eq!(samples_for(&dir, &s, SoundKind::Leave), render(Style::Soft, SoundKind::Leave));
        assert!(save_custom(&dir, SoundKind::Join, &[]).is_err() && save_custom(&dir, SoundKind::Join, &vec![0; 480_002]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_from_a_newer_version_keep_everything_else() {
        let s: SoundSettings = serde_json::from_str(r#"{"style":"futur","volume":400,"join":{"on":false}}"#).unwrap();
        let s = s.sanitized();
        assert_eq!((s.style, s.volume, s.join.on, s.enter.on, s.private.on), (Style::Soft, 100, false, true, false));
    }
}
