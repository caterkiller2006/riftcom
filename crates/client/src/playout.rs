//! Lecture : un décodeur + une file d'attente par locuteur, mixés à la volée.
//! Les échantillons sont à 48 kHz mono ; la conversion vers la carte son est faite dans `audio`.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::codec::{Decoder, FRAME};
use crate::echo::Speakers;
use crate::reorder::{Action, Reorder};

/// Tampon de gigue : on attend 60 ms avant de lancer un flux.
pub const PREBUFFER: usize = FRAME * 3;
/// Au-delà de 160 ms en attente, on jette le plus ancien (la latence ne doit pas dériver).
pub const MAX_QUEUE: usize = FRAME * 8;
pub const MAX_STREAMS: usize = 64;
const STREAM_IDLE: Duration = Duration::from_secs(5);
const FLUSH_AFTER: Duration = Duration::from_millis(100);

struct Stream {
    decoder: Decoder,
    reorder: Reorder,
    queue: VecDeque<f32>,
    playing: bool,
    last_rx: Instant,
    received: u32,
    lost: u32,
    /// Annonce prioritaire : jouée même casque coupé, et sans tenir compte des réglages locaux du locuteur.
    forced: bool,
}

/// Clé d'un flux : (session de l'émetteur, chuchoté ?). Un chuchotement a son propre décodeur, distinct de la voix normale
/// du même émetteur. (Les numéros de session sont des u32 aléatoires : aucun bit ne peut servir de drapeau.)
type StreamKey = (u32, bool);

/// Réglages locaux par locuteur (ne concernent que ce que NOUS entendons).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UserPref {
    /// Position du curseur : 1.0 = volume d'origine ; jusqu'à 2.0 (voir `amplitude`).
    pub gain: f32,
    pub muted: bool,
}

impl Default for UserPref {
    fn default() -> Self {
        Self { gain: 1.0, muted: false }
    }
}

/// Le signal est multiplié par ceci. Jusqu'à 100 %, c'est proportionnel ; au-delà, on monte en décibels jusqu'à +10 dB à 200 %,
/// ce que l'oreille perçoit comme « deux fois plus fort » (doubler le signal, +6 dB, s'entend à peine).
fn amplitude(gain: f32) -> f32 {
    if gain <= 1.0 { gain } else { 10f32.powf((gain - 1.0) * BOOST_DB / 20.0) }
}
const BOOST_DB: f32 = 10.0;

/// Limiteur de sortie : quand la somme dépasse le plafond, on baisse le volume un instant au lieu d'écrêter (grésillement).
#[derive(Default)]
struct Limiter {
    /// Crête récente ; monte aussitôt, redescend en ~200 ms.
    envelope: f32,
}

impl Limiter {
    const CEILING: f32 = 0.97;
    const RELEASE_SAMPLES: f32 = 0.2 * crate::codec::SAMPLE_RATE as f32;

    fn process(&mut self, out: &mut [f32]) {
        let decay = (-1.0 / Self::RELEASE_SAMPLES).exp();
        for o in out.iter_mut() {
            self.envelope = o.abs().max(self.envelope * decay);
            if self.envelope > Self::CEILING {
                *o *= Self::CEILING / self.envelope;
            }
        }
    }
}

#[derive(Default)]
pub struct Playout {
    streams: HashMap<StreamKey, Stream>,
    deaf: bool,
    prefs: HashMap<u32, UserPref>,
    /// Volume général de sortie (0.0 à 1.0) ; `None` = plein volume.
    master: Option<f32>,
    limiter: Limiter,
    /// Sons en cours de lecture (échantillons, position) ; le volume général ne s'y applique pas.
    sounds: Vec<(Vec<f32>, usize)>,
    /// Onglet en retrait : volume de la voix des salons (les chuchotements, eux, s'adressent à moi : volume normal). `None` : au premier plan.
    background: Option<f32>,
    /// Son du soundboard que je joue (je l'entends aussi, au volume général).
    board: Option<(std::sync::Arc<Vec<f32>>, usize)>,
    /// Où noter ce que je joue, pour l'anti-écho (et le numéro de cette sortie).
    speakers: Option<(std::sync::Arc<Speakers>, u64)>,
}

impl Playout {
    pub fn new() -> Self {
        Self::default()
    }

