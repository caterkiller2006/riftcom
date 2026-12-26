//! Rééchantillonneur linéaire en flux continu. Qualité suffisante pour la voix
//! (44,1 <-> 48 kHz) ; remplaçable plus tard par un filtre sinc si besoin.

pub struct LinearResampler {
    step: f64,
    pos: f64,
    last: f32,
}

impl LinearResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self { step: in_rate as f64 / out_rate as f64, pos: 0.0, last: 0.0 }
    }

    pub fn is_identity(&self) -> bool {
        self.step == 1.0
    }

    /// Ajoute à `out` les échantillons rééchantillonnés ; l'état est conservé d'un appel à l'autre.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let n = input.len();
        if n == 0 {
            return;
        }
        // Séquence étendue e = [last, input...] ; `pos` est un indice dans e.
        loop {
            let i = self.pos as usize;
            if i + 1 > n {
                break;
            }
            let frac = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.last } else { input[i - 1] };
            let b = input[i];
            out.push(a + (b - a) * frac);
            self.pos += self.step;
        }
        self.pos -= n as f64;
        self.last = input[n - 1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_a_one_sample_delay() {
        let mut r = LinearResampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.process(&[1.0, 2.0, 3.0], &mut out);
        r.process(&[4.0, 5.0], &mut out);
        assert_eq!(out, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn output_length_follows_the_ratio() {
        for (i, o) in [(44_100u32, 48_000u32), (48_000, 44_100), (16_000, 48_000), (96_000, 48_000)] {
            let mut r = LinearResampler::new(i, o);
            let mut out = Vec::new();
            for _ in 0..100 {
                r.process(&vec![0.0; (i / 100) as usize], &mut out); // 1 s en blocs de 10 ms
            }
            let expected = o as i64;
            assert!((out.len() as i64 - expected).abs() <= 2, "{i}->{o}: {} échantillons", out.len());
        }
    }

    #[test]
    fn sine_stays_a_sine_across_chunk_boundaries() {
        let (fin, fout, f) = (44_100.0f64, 48_000.0f64, 440.0f64);
        let x = |t: f64| (2.0 * std::f64::consts::PI * f * t / fin).sin() as f32;
        let input: Vec<f32> = (0..44_100).map(|k| x(k as f64)).collect();
        let mut r = LinearResampler::new(44_100, 48_000);
        let mut out = Vec::new();
        for chunk in input.chunks(441) {
            r.process(chunk, &mut out);
        }
        let step = fin / fout;
        for (k, v) in out.iter().enumerate().skip(2) {
            // out[k] ~ x(k*step - 1) : un échantillon de retard.
            let expect = x(k as f64 * step - 1.0);
            assert!((v - expect).abs() < 2e-3, "k={k}: {v} vs {expect}");
        }
    }
}
