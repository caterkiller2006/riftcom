//! Enveloppe sûre autour d'Opus (implémentation Rust pure `unsafe-libopus`).
//! Format fixe : 48 kHz, mono, trames de 20 ms.

use unsafe_libopus::{
    opus_decode_float, opus_decoder_create, opus_decoder_destroy, opus_encode_float,
    opus_encoder_create, opus_encoder_destroy, OpusDecoder, OpusEncoder, OPUS_APPLICATION_AUDIO, OPUS_APPLICATION_VOIP,
    OPUS_OK, OPUS_SET_BITRATE_REQUEST, OPUS_SET_COMPLEXITY_REQUEST,
    OPUS_SET_INBAND_FEC_REQUEST, OPUS_SET_PACKET_LOSS_PERC_REQUEST,
};

pub const SAMPLE_RATE: u32 = 48_000;
/// 20 ms à 48 kHz.
pub const FRAME: usize = 960;
/// Taille maximale d'une trame Opus que nous produisons.
pub const MAX_ENCODED: usize = 1000;

pub struct Encoder(*mut OpusEncoder);
// Le pointeur n'est utilisé que par un seul thread à la fois (accès via &mut self).
unsafe impl Send for Encoder {}

impl Encoder {
    /// Réglé pour la voix.
    pub fn new() -> Result<Self, String> {
        Self::with_application(OPUS_APPLICATION_VOIP)
    }

    /// Réglé pour la musique et les bruitages (soundboard) ; se décode comme la voix.
    pub fn new_audio() -> Result<Self, String> {
        Self::with_application(OPUS_APPLICATION_AUDIO)
    }

    fn with_application(application: i32) -> Result<Self, String> {
        unsafe {
            let mut err = 0i32;
            let p = opus_encoder_create(SAMPLE_RATE as i32, 1, application, &mut err);
            if p.is_null() || err != OPUS_OK {
                return Err(format!("opus_encoder_create a échoué ({err})"));
            }
            unsafe_libopus::opus_encoder_ctl!(p, OPUS_SET_BITRATE_REQUEST, 32_000);
            unsafe_libopus::opus_encoder_ctl!(p, OPUS_SET_COMPLEXITY_REQUEST, 6);
            // FEC : permet de reconstruire une trame perdue depuis la suivante.
            unsafe_libopus::opus_encoder_ctl!(p, OPUS_SET_INBAND_FEC_REQUEST, 1);
            unsafe_libopus::opus_encoder_ctl!(p, OPUS_SET_PACKET_LOSS_PERC_REQUEST, 10);
            Ok(Encoder(p))
        }
    }

    /// Change le débit cible (en bits/s) à la volée.
    pub fn set_bitrate(&mut self, bps: u32) {
        unsafe {
            unsafe_libopus::opus_encoder_ctl!(self.0, OPUS_SET_BITRATE_REQUEST, bps.clamp(6_000, 510_000) as i32);
        }
    }

    /// Encode exactement `FRAME` échantillons ; renvoie la taille écrite dans `out`.
    pub fn encode(&mut self, pcm: &[f32], out: &mut [u8]) -> Result<usize, String> {
        assert_eq!(pcm.len(), FRAME);
        let n = unsafe {
            opus_encode_float(self.0, pcm.as_ptr(), FRAME as i32, out.as_mut_ptr(), out.len() as i32)
        };
        if n < 0 { Err(format!("opus_encode_float a échoué ({n})")) } else { Ok(n as usize) }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { opus_encoder_destroy(self.0) }
    }
}

pub struct Decoder(*mut OpusDecoder);
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let mut err = 0i32;
            let p = opus_decoder_create(SAMPLE_RATE as i32, 1, &mut err);
            if p.is_null() || err != OPUS_OK {
                return Err(format!("opus_decoder_create a échoué ({err})"));
            }
            Ok(Decoder(p))
        }
    }

    /// Décode une trame. `data = None` : masquage de perte (PLC).
    /// `fec = true` : récupère la trame *précédente* depuis les données FEC de `data`.
    pub fn decode(&mut self, data: Option<&[u8]>, fec: bool, out: &mut [f32; FRAME]) -> Result<(), String> {
        let (ptr, len) = match data {
            Some(d) => (d.as_ptr(), d.len() as i32),
            None => (std::ptr::null(), 0),
        };
        let n = unsafe { opus_decode_float(self.0, ptr, len, out.as_mut_ptr(), FRAME as i32, fec as i32) };
        if n < 0 { Err(format!("opus_decode_float a échoué ({n})")) } else { Ok(()) }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { opus_decoder_destroy(self.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frame_idx: usize) -> [f32; FRAME] {
        let mut f = [0f32; FRAME];
        for (i, s) in f.iter_mut().enumerate() {
            let t = (frame_idx * FRAME + i) as f32 / SAMPLE_RATE as f32;
            *s = 0.3 * (2.0 * std::f32::consts::PI * 440.0 * t).sin();
        }
        f
    }

    fn energy(f: &[f32]) -> f32 {
        (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt()
    }

    #[test]
    fn roundtrip_keeps_a_tone() {
        let mut enc = Encoder::new().unwrap();
        let mut dec = Decoder::new().unwrap();
        let mut buf = [0u8; MAX_ENCODED];
        let mut out = [0f32; FRAME];
        let mut last = 0.0;
        for i in 0..10 {
            let n = enc.encode(&sine(i), &mut buf).unwrap();
            assert!(n > 0 && n < 400, "taille inattendue {n}");
            dec.decode(Some(&buf[..n]), false, &mut out).unwrap();
            last = energy(&out);
        }
        // Le RMS d'un sinus d'amplitude 0.3 vaut ~0.21.
        assert!((last - 0.21).abs() < 0.05, "énergie décodée {last}");
    }

    #[test]
    fn plc_and_fec_do_not_fail() {
        let mut enc = Encoder::new().unwrap();
        let mut dec = Decoder::new().unwrap();
        let mut buf = [0u8; MAX_ENCODED];
        let mut out = [0f32; FRAME];
        for i in 0..5 {
            let n = enc.encode(&sine(i), &mut buf).unwrap();
            if i != 3 {
                dec.decode(Some(&buf[..n]), false, &mut out).unwrap();
            }
        }
        dec.decode(None, false, &mut out).unwrap(); // PLC
        let n = enc.encode(&sine(5), &mut buf).unwrap();
        dec.decode(Some(&buf[..n]), true, &mut out).unwrap(); // FEC
    }
}
