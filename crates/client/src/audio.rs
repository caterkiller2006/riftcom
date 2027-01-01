//! Entrée/sortie audio via `cpal` (WASAPI sous Windows, ALSA/Pulse sous Linux, CoreAudio sous macOS).
//! Les callbacks convertissent tout en f32 mono à la fréquence de la carte ; le reste du client
//! travaille en 48 kHz mono.

use std::collections::VecDeque;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SampleFormat, SampleRate, SizedSample, Stream, StreamConfig, SupportedStreamConfig};

use crate::codec::SAMPLE_RATE;
use crate::playout::Playout;
use crate::resample::LinearResampler;

pub fn list_devices() {
    let host = cpal::default_host();
    println!("Entrées (micros) :");
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            println!("  - {}", d.name().unwrap_or_else(|_| "?".into()));
        }
    }
    println!("Sorties (haut-parleurs / casque) :");
    if let Ok(devs) = host.output_devices() {
        for d in devs {
            println!("  - {}", d.name().unwrap_or_else(|_| "?".into()));
        }
    }
}

fn find(devices: impl Iterator<Item = Device>, wanted: &str) -> Option<Device> {
    let wanted = wanted.to_lowercase();
    let mut close = None;
    for d in devices {
        let Ok(name) = d.name().map(|n| n.to_lowercase()) else { continue };
        if name == wanted {
            return Some(d); // le nom exact d'abord : sous Linux, « default » est aussi contenu dans « sysdefault:… »
        }
        if close.is_none() && name.contains(&wanted) {
            close = Some(d);
        }
    }
    close
}

/// Faut-il proposer cet appareil dans une liste ? ALSA (Linux) expose chaque carte sous une dizaine de noms techniques : on garde
/// le choix du système, le serveur de son et une entrée par carte. Les noms de Windows ne sont pas concernés.
pub fn is_useful(name: &str) -> bool {
    !cfg!(target_os = "linux") || useful_alsa_name(name)
}

fn useful_alsa_name(name: &str) -> bool {
    matches!(name, "default" | "pipewire" | "pulse") || name.starts_with("sysdefault:") || name.starts_with("hdmi:")
}

pub fn pick_input(name: Option<&str>) -> Result<Device, String> {
    let host = cpal::default_host();
    match name {
        Some(n) => find(host.input_devices().map_err(|e| e.to_string())?, n)
            .ok_or_else(|| format!("aucun micro ne correspond à « {n} » (voir --list)")),
        None => host.default_input_device().ok_or_else(|| "aucun micro par défaut".to_string()),
    }
}

pub fn pick_output(name: Option<&str>) -> Result<Device, String> {
    let host = cpal::default_host();
    match name {
        Some(n) => find(host.output_devices().map_err(|e| e.to_string())?, n)
            .ok_or_else(|| format!("aucune sortie ne correspond à « {n} » (voir --list)")),
        None => host.default_output_device().ok_or_else(|| "aucune sortie par défaut".to_string()),
    }
}

/// Préfère 48 kHz (pas de rééchantillonnage) et le moins de canaux possible ; sinon la config par défaut.
fn choose(
    ranges: Result<Vec<cpal::SupportedStreamConfigRange>, cpal::SupportedStreamConfigsError>,
    default: Result<SupportedStreamConfig, cpal::DefaultStreamConfigError>,
) -> Result<SupportedStreamConfig, String> {
    if let Ok(ranges) = ranges {
        let best = ranges
            .into_iter()
            .filter(|c| c.min_sample_rate().0 <= SAMPLE_RATE && c.max_sample_rate().0 >= SAMPLE_RATE)
            .min_by_key(|c| (c.channels(), c.sample_format() != SampleFormat::F32));
        if let Some(c) = best {
            return Ok(c.with_sample_rate(SampleRate(SAMPLE_RATE)));
        }
    }
    default.map_err(|e| e.to_string())
}

pub fn input_config(d: &Device) -> Result<SupportedStreamConfig, String> {
    choose(d.supported_input_configs().map(|i| i.collect()), d.default_input_config())
}

pub fn output_config(d: &Device) -> Result<SupportedStreamConfig, String> {
    choose(d.supported_output_configs().map(|i| i.collect()), d.default_output_config())
}

fn err_fn(e: cpal::StreamError) {
    eprintln!("[audio] erreur de flux : {e}");
}

/// Démarre la capture ; chaque callback envoie un bloc mono f32 sur `tx`.
pub fn start_capture(device: &Device, cfg: &SupportedStreamConfig, tx: Sender<Vec<f32>>) -> Result<Stream, String> {
    let config: StreamConfig = cfg.config();
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => build_input::<f32>(device, &config, tx),
        SampleFormat::I16 => build_input::<i16>(device, &config, tx),
        SampleFormat::U16 => build_input::<u16>(device, &config, tx),
        SampleFormat::I32 => build_input::<i32>(device, &config, tx),
        f => return Err(format!("format d'échantillon non géré : {f:?}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn build_input<T>(device: &Device, config: &StreamConfig, tx: Sender<Vec<f32>>) -> Result<Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let mono: Vec<f32> = data
                    .chunks(channels)
                    .map(|fr| fr.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32)
                    .collect();
                let _ = tx.send(mono);
            },
            err_fn,
            None,
        )
        .map_err(|e| e.to_string())
}

/// Démarre la lecture : le callback tire le mix du `Playout` et l'adapte à la carte son.
pub fn start_playback(device: &Device, cfg: &SupportedStreamConfig, playout: Arc<Mutex<Playout>>) -> Result<Stream, String> {
    let config: StreamConfig = cfg.config();
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => build_output::<f32>(device, &config, playout),
        SampleFormat::I16 => build_output::<i16>(device, &config, playout),
        SampleFormat::U16 => build_output::<u16>(device, &config, playout),
        SampleFormat::I32 => build_output::<i32>(device, &config, playout),
        f => return Err(format!("format d'échantillon non géré : {f:?}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn build_output<T>(device: &Device, config: &StreamConfig, playout: Arc<Mutex<Playout>>) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut resampler = LinearResampler::new(SAMPLE_RATE, config.sample_rate.0);
    let mut ready: VecDeque<f32> = VecDeque::new();
    let mut chunk = vec![0f32; 480]; // 10 ms
    let mut converted: Vec<f32> = Vec::new();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let frames = data.len() / channels;
                while ready.len() < frames {
                    playout.lock().unwrap_or_else(|e| e.into_inner()).mix(&mut chunk);
                    if resampler.is_identity() {
                        ready.extend(chunk.iter());
                    } else {
                        converted.clear();
                        resampler.process(&chunk, &mut converted);
                        ready.extend(converted.iter());
                    }
                }
                for fr in data.chunks_mut(channels) {
                    let v = T::from_sample(ready.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0));
                    for s in fr.iter_mut() {
                        *s = v;
                    }
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::useful_alsa_name;

    #[test]
    fn alsa_technical_names_are_left_out_of_the_list() {
        for n in ["default", "pipewire", "sysdefault:CARD=PCH", "hdmi:CARD=NVidia,DEV=0"] {
            assert!(useful_alsa_name(n), "{n}");
        }
        for n in ["hw:CARD=PCH,DEV=0", "plughw:CARD=PCH,DEV=0", "surround51:CARD=PCH,DEV=0", "dmix:CARD=PCH,DEV=0", "samplerate", "speexrate"] {
            assert!(!useful_alsa_name(n), "{n}");
        }
    }
}
