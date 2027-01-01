//! Anti-écho : retire du micro ce que les haut-parleurs viennent de jouer.
//!
//! [`Speakers`] retient ce que Riftcom joue, tous onglets confondus ; [`Canceller`] s'en sert
//! pour reconnaître ces sons dans le micro et les enlever (AEC3 de WebRTC, porté en Rust par `sonora`).
//! Les sons des autres programmes ne passent pas par ici : ils restent dans le micro.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sonora::config::{EchoCanceller, EchoCanceller3Config, MaxProcessingRate, Pipeline, TransparentModeType};
use sonora::{AudioProcessing, Config, StreamConfig};

use crate::codec::SAMPLE_RATE;

/// L'outil travaille par 10 ms.
const STEP: usize = SAMPLE_RATE as usize / 100;
/// On retient au plus une demi-seconde de ce qui est joué.
const KEEP: usize = SAMPLE_RATE as usize / 2;
/// Une sortie qui n'a rien demandé depuis ce temps est arrêtée : on ne l'attend plus.
const STALE: Duration = Duration::from_millis(200);

/// Ce que jouent les haut-parleurs. Chaque onglet a sa propre sortie : leurs sons sont additionnés au bon instant.
#[derive(Default)]
pub struct Speakers {
    on: AtomicBool,
    next_source: AtomicU64,
    played: Mutex<Played>,
}

#[derive(Default)]
struct Played {
    samples: VecDeque<f32>,
    /// Position du premier échantillon retenu, comptée depuis le début.
    start: u64,
    /// Où en est chaque sortie, et quand elle a joué pour la dernière fois.
    sources: HashMap<u64, (u64, Instant)>,
}

impl Played {
    fn end(&self) -> u64 {
        self.start + self.samples.len() as u64
    }
}

impl Speakers {
    /// Active ou coupe l'anti-écho, pour tous les onglets. Coupé, rien n'est retenu.
    pub fn set_enabled(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
        if !on {
            let mut p = self.lock();
            p.start = p.end();
            p.samples = VecDeque::new();
            p.sources.clear();
        }
    }

