//! Groupes (rôles) et permissions, lus dans `riftcom_groups.json` (créé avec des rôles par défaut).
//!
//! ```json
//! { "version": 1, "groups": [
//!   { "name": "admin", "display": "Administrateur", "color": "#ef4444", "priority": 100, "permissions": ["*"] },
//!   { "name": "commissaire", "display": "Commissaire", "color": "#38bdf8", "priority": 60,
//!     "permissions": ["kick", "rename_users", "whisper", "whisper_forced"] } ] }
//! ```
//!
//! - `priority` : plus elle est élevée, plus le rôle est haut. On ne peut agir (exclure, renommer, changer les
//!   rôles…) que sur quelqu'un dont le rôle le plus haut est strictement inférieur au sien.
//! - `permissions` : `"*"` les accorde toutes ; sinon une liste parmi `riftcom_protocol::perm::ALL`.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use riftcom_protocol::{perm, GroupInfo, MAX_CHANNEL_NAME, MAX_GROUP_NAME};
use serde::{Deserialize, Serialize};

const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub display: String,
    pub color: String,
    pub priority: u16,
    /// `"*"` possible : toutes les permissions.
    pub permissions: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupsConfig {
    pub groups: Vec<Group>,
}

impl GroupsConfig {
    pub fn get(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.name == name)
    }

    pub fn names(&self) -> HashSet<String> {
        self.groups.iter().map(|g| g.name.clone()).collect()
    }

    pub fn infos(&self) -> Vec<GroupInfo> {
        self.groups
            .iter()
            .map(|g| GroupInfo { name: g.name.clone(), display: g.display.clone(), color: g.color.clone(), priority: g.priority })
            .collect()
    }

    /// Ne garde que les groupes qui existent encore dans la configuration, le principal en premier : c'est lui que les
    /// applications affichent. Priorité la plus haute, puis le plus de permissions, puis ordre alphabétique : jamais
    /// l'ordre d'attribution, et décidé ici parce que les applications ne connaissent pas les permissions des rôles.
    pub fn known(&self, names: &[String]) -> Vec<String> {
        let mut groups: Vec<&Group> = names.iter().filter_map(|n| self.get(n)).collect();
        groups.sort_by_cached_key(|g| {
            let permissions = self.permissions_of(std::slice::from_ref(&g.name)).len();
            (Reverse(g.priority), Reverse(permissions), g.display.to_lowercase(), g.name.clone())
        });
        groups.into_iter().map(|g| g.name.clone()).collect()
    }

    /// Permissions cumulées de ces groupes (`*` déjà développé).
    pub fn permissions_of(&self, names: &[String]) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for g in names.iter().filter_map(|n| self.get(n)) {
            if g.permissions.contains("*") {
                out.extend(perm::ALL.iter().map(|p| p.to_string()));
            } else {
                out.extend(g.permissions.iter().cloned());
            }
        }
        out
    }

    /// Priorité la plus haute parmi ces groupes (0 sans groupe).
    pub fn priority_of(&self, names: &[String]) -> u16 {
        names.iter().filter_map(|n| self.get(n)).map(|g| g.priority).max().unwrap_or(0)
    }
}