    /// Note ici tout ce qui est joué, pour que l'anti-écho le retire du micro.
    pub fn set_speakers(&mut self, speakers: std::sync::Arc<Speakers>) {
        let source = speakers.source();
        self.speakers = Some((speakers, source));
    }

    /// Joue un son (48 kHz mono) par-dessus le reste.
    pub fn play_sound(&mut self, samples: Vec<f32>) {
        self.sounds.push((samples, 0));
    }

    /// Fait entendre ici le son de soundboard en cours ; `None` l'arrête.
    pub fn set_board_sound(&mut self, samples: Option<std::sync::Arc<Vec<f32>>>) {
        self.board = samples.map(|s| (s, 0));
    }

    /// Met cette connexion en retrait (`Some(volume)`, de 0.0 à 1.0) ou au premier plan (`None`).
    pub fn set_background(&mut self, volume: Option<f32>) {
        self.background = volume.map(|v| v.clamp(0.0, 1.0));
    }

    pub fn active_streams(&self) -> usize {
        self.streams.len()
    }

    pub fn set_user_gain(&mut self, session: u32, gain: f32) {
        self.prefs.entry(session).or_default().gain = gain.clamp(0.0, 2.0);
    }

    pub fn set_user_muted(&mut self, session: u32, muted: bool) {
        self.prefs.entry(session).or_default().muted = muted;
    }

    pub fn user_pref(&self, session: u32) -> UserPref {
        self.prefs.get(&session).copied().unwrap_or_default()
    }

    /// Volume général de sortie, de 0.0 à 1.0.
    pub fn set_master(&mut self, gain: f32) {
        self.master = Some(gain.clamp(0.0, 1.0));
    }

    pub fn master(&self) -> f32 {
        self.master.unwrap_or(1.0)
    }

    /// Pourcentage de trames perdues (récentes) pour ce locuteur, si on l'entend.
    pub fn loss_percent(&self, session: u32) -> Option<f32> {
        let s = self.streams.get(&(session, false))?;
        let total = s.received + s.lost;
        (total > 0).then(|| s.lost as f32 * 100.0 / total as f32)
    }

    /// Perte moyenne sur l'ensemble des locuteurs entendus.
    pub fn average_loss_percent(&self) -> f32 {
        let (lost, total) = self.streams.values().fold((0u32, 0u32), |(l, t), s| (l + s.lost, t + s.received + s.lost));
        if total == 0 { 0.0 } else { lost as f32 * 100.0 / total as f32 }
    }

    /// Casque coupé : plus rien n'est joué, et ce qui était en attente est jeté.
    pub fn set_deaf(&mut self, deaf: bool) {
        self.deaf = deaf;
        if deaf {
            self.streams.retain(|_, s| s.forced); // les annonces forcées continuent
        }
    }

