//! Volume du micro dans le système, sous Linux : beaucoup de distributions le mettent à fond, et la voix arrive déjà saturée.
//! Riftcom ne le change que si l'utilisateur le demande, car les autres logiciels s'en servent aussi.

use std::process::Command;

/// Une baisse retire assez pour s'entendre, sans rendre la voix inaudible d'un coup.
const STEP_PERCENT: u32 = 60;
const LOWEST: u32 = 10;

const BY_HAND: &str = "Riftcom ne peut pas régler ce micro. Baisse le volume d'entrée dans les paramètres de son de Linux.";
const AT_LOWEST: &str = "Le micro est déjà presque au plus bas dans Linux.";

/// Les deux outils possibles : PipeWire, puis PulseAudio (que PipeWire imite souvent). Nom, lecture, écriture.
const TOOLS: [(&str, [&str; 2], [&str; 2]); 2] = [
    ("wpctl", ["get-volume", "@DEFAULT_AUDIO_SOURCE@"], ["set-volume", "@DEFAULT_AUDIO_SOURCE@"]),
    ("pactl", ["get-source-volume", "@DEFAULT_SOURCE@"], ["set-source-volume", "@DEFAULT_SOURCE@"]),
];

/// Baisse d'un cran le micro par défaut du système. Rend l'ancien et le nouveau volume, en pour cent.
/// `device` : micro choisi dans Riftcom ; un autre que celui du système n'est pas réglable ici.
pub fn lower(device: Option<&str>, command: impl Fn(&str) -> Command) -> Result<(u32, u32), String> {
    if device.is_some_and(|d| !matches!(d, "default" | "pipewire" | "pulse")) {
        return Err(BY_HAND.into());
    }
    for (tool, read, write) in TOOLS {
        let Some(from) = command(tool).args(read).env("LC_ALL", "C").output().ok().filter(|o| o.status.success()).and_then(|o| percent(&String::from_utf8_lossy(&o.stdout))) else { continue };
        if from <= LOWEST {
            return Err(AT_LOWEST.into());
        }
        let to = next(from);
        if command(tool).args(write).arg(format!("{to}%")).status().is_ok_and(|s| s.success()) {
            return Ok((from, to));
        }
    }
    Err(BY_HAND.into())
}

fn next(from: u32) -> u32 {
    (from * STEP_PERCENT / 100).max(LOWEST)
}

/// « Volume: 0.40 » (wpctl) ou « Volume: front-left: 26214 /  40% / -23.87 dB, … » (pactl).
fn percent(text: &str) -> Option<u32> {
    let rest = text.trim().strip_prefix("Volume:")?;
    match rest.split_once('%') {
        Some((before, _)) => before.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok(),
        None => Some((rest.split_whitespace().next()?.parse::<f32>().ok()? * 100.0).round() as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_tools_are_understood() {
        assert_eq!(percent("Volume: 1.00\n"), Some(100));
        assert_eq!(percent("Volume: 0.35 [MUTED]\n"), Some(35));
        assert_eq!(percent("Volume: front-left: 65536 / 100% / 0.00 dB,   front-right: 65536 / 100% / 0.00 dB\n        balance 0.00\n"), Some(100));
        assert_eq!(percent("Volume: mono: 13107 /  20% / -41.94 dB"), Some(20));
        assert_eq!(percent("Connection failure: Connection refused"), None);
    }

    #[test]
    fn a_few_clicks_reach_a_normal_level_and_never_silence() {
        assert_eq!((next(100), next(60), next(36)), (60, 36, 21));
        assert_eq!(next(12), LOWEST);
    }

    #[test]
    fn another_microphone_than_the_system_one_is_left_alone() {
        assert_eq!(lower(Some("hw:CARD=USB"), |_| panic!("aucun outil")), Err(BY_HAND.into()));
    }

    /// Avec un vrai PulseAudio (lancé par le workflow « Client Linux »).
    #[test]
    #[ignore = "change le volume du micro de la machine"]
    fn the_system_microphone_is_lowered() {
        assert_eq!(lower(None, |t| Command::new(t)), Ok((100, 60)));
        assert_eq!(lower(Some("default"), |t| Command::new(t)), Ok((60, 36)));
    }
}