// ------------------------------------------------------------------ format du fichier

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRoot {
    version: u32,
    groups: Vec<FileGroup>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileGroup {
    name: String,
    display: String,
    color: String,
    priority: u16,
    #[serde(default)]
    permissions: Vec<String>,
}

pub fn parse(text: &str) -> Result<GroupsConfig, String> {
    let root: FileRoot = serde_json::from_str(text).map_err(|e| format!("JSON invalide : {e}"))?;
    if root.version != FORMAT_VERSION {
        return Err(format!("version {} non gérée (version attendue : {FORMAT_VERSION})", root.version));
    }
    let mut groups: Vec<Group> = Vec::new();
    for g in root.groups {
        let at = |m: &str| format!("groupe « {} » : {m}", g.name);
        let valid_name = !g.name.is_empty()
            && g.name.len() <= MAX_GROUP_NAME
            && g.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if !valid_name {
            return Err(at(&format!("nom invalide (1 à {MAX_GROUP_NAME} caractères : minuscules, chiffres, - et _)")));
        }
        if groups.iter().any(|x| x.name == g.name) {
            return Err(at("nom déjà utilisé"));
        }
        let display = g.display.trim().to_string();
        if display.is_empty() || display.len() > MAX_CHANNEL_NAME || display.chars().any(char::is_control) {
            return Err(at("nom affiché invalide"));
        }
        let color_ok = g.color.len() == 7 && g.color.starts_with('#') && g.color[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !color_ok {
            return Err(at("couleur invalide (format #rrggbb)"));
        }
        if !(1..=1000).contains(&g.priority) {
            return Err(at("priority doit être entre 1 et 1000"));
        }
        for p in &g.permissions {
            if p != "*" && !perm::ALL.contains(&p.as_str()) {
                return Err(at(&format!("permission inconnue « {p} » (connues : * {})", perm::ALL.join(", "))));
            }
        }
        groups.push(Group {
            name: g.name,
            display,
            color: g.color.to_lowercase(),
            priority: g.priority,
            permissions: g.permissions.into_iter().collect(),
        });
    }
    Ok(GroupsConfig { groups })
}

pub fn to_json(cfg: &GroupsConfig) -> String {
    let root = FileRoot {
        version: FORMAT_VERSION,
        groups: cfg
            .groups
            .iter()
            .map(|g| FileGroup {
                name: g.name.clone(),
                display: g.display.clone(),
                color: g.color.clone(),
                priority: g.priority,
                permissions: g.permissions.iter().cloned().collect(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&root).expect("la sérialisation ne peut pas échouer") + "\n"
}

pub fn default_config() -> GroupsConfig {
    let g = |name: &str, display: &str, color: &str, priority: u16, perms: &[&str]| Group {
        name: name.into(),
        display: display.into(),
        color: color.into(),
        priority,
        permissions: perms.iter().map(|p| p.to_string()).collect(),
    };
    GroupsConfig {
        groups: vec![
            g("admin", "Administrateur", "#ef4444", 100, &["*"]),
            g(
                "directeur",
                "Directeur de course",
                "#f59e0b",
                80,
                &["kick", "ban", "rename_users", "manage_channels", "whisper", "whisper_forced", "bypass_channel_access", "move_users", "mute_users"],
            ),
            g("commissaire", "Commissaire", "#38bdf8", 60, &["kick", "rename_users", "whisper", "whisper_forced", "bypass_channel_access"]),
            // Pour les scripts (`riftcom-ctl`) : gère les salons, rien d'autre. Se donne avec une clé de privilège.
            g("api", "API (automatisation)", "#a78bfa", 50, &["manage_channels"]),
        ],
    }
}

pub fn load_or_create(path: &Path) -> io::Result<GroupsConfig> {
    match fs::read_to_string(path) {
        Ok(text) => parse(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{} : {e}", path.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let cfg = default_config();
            fs::write(path, to_json(&cfg))?;
            Ok(cfg)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_and_are_sane() {
        let cfg = default_config();
        assert_eq!(parse(&to_json(&cfg)).unwrap(), cfg);
        assert!(cfg.priority_of(&["admin".into()]) > cfg.priority_of(&["directeur".into()]));
        assert!(cfg.priority_of(&["directeur".into()]) > cfg.priority_of(&["commissaire".into()]));
    }

    #[test]
    fn permissions_accumulate_and_star_means_everything() {
        let cfg = default_config();
        assert_eq!(cfg.permissions_of(&["admin".into()]).len(), perm::ALL.len());
        let p = cfg.permissions_of(&["commissaire".into()]);
        assert!(p.contains("kick") && p.contains("whisper_forced") && !p.contains("ban") && !p.contains("manage_groups"));
        // Cumul de plusieurs groupes ; groupe inconnu ignoré ; priorité = la plus haute.
        let both = cfg.permissions_of(&["commissaire".into(), "directeur".into(), "fantôme".into()]);
        assert!(both.contains("ban") && both.contains("kick"));
        assert_eq!(cfg.priority_of(&["commissaire".into(), "directeur".into()]), 80);
        assert_eq!(cfg.priority_of(&[]), 0);
        assert_eq!(cfg.known(&["admin".into(), "fantôme".into()]), vec!["admin".to_string()]);
        assert!(cfg.permissions_of(&[]).is_empty());
    }

    #[test]
    fn the_main_role_does_not_depend_on_the_order_they_were_given() {
        let grp = |name: &str, p: u32, perms: &str| format!("{{ \"name\": \"{name}\", \"display\": \"{name}\", \"color\": \"#112233\", \"priority\": {p}, \"permissions\": [{perms}] }}");
        let cfg = parse(&doc(&[grp("pilotes", 10, ""), grp("equipe", 10, ""), grp("mobile", 10, "\"whisper\""), grp("chef", 60, "")])).unwrap();
        let sorted = |names: &[&str]| cfg.known(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>()).join(" ");
        assert_eq!(sorted(&["pilotes", "equipe", "mobile"]), "mobile equipe pilotes");
        assert_eq!(sorted(&["mobile", "pilotes", "equipe"]), "mobile equipe pilotes");
        assert_eq!(sorted(&["mobile", "chef"]), "chef mobile", "la priorité passe avant les permissions");
    }

    fn doc(groups: &[String]) -> String {
        format!("{{ \"version\": 1, \"groups\": [ {} ] }}", groups.join(", "))
    }

    fn grp(name: &str, color: &str, priority: u32, extra: &str) -> String {
        format!("{{ \"name\": \"{name}\", \"display\": \"X\", \"color\": \"{color}\", \"priority\": {priority}{extra} }}")
    }

    #[test]
    fn rejects_bad_files() {
        let bad = |s: String| parse(&s).unwrap_err();
        assert!(parse(&doc(&[grp("a", "#112233", 5, "")])).is_ok());
        assert!(bad(String::new()).contains("JSON invalide"));
        assert!(bad("{ \"version\": 2, \"groups\": [] }".into()).contains("version 2"));
        assert!(bad(doc(&[grp("a", "#112233", 5, ", \"permissions\": [\"kik\"]")])).contains("permission inconnue"));
        assert!(bad(doc(&[grp("a", "#112233", 5, ", \"bonus\": 1")])).contains("bonus"));
        assert!(bad(doc(&[grp("A b", "#112233", 5, "")])).contains("nom invalide"));
        assert!(bad(doc(&[grp("a", "rouge", 5, "")])).contains("couleur"));
        assert!(bad(doc(&[grp("a", "#11223", 5, "")])).contains("couleur"));
        assert!(bad(doc(&[grp("a", "#112233", 0, "")])).contains("priority"));
        assert!(bad(doc(&[grp("a", "#112233", 5, ""), grp("a", "#445566", 6, "")])).contains("déjà utilisé"));
    }

    #[test]
    fn file_is_created_then_reloaded() {
        let dir = std::env::temp_dir().join(format!("riftcom-groups-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("groups.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_or_create(&path).unwrap(), default_config());
        assert!(path.exists());
        std::fs::write(&path, "{ cassé").unwrap();
        assert!(load_or_create(&path).unwrap_err().to_string().contains("groups.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