    /// Sessions dont un paquet vocal est arrivé il y a moins de `within`.
    pub fn speaking(&self, within: Duration) -> Vec<u32> {
        let mut v: Vec<u32> = self.streams.iter().filter(|(_, s)| s.last_rx.elapsed() < within).map(|(k, _)| k.0).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Locuteurs dont on entend une annonce forcée à l'instant.
    pub fn forced_speakers(&self, within: Duration) -> Vec<u32> {
        self.streams.iter().filter(|(_, s)| s.forced && s.last_rx.elapsed() < within).map(|(k, _)| k.0).collect()
    }

    /// Locuteurs qui nous chuchotent à l'instant ; le booléen dit si c'est une annonce forcée.
    pub fn whisperers(&self, within: Duration) -> Vec<(u32, bool)> {
        let mut v: Vec<(u32, bool)> = self.streams.iter().filter(|(k, s)| k.1 && s.last_rx.elapsed() < within).map(|(k, s)| (k.0, s.forced)).collect();
        v.sort_unstable();
        v
    }

    /// Traite un paquet vocal. Renvoie `true` si un nouveau locuteur vient d'apparaître.
    pub fn on_voice(&mut self, session: u32, seq: u32, payload: &[u8], now: Instant) -> bool {
        if self.deaf {
            return false;
        }
        self.ingest((session, false), false, seq, payload, now)
    }

    /// Voix chuchotée. Casque coupé : ignorée, SAUF si c'est une annonce forcée.
    pub fn on_whisper(&mut self, speaker: u32, seq: u32, forced: bool, payload: &[u8], now: Instant) -> bool {
        if self.deaf && !forced {
            return false;
        }
        self.ingest((speaker, true), forced, seq, payload, now)
    }

    fn ingest(&mut self, key: StreamKey, forced: bool, seq: u32, payload: &[u8], now: Instant) -> bool {
        let mut created = false;
        if !self.streams.contains_key(&key) {
            if self.streams.len() >= MAX_STREAMS {
                return false;
            }
            let Ok(decoder) = Decoder::new() else { return false };
            self.streams.insert(
                key,
                Stream { decoder, reorder: Reorder::default(), queue: VecDeque::new(), playing: false, last_rx: now, received: 0, lost: 0, forced },
            );
            created = true;
        }
        let s = self.streams.get_mut(&key).unwrap();
        s.last_rx = now;
        s.forced = forced;

        let Action::Play { lost } = s.reorder.on_packet(seq, now) else { return created };
        s.received += 1;
        s.lost += lost;
        if s.received + s.lost > 500 {
            s.received /= 2; // fenêtre glissante approximative
            s.lost /= 2;
        }
        let mut pcm = [0f32; FRAME];
        for i in 0..lost {
            // Dernière trame manquante : reconstruite par FEC depuis ce paquet ; les autres : PLC.
            let res = if i + 1 == lost {
                s.decoder.decode(Some(payload), true, &mut pcm)
            } else {
                s.decoder.decode(None, false, &mut pcm)
            };
            if res.is_ok() {
                s.queue.extend(pcm.iter());
            }
        }
        if s.decoder.decode(Some(payload), false, &mut pcm).is_ok() {
            s.queue.extend(pcm.iter());
        }
        if s.queue.len() > MAX_QUEUE {
            let excess = s.queue.len() - MAX_QUEUE;
            s.queue.drain(..excess);
        }
        if !s.playing && s.queue.len() >= PREBUFFER {
            s.playing = true;
        }
        created
    }

    /// Remplit `out` (48 kHz mono) avec la somme des locuteurs en cours de lecture.
    pub fn mix(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let prefs = &self.prefs;
        let room = self.background.unwrap_or(1.0);
        for (session, s) in self.streams.iter_mut() {
            let pref = prefs.get(&session.0).copied().unwrap_or_default();
            // Une annonce forcée ignore la sourdine locale et s'entend au moins à 100 % (le volume général reste celui de l'utilisateur).
            let gain = amplitude(if s.forced { pref.gain.max(1.0) } else if pref.muted { 0.0 } else { pref.gain }) * if session.1 { 1.0 } else { room };
            // Fin de prise de parole : on vide ce qui reste même sous le seuil de pré-tampon.
            if !s.playing && !s.queue.is_empty() && s.last_rx.elapsed() > FLUSH_AFTER {
                s.playing = true;
            }
            if !s.playing {
                continue;
            }
            for o in out.iter_mut() {
                match s.queue.pop_front() {
                    Some(v) => *o += v * gain,
                    None => {
                        s.playing = false; // sous-alimentation : on re-remplit le tampon
                        break;
                    }
                }
            }
        }
        if let Some((samples, pos)) = &mut self.board {
            for (o, v) in out.iter_mut().zip(&samples[*pos..]) {
                *o += v;
            }
            *pos = (*pos + out.len()).min(samples.len());
            if *pos == samples.len() {
                self.board = None;
            }
        }
        let master = self.master.unwrap_or(1.0);
        for o in out.iter_mut() {
            *o *= master;
        }
        self.sounds.retain_mut(|(samples, pos)| {
            for (o, v) in out.iter_mut().zip(&samples[*pos..]) {
                *o += v;
            }
            *pos = (*pos + out.len()).min(samples.len());
            *pos < samples.len()
        });
        self.limiter.process(out);
        if let Some((speakers, source)) = &self.speakers {
            speakers.write(*source, out, Instant::now());
        }
    }

    /// Retire les locuteurs silencieux depuis longtemps.
    pub fn prune(&mut self, now: Instant) {
        self.streams.retain(|_, s| now.saturating_duration_since(s.last_rx) < STREAM_IDLE || !s.queue.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_plays_once_from_start_to_end() {
        let mut p = Playout::new();
        p.set_master(0.0); // le volume général ne coupe pas les sons, qui ont le leur
        p.play_sound(vec![0.25; 700]);
        let mut heard = Vec::new();
        for _ in 0..3 {
            let mut out = [0.0; 480];
            p.mix(&mut out);
            heard.extend(out);
        }
        assert_eq!(heard.iter().filter(|v| **v == 0.25).count(), 700);
        assert!(heard[700..].iter().all(|v| *v == 0.0) && p.sounds.is_empty());
    }
    use crate::codec::{Encoder, MAX_ENCODED};

    fn packets(n: usize) -> Vec<Vec<u8>> {
        let mut enc = Encoder::new().unwrap();
        let mut buf = [0u8; MAX_ENCODED];
        (0..n)
            .map(|k| {
                let mut f = [0f32; FRAME];
                for (i, s) in f.iter_mut().enumerate() {
                    let t = (k * FRAME + i) as f32 / 48_000.0;
                    *s = 0.3 * (2.0 * std::f32::consts::PI * 440.0 * t).sin();
                }
                let n = enc.encode(&f, &mut buf).unwrap();
                buf[..n].to_vec()
            })
            .collect()
    }

    #[test]
    fn a_background_tab_lowers_the_channel_but_not_the_whispers() {
        let pk = packets(5);
        let level = |whisper: bool, background: Option<f32>| {
            let mut p = Playout::new();
            p.set_background(background);
            for (n, d) in pk.iter().enumerate() {
                if whisper { p.on_whisper(7, n as u32, false, d, Instant::now()) } else { p.on_voice(7, n as u32, d, Instant::now()) };
            }
            let mut out = vec![0.0; FRAME * 4];
            p.mix(&mut out);
            out.iter().fold(0f32, |m, v| m.max(v.abs()))
        };
        let full = level(false, None);
        assert!(full > 0.2);
        assert!((level(false, Some(0.5)) - full / 2.0).abs() < 0.01);
        assert_eq!(level(false, Some(0.0)), 0.0);
        assert!((level(true, Some(0.0)) - full).abs() < 0.01);
    }

    #[test]
    fn waits_for_prebuffer_then_plays() {
        let pk = packets(5);
        let t0 = Instant::now();
        let mut p = Playout::new();
        let mut out = vec![0f32; FRAME];
        assert!(p.on_voice(7, 0, &pk[0], t0));
        p.mix(&mut out);
        assert!(out.iter().all(|v| *v == 0.0), "ne doit pas jouer avant le pré-tampon");
        for (i, pkt) in pk.iter().enumerate().take(3).skip(1) {
            assert!(!p.on_voice(7, i as u32, pkt, t0));
        }
        p.mix(&mut out);
        assert!(out.iter().any(|v| v.abs() > 0.1));
    }

    #[test]
    fn two_speakers_are_mixed_and_clamped() {
        let pk = packets(3);
        let t0 = Instant::now();
        let mut p = Playout::new();
        for s in [1u32, 2] {
            for (i, pkt) in pk.iter().enumerate() {
                p.on_voice(s, i as u32, pkt, t0);
            }
        }
        assert_eq!(p.active_streams(), 2);
        let mut out = vec![0f32; FRAME];
        p.mix(&mut out);
        assert!(out.iter().all(|v| v.abs() <= 1.0));
        assert!(out.iter().any(|v| v.abs() > 0.3)); // deux fois ~0.3
    }

    fn fill(p: &mut Playout, session: u32, n: u32) {
        let pk = packets(1);
        for i in 0..n {
            p.on_voice(session, i, &pk[0], Instant::now());
        }
    }

    fn peak(p: &mut Playout) -> f32 {
        let mut out = vec![0f32; FRAME];
        p.mix(&mut out);
        out.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn per_user_gain_mute_and_master_volume() {
        let mut full = Playout::new();
        fill(&mut full, 1, 4);
        let base = peak(&mut full);
        assert!(base > 0.2);

        let mut half = Playout::new();
        half.set_user_gain(1, 0.5);
        fill(&mut half, 1, 4);
        let h = peak(&mut half);
        assert!((h - base * 0.5).abs() < 0.03, "gain 0.5 : {h} vs {base}");

        let mut muted = Playout::new();
        muted.set_user_muted(1, true);
        fill(&mut muted, 1, 4);
        assert_eq!(peak(&mut muted), 0.0);
        assert_eq!(muted.user_pref(1), UserPref { gain: 1.0, muted: true });

        let mut quiet = Playout::new();
        quiet.set_master(0.25);
        fill(&mut quiet, 1, 4);
        assert!((peak(&mut quiet) - base * 0.25).abs() < 0.03);
        assert_eq!(quiet.master(), 0.25);

        // Gain borné à 200 %.
        let mut p = Playout::new();
        p.set_user_gain(7, 9.0);
        assert_eq!(p.user_pref(7).gain, 2.0);
    }

    #[test]
    fn two_hundred_percent_is_ten_decibels_louder_and_forced_announcements_keep_a_boost() {
        let at = |gain: f32, forced: bool| {
            let mut p = Playout::new();
            p.set_user_gain(1, gain);
            p.streams.clear();
            let pk = packets(1);
            for i in 0..4u32 {
                p.on_whisper(1, i, forced, &pk[0], Instant::now());
            }
            let mut out = vec![0f32; FRAME];
            p.mix(&mut out);
            (out.iter().map(|v| v * v).sum::<f32>() / FRAME as f32).sqrt()
        };
        let db = |a: f32, b: f32| 20.0 * (a / b).log10();
        let base = at(1.0, false);
        assert!((db(at(1.5, false), base) - 5.0).abs() < 0.2);
        assert!((db(at(2.0, false), base) - 10.0).abs() < 0.6, "{}", db(at(2.0, false), base));
        assert!((db(at(0.0, true), base)).abs() < 0.1, "annonce forcée : au moins 100 %");
        assert!((db(at(1.5, true), base) - 5.0).abs() < 0.2, "annonce forcée : garde un volume augmenté");
    }

    #[test]
    fn the_limiter_prevents_clipping_without_touching_normal_levels() {
        let sine = |amp: f32| -> Vec<f32> { (0..48_000).map(|i| amp * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 48_000.0).sin()).collect() };
        // Distorsion : ce qui reste une fois retirée la sinusoïde d'origine, sur la dernière demi-seconde.
        let distortion = |v: &[f32]| {
            let r = sine(1.0);
            let (v, r) = (&v[24_000..], &r[24_000..]);
            let k = v.iter().zip(r).map(|(a, b)| a * b).sum::<f32>() / r.iter().map(|b| b * b).sum::<f32>();
            let rest = v.iter().zip(r).map(|(a, b)| (a - k * b).powi(2)).sum::<f32>();
            (rest / v.iter().map(|a| a * a).sum::<f32>()).sqrt()
        };
        let mut calm = sine(0.9);
        Limiter::default().process(&mut calm);
        assert_eq!(calm, sine(0.9), "sous le plafond : aucun changement");
        let mut loud = sine(3.0);
        let mut l = Limiter::default();
        loud.chunks_mut(480).for_each(|c| l.process(c)); // par blocs de 10 ms, comme en vrai
        assert!(loud.iter().all(|v| v.abs() <= Limiter::CEILING + 1e-4));
        let clipped: Vec<f32> = sine(3.0).iter().map(|v| v.clamp(-1.0, 1.0)).collect();
        let (new, old) = (distortion(&loud), distortion(&clipped));
        eprintln!("distorsion : limiteur {:.2} %, écrêtage {:.2} %", new * 100.0, old * 100.0);
        assert!(new < 0.02 && old > 0.15, "{new} / {old}");
        // Après la pointe, le niveau normal revient en moins d'une seconde.
        let mut after = sine(0.5);
        l.process(&mut after);
        assert!(after[43_000..].iter().fold(0f32, |m, v| m.max(v.abs())) > 0.49);
    }

    #[test]
    fn forced_announcements_bypass_deafness_local_mute_and_gain_but_normal_whispers_do_not() {
        let t = Instant::now();
        let pk = packets(1);
        let feed = |p: &mut Playout, forced: bool| {
            for i in 0..4u32 {
                p.on_whisper(7, i, forced, &pk[0], t);
            }
        };
        // Casque coupé + locuteur coupé chez nous + volume à 0 : l'annonce forcée passe quand même.
        let mut p = Playout::new();
        p.set_user_muted(7, true);
        p.set_user_gain(7, 0.0);
        p.set_deaf(true);
        feed(&mut p, true);
        assert!(peak(&mut p) > 0.2, "annonce forcée audible");
        assert_eq!(p.forced_speakers(Duration::from_secs(1)), vec![7]);
        assert_eq!(p.speaking(Duration::from_secs(1)), vec![7]);
        // Un chuchotement ordinaire, lui, respecte le casque coupé…
        let mut q = Playout::new();
        q.set_deaf(true);
        feed(&mut q, false);
        assert_eq!(peak(&mut q), 0.0);
        assert!(q.forced_speakers(Duration::from_secs(1)).is_empty());
        // … et la sourdine locale, sans casque coupé.
        let mut r = Playout::new();
        r.set_user_muted(7, true);
        feed(&mut r, false);
        assert_eq!(peak(&mut r), 0.0);
        // Le volume général de l'utilisateur s'applique toujours, même aux annonces forcées.
        let mut m = Playout::new();
        m.set_master(0.0);
        feed(&mut m, true);
        assert_eq!(peak(&mut m), 0.0);
        // Activer le casque coupé efface les flux ordinaires mais garde l'annonce en cours.
        let mut k = Playout::new();
        feed(&mut k, true);
        for i in 0..4u32 {
            k.on_voice(8, i, &pk[0], t);
        }
        assert_eq!(k.active_streams(), 2);
        k.set_deaf(true);
        assert_eq!(k.active_streams(), 1);
    }

    #[test]
    fn session_ids_may_use_any_bit_including_the_top_one() {
        // Les numéros de session sont des u32 aléatoires : la moitié ont le bit 31 levé. Ils doivent rester exacts.
        let t = Instant::now();
        let pk = packets(1);
        let ids = [3_726_700_662u32, 0x8000_0000, u32::MAX, 1, 0];
        let mut p = Playout::new();
        for id in ids {
            p.on_voice(id, 0, &pk[0], t);
            p.on_whisper(id, 0, true, &pk[0], t);
        }
        assert_eq!(p.active_streams(), ids.len() * 2, "aucune collision entre flux");
        let mut want = ids.to_vec();
        want.sort_unstable();
        assert_eq!(p.speaking(Duration::from_secs(1)), want);
        let mut forced = p.forced_speakers(Duration::from_secs(1));
        forced.sort_unstable();
        assert_eq!(forced, want);
        assert!(p.loss_percent(3_726_700_662).is_some());
    }

    #[test]
    fn a_whisper_and_normal_voice_from_the_same_speaker_use_separate_decoders() {
        let t = Instant::now();
        let pk = packets(1);
        let mut p = Playout::new();
        p.on_voice(3, 0, &pk[0], t);
        p.on_whisper(3, 0, false, &pk[0], t);
        assert_eq!(p.active_streams(), 2);
        assert_eq!(p.speaking(Duration::from_secs(1)), vec![3], "un seul locuteur affiché");
        p.on_voice(4, 0, &pk[0], t);
        p.on_whisper(5, 0, true, &pk[0], t);
        assert_eq!(p.whisperers(Duration::from_secs(1)), vec![(3, false), (5, true)], "la voix de salon ne compte pas ; l'annonce forcée est signalée");
    }

    #[test]
    fn loss_statistics() {
        let pk = packets(1);
        let t0 = Instant::now();
        let mut p = Playout::new();
        assert_eq!(p.loss_percent(1), None);
        p.on_voice(1, 0, &pk[0], t0);
        p.on_voice(1, 1, &pk[0], t0);
        p.on_voice(1, 4, &pk[0], t0); // 2 et 3 perdus
        p.on_voice(1, 5, &pk[0], t0);
        let l = p.loss_percent(1).unwrap();
        assert!((l - 33.3).abs() < 0.5, "perte {l}");
        assert!((p.average_loss_percent() - l).abs() < 0.01);
    }

    #[test]
    fn queue_is_bounded_and_idle_streams_pruned() {
        let pk = packets(1);
        let t0 = Instant::now();
        let mut p = Playout::new();
        for i in 0..100u32 {
            p.on_voice(1, i, &pk[0], t0);
        }
        assert!(p.streams[&(1, false)].queue.len() <= MAX_QUEUE);
        let mut sink = vec![0f32; FRAME * 20];
        p.mix(&mut sink); // vide la file
        p.prune(t0 + Duration::from_secs(10));
        assert_eq!(p.active_streams(), 0);
    }

    #[test]
    fn late_packets_are_dropped() {
        let pk = packets(3);
        let t0 = Instant::now();
        let mut p = Playout::new();
        p.on_voice(1, 5, &pk[0], t0);
        p.on_voice(1, 6, &pk[1], t0);
        let before = p.streams[&(1, false)].queue.len();
        p.on_voice(1, 4, &pk[2], t0);
        assert_eq!(p.streams[&(1, false)].queue.len(), before);
    }
}
