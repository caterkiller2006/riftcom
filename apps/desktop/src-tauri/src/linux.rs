//! Réglages propres à Linux, faits avant d'ouvrir la fenêtre.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs, io};

/// `GDK_BACKEND` a été choisi ici, et non par l'utilisateur.
static OWN_BACKEND: AtomicBool = AtomicBool::new(false);

/// À appeler en premier : change des variables d'environnement, ce qui n'est sûr qu'avant tout autre thread.
pub fn prepare() {
    // Session Wayland : la fenêtre passe par XWayland, sinon même les touches tapées dans Riftcom seraient illisibles.
    // `GDK_BACKEND`, s'il est déjà choisi par l'utilisateur, est respecté.
    if riftcom_app::ptt::keys_are_limited() && env::var_os("DISPLAY").is_some() && env::var_os("GDK_BACKEND").is_none() {
        env::set_var("GDK_BACKEND", "x11");
        OWN_BACKEND.store(true, Ordering::Relaxed);
    }
    if let Some(app) = env::var_os("APPDIR").filter(|_| env::var_os("APPIMAGE").is_some()) {
        if let Err(e) = own_emoji_font(Path::new(&app)) {
            eprintln!("Police d'emojis de l'AppImage : {e}");
        }
    }
}

/// Un programme du système, sans les réglages faits pour Riftcom.
pub fn system_command(program: &str) -> Command {
    let mut c = Command::new(program);
    if env::var_os("APPIMAGE").is_some() {
        c.env_remove("FONTCONFIG_FILE");
    }
    if OWN_BACKEND.load(Ordering::Relaxed) {
        c.env_remove("GDK_BACKEND");
    }
    c
}

/// Le moteur d'affichage embarqué dans l'AppImage plante en dessinant les emojis au format COLRv1, celui de Fedora : la page
/// disparaît. On lui cache toutes les polices en couleur du système et on lui donne la nôtre, dans l'ancien format.
/// Il ne reconnaît pas non plus les emojis récents comme tels et prendrait une police en noir et blanc : on cache aussi celles
/// qui dessinent l'un d'eux (le cœur rose, U+1FA77).
fn own_emoji_font(app: &Path) -> io::Result<()> {
    let cache = env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    let cache = cache.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".cache"))).ok_or(io::ErrorKind::NotFound)?;
    // Copiée hors de l'AppImage, montée à chaque lancement à une adresse différente : fontconfig l'analyserait chaque fois.
    let dir = cache.join("riftcom").join("fonts");
    let (source, font, conf) = (app.join("usr/share/riftcom/NotoColorEmoji.ttf"), dir.join("NotoColorEmoji.ttf"), dir.join("fonts.conf"));
    fs::create_dir_all(&dir)?;
    if fs::metadata(&font).map(|m| m.len()).ok() != Some(fs::metadata(&source)?.len()) {
        let part = dir.join("copie");
        fs::copy(&source, &part)?;
        fs::rename(&part, &font)?;
    }
    let system = env::var_os("FONTCONFIG_FILE").map(PathBuf::from).filter(|f| *f != conf).unwrap_or_else(|| "/etc/fonts/fonts.conf".into());
    fs::write(&conf, font_config(&system, &dir, &font))?;
    env::set_var("FONTCONFIG_FILE", &conf);
    Ok(())
}

fn font_config(system: &Path, dir: &Path, font: &Path) -> String {
    let xml = |p: &Path| p.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">{}</include>
  <dir>{}</dir>
  <selectfont>
    <rejectfont><pattern><patelt name="color"><bool>true</bool></patelt></pattern></rejectfont>
    <rejectfont><pattern><patelt name="charset"><charset><int>0x1FA77</int></charset></patelt></pattern></rejectfont>
    <acceptfont><pattern><patelt name="file"><string>{}</string></patelt></pattern></acceptfont>
  </selectfont>
</fontconfig>
"#,
        xml(system), xml(dir), xml(font)
    )
}