    pub fn enabled(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Played> {
        self.played.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Numéro d'une nouvelle sortie.
    pub(crate) fn source(&self) -> u64 {
        self.next_source.fetch_add(1, Ordering::Relaxed)
    }

    /// Cette sortie vient de jouer ces échantillons (48 kHz mono).
    pub(crate) fn write(&self, source: u64, samples: &[f32], now: Instant) {
        if !self.enabled() {
            return;
        }
        let mut p = self.lock();
        let (start, end) = (p.start, p.end());
        let pos = match p.sources.get(&source) {
            Some((pos, last)) if *pos >= start && now.saturating_duration_since(*last) < STALE => *pos,
            // Une sortie qui démarre se cale un peu avant la moins avancée des autres : notée trop tôt, son écho est reconnu ;
            // notée trop tard, il arriverait avant le son attendu et resterait dans le micro.
            _ => {
                let fresh = p.sources.iter().filter(|(id, (_, last))| **id != source && now.saturating_duration_since(*last) < STALE);
                fresh.map(|(_, (pos, _))| pos.saturating_sub(STEP as u64)).min().unwrap_or(end).clamp(start, end)
            }
        };
        let at = (pos - start) as usize;
        let needed = at + samples.len();
        if p.samples.len() < needed {
            p.samples.resize(needed, 0.0);
        }
        p.samples.range_mut(at..needed).zip(samples).for_each(|(o, v)| *o += v);
        p.sources.insert(source, (pos + samples.len() as u64, now));
        let excess = p.samples.len().saturating_sub(KEEP);
        p.samples.drain(..excess);
        p.start += excess as u64;
    }

    /// Ce qui a été joué depuis la dernière lecture, une fois que toutes les sorties en marche y ont contribué.
    fn read(&self, cursor: &mut Option<u64>, now: Instant) -> Vec<f32> {
        let mut p = self.lock();
        p.sources.retain(|_, (_, last)| now.saturating_duration_since(*last) < STALE);
        let ready = p.sources.values().map(|(pos, _)| *pos).min().unwrap_or(p.end()).clamp(p.start, p.end());
        // Première lecture : ce qui a été joué avant ne compte pas.
        let from = cursor.unwrap_or(ready).max(p.start);
        // Une sortie qui démarre peut être un peu en arrière de ce qui a déjà été lu : on ne relit jamais.
        let ready = ready.max(from);
        *cursor = Some(ready);
        p.samples.range((from - p.start) as usize..(ready - p.start) as usize).copied().collect()
    }
}

/// Anti-écho d'un micro.
pub(crate) struct Canceller {
    apm: AudioProcessing,
    cursor: Option<u64>,
    /// Reste de moins de 10 ms, gardé pour la fois suivante.
    pending: Vec<f32>,
}

impl Canceller {
    pub(crate) fn new() -> Self {
        // Réglage d'origine assoupli : il coupait trop la voix quand deux personnes parlent en même temps.
        let mut tuning = EchoCanceller3Config::default();
        tuning.ep_strength.default_len = 0.6;
        tuning.ep_strength.nearend_len = 0.6;
        let s = &mut tuning.suppressor;
        s.dominant_nearend_detection.enr_threshold = 0.5;
        s.dominant_nearend_detection.enr_exit_threshold = 20.0;
        s.dominant_nearend_detection.snr_threshold = 10.0;
        s.dominant_nearend_detection.trigger_threshold = 4;
        s.nearend_tuning.mask_hf.enr_transparent = 1.0;
        s.nearend_tuning.mask_hf.enr_suppress = 1.1;
        s.normal_tuning.mask_lf.enr_transparent = 0.6;
        s.normal_tuning.mask_lf.enr_suppress = 0.8;
        s.normal_tuning.mask_hf.enr_transparent = 0.3;
        s.normal_tuning.mask_hf.enr_suppress = 0.4;
        let config = Config {
            pipeline: Pipeline { maximum_internal_processing_rate: MaxProcessingRate::Rate48kHz, ..Default::default() },
            echo_canceller: Some(EchoCanceller { transparent_mode: TransparentModeType::Hmm, ..Default::default() }),
            ..Default::default()
        };
        let apm = AudioProcessing::builder()
            .config(config)
            .echo_canceller3_config(tuning)
            .capture_config(StreamConfig::new(SAMPLE_RATE, 1))
            .render_config(StreamConfig::new(SAMPLE_RATE, 1))
            .build();
        Self { apm, cursor: None, pending: Vec::new() }
    }

    /// Le micro était coupé : ce qui a été joué pendant ce temps ne servira pas.
    pub(crate) fn skip(&mut self) {
        self.cursor = None;
        self.pending.clear();
    }

    /// Rend la trame du micro (un multiple de 10 ms) sans ce que les haut-parleurs ont joué.
    pub(crate) fn process(&mut self, frame: &[f32], speakers: &Speakers, now: Instant) -> Vec<f32> {
        let mut ignored = [0f32; STEP];
        self.pending.extend(speakers.read(&mut self.cursor, now));
        let whole = self.pending.len() / STEP * STEP;
        for played in self.pending[..whole].chunks_exact(STEP) {
            let _ = self.apm.process_render_f32(&[played], &mut [&mut ignored]);
        }
        self.pending.drain(..whole);
        let mut out = frame.to_vec();
        for (src, dst) in frame.chunks_exact(STEP).zip(out.chunks_exact_mut(STEP)) {
            if self.apm.process_capture_f32(&[src], &mut [&mut *dst]).is_err() {
                dst.copy_from_slice(src);
            }
            dst.iter_mut().for_each(|x| *x = x.clamp(-1.0, 1.0));
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::codec::FRAME;

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    /// Imite une voix : du bruit coloré, par syllabes, avec des silences. Ne dépend d'aucun fichier.
    pub(crate) fn babble(n: usize, mut seed: u32) -> Vec<f32> {
        let mut low = 0f32;
        (0..n)
            .map(|t| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                low += 0.2 * ((seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0 - low);
                let s = t as f32 / SAMPLE_RATE as f32;
                low * 0.6 * (s * 11.0 + seed.wrapping_shr(31) as f32 * 0.01).sin().max(0.0) * if (s * 0.7).fract() < 0.8 { 1.0 } else { 0.0 }
            })
            .collect()
    }

    /// Haut-parleur vers micro : son direct et quelques rebonds, 60 ms plus tard.
    pub(crate) fn room(far: &[f32]) -> Vec<f32> {
        let at = |t: usize, d: usize| if t >= d { far[t - d] } else { 0.0 };
        (0..far.len()).map(|t| 0.25 * at(t, 2880) + 0.1 * at(t, 3391) - 0.07 * at(t, 4217) + 0.04 * at(t, 6007)).collect()
    }

    /// Joue `far` par 10 ms sur une ou plusieurs sorties, et passe le micro dans l'anti-écho.
    fn run(outputs: &[&[f32]], mic: &[f32]) -> Vec<f32> {
        let speakers = Speakers::default();
        speakers.set_enabled(true);
        let ids: Vec<u64> = outputs.iter().map(|_| speakers.source()).collect();
        let (mut c, t0, mut out) = (Canceller::new(), Instant::now(), Vec::new());
        for (k, frame) in mic.chunks_exact(FRAME).enumerate() {
            let now = t0 + Duration::from_millis(20 * k as u64);
            for half in [k * FRAME, k * FRAME + STEP] {
                for (id, far) in ids.iter().zip(outputs) {
                    speakers.write(*id, &far[half..half + STEP], now);
                }
            }
            out.extend(c.process(frame, &speakers, now));
        }
        out
    }

    #[test]
    fn the_sound_of_the_speakers_disappears_from_the_microphone() {
        let far = babble(48_000 * 6, 3);
        let mic = room(&far);
        let out = run(&[&far], &mic);
        let (before, after) = (rms(&mic[48_000 * 3..]), rms(&out[48_000 * 3..]));
        assert!(before > 0.005 && after < before * 0.1, "écho {before} -> {after}");
    }

    #[test]
    fn two_tabs_playing_together_are_both_removed() {
        let (a, b) = (babble(48_000 * 6, 5), babble(48_000 * 6, 91));
        let both: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
        let mic = room(&both);
        let out = run(&[&a, &b], &mic);
        let (before, after) = (rms(&mic[48_000 * 3..]), rms(&out[48_000 * 3..]));
        assert!(after < before * 0.1, "écho {before} -> {after}");
    }

    #[test]
    fn my_voice_is_kept_when_nobody_else_speaks() {
        let voice = babble(48_000 * 4, 17);
        let out = run(&[&vec![0.0; voice.len()]], &voice);
        let (before, after) = (rms(&voice[48_000..]), rms(&out[48_000..]));
        assert!(after > before * 0.7 && after < before * 1.3, "voix {before} -> {after}");
    }

    #[test]
    fn nothing_is_kept_when_off_and_memory_is_bounded_when_on() {
        let (s, now) = (Speakers::default(), Instant::now());
        let id = s.source();
        s.write(id, &[0.5; STEP], now);
        assert!(s.lock().samples.is_empty(), "désactivé par défaut");
        s.set_enabled(true);
        for _ in 0..500 {
            s.write(id, &[0.5; STEP], now);
        }
        assert_eq!(s.lock().samples.len(), KEEP);
        s.set_enabled(false);
        assert!(s.lock().samples.is_empty());
    }

    #[test]
    fn outputs_are_added_at_the_right_moment_and_a_stopped_one_is_not_awaited() {
        let (s, t0) = (Speakers::default(), Instant::now());
        s.set_enabled(true);
        let (a, b, mut cursor) = (s.source(), s.source(), Some(0));
        s.write(a, &[0.1; 480], t0);
        s.write(a, &[0.1; 480], t0);
        s.write(b, &[0.2; 480], t0); // b démarre après a : il est noté avec les dernières 10 ms
        let first = s.read(&mut cursor, t0);
        assert!(first.len() == 960 && (first[0] - 0.1).abs() < 1e-6 && (first[959] - 0.3).abs() < 1e-6);
        // Une troisième, notée un peu en arrière, ne fait rien relire.
        let c = s.source();
        s.write(c, &[0.0; 480], t0);
        assert!(s.read(&mut cursor, t0).is_empty());
        s.write(c, &[0.0; 480], t0);
        s.write(a, &[0.1; 480], t0);
        assert!(s.read(&mut cursor, t0).is_empty(), "on attend b");
        s.write(b, &[0.2; 480], t0);
        let sum = s.read(&mut cursor, t0);
        assert!(sum.len() == 480 && sum.iter().all(|x| (x - 0.3).abs() < 1e-6));
        // b s'arrête : a continue seul.
        let later = t0 + STALE * 2;
        s.write(a, &[0.1; 480], later);
        assert_eq!(s.read(&mut cursor, later).len(), 480);
    }
}
