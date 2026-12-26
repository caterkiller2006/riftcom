//! Thèmes d'interface créés par l'utilisateur.
//!
//! Un thème est un dossier `<dossier de configuration>/themes/<identifiant>/` contenant `theme.css`
//! (des variables CSS, voir le README) et, facultativement, `theme.json` (`name`, `author`, `scheme`).
//! Les thèmes fournis avec l'application sont embarqués dans l'interface elle-même.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Taille maximale d'un `theme.css` : au-delà, le thème est ignoré (fichier manifestement erroné).
pub const MAX_CSS_BYTES: u64 = 256 * 1024;
/// Nombre maximal de thèmes utilisateur pris en compte.
pub const MAX_THEMES: usize = 64;

/// Un thème trouvé sur le disque, prêt à être injecté dans la page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UserTheme {
    pub id: String,
    pub name: String,
    pub author: String,
    /// « dark » ou « light » : indique aux contrôles natifs (cases, menus, barres de défilement) quel style prendre.
    pub scheme: String,
    pub css: String,
}

#[derive(Deserialize, Default)]
struct Meta {
    #[serde(default)]
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    scheme: String,
}

/// Dossier des thèmes utilisateur.
pub fn themes_dir(config: &Path) -> PathBuf {
    config.join("themes")
}

/// Identifiant de thème valide : 1 à 40 caractères, minuscules, chiffres, `-` ou `_`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Nettoie l'identifiant choisi dans les réglages (valeur inconnue ou douteuse : thème par défaut).
pub fn clean_theme(v: &str) -> String {
    let v = v.trim().to_lowercase();
    if valid_id(&v) { v } else { DEFAULT_THEME.into() }
}

pub const DEFAULT_THEME: &str = "riftcom-sombre";

fn clean_text(v: &str, max: usize) -> String {
    v.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

/// Liste les thèmes utilisateur, triés par identifiant. Un dossier illisible ou mal nommé est ignoré.
pub fn list_user_themes(config: &Path) -> Vec<UserTheme> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(themes_dir(config)) else { return out };
    let mut dirs: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
    dirs.sort_by_key(|e| e.file_name());
    for e in dirs {
        if out.len() >= MAX_THEMES {
            break;
        }
        let id = e.file_name().to_string_lossy().to_lowercase();
        if !valid_id(&id) {
            continue;
        }
        let css_path = e.path().join("theme.css");
        match std::fs::metadata(&css_path) {
            Ok(m) if m.is_file() && m.len() <= MAX_CSS_BYTES => {}
            _ => continue,
        }
        let Ok(css) = std::fs::read_to_string(&css_path) else { continue };
        let meta: Meta = std::fs::read_to_string(e.path().join("theme.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let name = clean_text(&meta.name, 40);
        out.push(UserTheme {
            name: if name.is_empty() { id.clone() } else { name },
            author: clean_text(&meta.author, 40),
            scheme: if meta.scheme.trim().eq_ignore_ascii_case("light") { "light".into() } else { "dark".into() },
            id,
            css,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("riftcom-themes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn identifiers_are_restricted() {
        assert!(valid_id("mon-theme_2"));
        assert!(!valid_id(""));
        assert!(!valid_id("../x"));
        assert!(!valid_id("Majuscule"));
        assert!(!valid_id(&"a".repeat(41)));
        assert_eq!(clean_theme(" Cendre "), "cendre");
        assert_eq!(clean_theme("../../etc"), DEFAULT_THEME);
        assert_eq!(clean_theme(""), DEFAULT_THEME);
    }

    #[test]
    fn lists_valid_user_themes_only() {
        let cfg = tmp("list");
        let t = themes_dir(&cfg);
        std::fs::create_dir_all(t.join("beta")).unwrap();
        std::fs::write(t.join("beta/theme.css"), ":root{--accent:1 2 3}").unwrap();
        std::fs::write(t.join("beta/theme.json"), r#"{"name":"Bêta","author":"Moi","scheme":"light"}"#).unwrap();
        std::fs::create_dir_all(t.join("alpha")).unwrap();
        std::fs::write(t.join("alpha/theme.css"), ":root{}").unwrap(); // sans theme.json : nom = identifiant
        std::fs::create_dir_all(t.join("sans-css")).unwrap(); // pas de theme.css : ignoré
        std::fs::create_dir_all(t.join("Mauvais Nom")).unwrap();
        std::fs::write(t.join("Mauvais Nom/theme.css"), ":root{}").unwrap();
        std::fs::create_dir_all(t.join("trop-gros")).unwrap();
        std::fs::write(t.join("trop-gros/theme.css"), vec![b'a'; MAX_CSS_BYTES as usize + 1]).unwrap();
        std::fs::create_dir_all(t.join("json-casse")).unwrap();
        std::fs::write(t.join("json-casse/theme.css"), ":root{}").unwrap();
        std::fs::write(t.join("json-casse/theme.json"), "{pas du json").unwrap();
        std::fs::write(t.join("fichier.txt"), "x").unwrap();

        let list = list_user_themes(&cfg);
        let ids: Vec<_> = list.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["alpha", "beta", "json-casse"]);
        assert_eq!(list[0].name, "alpha");
        assert_eq!(list[0].scheme, "dark");
        assert_eq!(list[1].name, "Bêta");
        assert_eq!(list[1].author, "Moi");
        assert_eq!(list[1].scheme, "light");
        assert!(list[1].css.contains("--accent"));
        assert_eq!(list[2].name, "json-casse", "JSON illisible : le thème reste utilisable");
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn missing_folder_gives_empty_list() {
        assert!(list_user_themes(&std::env::temp_dir().join("riftcom-themes-absent-xyz")).is_empty());
    }
}
