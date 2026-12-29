//! Présentation du serveur : nom, icône, bannière et nombre de places, modifiables depuis l'Admin Node (permission « edit_server »).
//!
//! Le nom, le lien et les places sont dans un fichier JSON ; les deux images à côté, telles que le client les a envoyées. Le serveur
//! ne les décode jamais : il vérifie leur type et leur taille, annonce leur empreinte et les distribue sur demande, comme les avatars.

use std::path::{Path, PathBuf};

use riftcom_protocol::{
    avatar_hash, perm, sanitize_server_link, sanitize_server_name, sniff_image, AvatarHash, Control, ServerProfile, IMAGE_BANNER, IMAGE_ICON, MAX_AVATAR, MAX_BANNER, MAX_SLOTS, MIN_SLOTS, NO_AVATAR,
};
use serde::{Deserialize, Serialize};

use crate::{store, Server};

pub const PROFILE_FILE: &str = "riftcom_profile.json";
const ICON_FILE: &str = "riftcom_icon.img";
const BANNER_FILE: &str = "riftcom_banner.img";
const MIN_IMAGE: usize = 64;

/// Contenu du fichier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileFile {
    pub name: String,
    pub link: String,
    pub slots: u16,
    pub reserved: u16,
}

impl Default for ProfileFile {
    fn default() -> Self {
        Self { name: String::new(), link: String::new(), slots: MAX_SLOTS, reserved: 0 }
    }
}

impl ProfileFile {
    /// Remet dans les limites un fichier écrit à la main.
    fn cleaned(self) -> Self {
        let slots = self.slots.clamp(MIN_SLOTS, MAX_SLOTS);
        Self {
            name: sanitize_server_name(&self.name).unwrap_or_default(),
            link: sanitize_server_link(&self.link).unwrap_or_default(),
            slots,
            reserved: self.reserved.min(slots - 1),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Branding {
    pub file: ProfileFile,
    pub icon: Option<Vec<u8>>,
    pub banner: Option<Vec<u8>>,
}

/// Type MIME d'une image (`None` : ni PNG, ni JPEG, ni WebP).
pub fn image_kind(data: &[u8]) -> Option<&'static str> {
    sniff_image(data)
}

fn image_path(profile: &Path, kind: u8) -> PathBuf {
    profile.with_file_name(if kind == IMAGE_ICON { ICON_FILE } else { BANNER_FILE })
}

fn max_size(kind: u8) -> usize {
    if kind == IMAGE_ICON { MAX_AVATAR } else { MAX_BANNER }
}

impl Branding {
    /// Ce qui manque ou ne se lit pas est ignoré : la présentation ne doit jamais empêcher le serveur de démarrer.
    pub fn load(path: &Path) -> Self {
        let file = match std::fs::read_to_string(path) {
            Err(_) => ProfileFile::default(),
            Ok(t) => serde_json::from_str::<ProfileFile>(&t).unwrap_or_else(|e| {
                crate::log_line(&format!("ATTENTION : présentation du serveur illisible, ignorée : {} ({e})", path.display()));
                ProfileFile::default()
            }),
        };
        let image = |kind| std::fs::read(image_path(path, kind)).ok().filter(|d| d.len() <= max_size(kind) && sniff_image(d).is_some());
        Self { file: file.cleaned(), icon: image(IMAGE_ICON), banner: image(IMAGE_BANNER) }
    }

    /// Écrit le seul nom d'un nouveau serveur, avant son premier démarrage.
    pub fn create_named(path: &Path, name: &str) -> std::io::Result<()> {
        let file = ProfileFile { name: name.to_string(), ..ProfileFile::default() };
        Self { file, icon: None, banner: None }.save(path)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        store::write_atomic(path, &(serde_json::to_string_pretty(&self.file).expect("sérialisation") + "\n"))
    }

    fn profile(&self) -> ServerProfile {
        let hash = |i: &Option<Vec<u8>>| i.as_deref().map_or(NO_AVATAR, avatar_hash);
        ServerProfile {
            name: self.file.name.clone(),
            icon: hash(&self.icon),
            banner: hash(&self.banner),
            link: self.file.link.clone(),
            slots: self.file.slots,
            reserved: self.file.reserved,
        }
    }

    pub(crate) fn control(&self) -> Control {
        Control::ServerProfile(self.profile())
    }

    /// L'image du serveur qui a cette empreinte.
    pub(crate) fn image(&self, hash: &AvatarHash) -> Option<&Vec<u8>> {
        [&self.icon, &self.banner].into_iter().flatten().find(|d| avatar_hash(d) == *hash)
    }
}

impl Server {
    fn may_edit_server(&self, actor: u32) -> Option<String> {
        self.actor(actor).filter(|(_, perms, _)| perms.contains(perm::EDIT_SERVER)).map(|(nick, ..)| nick)
    }

    async fn announce_branding(&mut self) {
        let ctl = self.branding.control();
        self.broadcast(&ctl, None, None).await;
    }

    pub(crate) async fn set_server_profile(&mut self, actor: u32, name: &str, link: &str, slots: u16, reserved: u16) {
        let Some(nick) = self.may_edit_server(actor) else {
            self.notice(actor, "Tu n'as pas la permission de personnaliser le serveur.").await;
            return;
        };
        let (Some(name), Some(link)) = (sanitize_server_name(name), sanitize_server_link(link)) else {
            self.notice(actor, "Personnalisation refusée : nom trop long, ou lien qui n'est pas une page web.").await;
            return;
        };
        if !(MIN_SLOTS..=MAX_SLOTS).contains(&slots) || reserved >= slots {
            self.notice(actor, "Personnalisation refusée : nombre de places invalide.").await;
            return;
        }
        let file = ProfileFile { name, link, slots, reserved };
        if file == self.branding.file {
            return;
        }
        self.branding.file = file;
        crate::log_line(&format!("{nick} modifie la présentation du serveur ({slots} places, dont {reserved} réservées)"));
        if let Some(Err(e)) = self.cfg.profile_path.as_deref().map(|p| self.branding.save(p)) {
            crate::log_line(&format!("ATTENTION : présentation du serveur non enregistrée sur disque : {e}"));
            self.notice(actor, "Présentation modifiée, mais elle n'a pas pu être enregistrée sur le disque du serveur : l'ancienne reviendra au prochain redémarrage.").await;
        }
        self.announce_branding().await;
    }

    /// Début de l'envoi d'une image (`size` = 0 : retrait) ; la suite arrive par `avatar_chunk`.
    pub(crate) async fn server_image_upload(&mut self, actor: u32, kind: u8, size: u32) {
        if let Some(u) = self.active_mut(actor) {
            u.avatar_upload = None; // les morceaux qui suivent sont ceux de cette image, ou à jeter
            u.server_image = None;
        }
        if self.may_edit_server(actor).is_none() {
            self.notice(actor, "Tu n'as pas la permission de personnaliser le serveur.").await;
            return;
        }
        if kind != IMAGE_ICON && kind != IMAGE_BANNER {
            return;
        }
        let size = size as usize;
        if size == 0 {
            self.set_server_image(actor, kind, None).await;
        } else if !(MIN_IMAGE..=max_size(kind)).contains(&size) {
            self.notice(actor, &format!("Image refusée : elle doit faire au plus {} Ko.", max_size(kind) / 1024)).await;
        } else if let Some(u) = self.active_mut(actor) {
            u.server_image = Some((kind, size, Vec::with_capacity(size)));
        }
    }

    /// Morceau d'image du serveur. Renvoie `false` si aucun envoi n'est en cours (le morceau est alors celui d'un avatar).
    pub(crate) async fn server_image_chunk(&mut self, actor: u32, data: &[u8]) -> bool {
        let Some(u) = self.active_mut(actor) else { return false };
        let Some((_, size, buf)) = u.server_image.as_mut() else { return false };
        buf.extend_from_slice(data);
        if buf.len() < *size {
            return true;
        }
        let Some((kind, size, buf)) = u.server_image.take() else { return true };
        if buf.len() != size || sniff_image(&buf).is_none() {
            self.notice(actor, "Image refusée : seules les images PNG, JPEG et WebP sont acceptées.").await;
        } else if self.may_edit_server(actor).is_some() {
            self.set_server_image(actor, kind, Some(buf)).await;
        }
        true
    }

    async fn set_server_image(&mut self, actor: u32, kind: u8, data: Option<Vec<u8>>) {
        let slot = if kind == IMAGE_ICON { &mut self.branding.icon } else { &mut self.branding.banner };
        if *slot == data {
            return;
        }
        *slot = data;
        let slot = slot.clone();
        let what = if kind == IMAGE_ICON { "l'icône" } else { "la bannière" };
        let nick = self.actor(actor).map(|(n, ..)| n).unwrap_or_default();
        crate::log_line(&format!("{nick} {} {what} du serveur", if slot.is_some() { "change" } else { "retire" }));
        if let Some(path) = self.cfg.profile_path.as_deref().map(|p| image_path(p, kind)) {
            let r = match &slot {
                // Fichier entier d'abord, puis renommé : une coupure ne laisse pas une image à moitié écrite.
                Some(d) => std::fs::write(path.with_extension("tmp"), d).and_then(|_| std::fs::rename(path.with_extension("tmp"), &path)),
                None => std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
            };
            if let Err(e) = r {
                crate::log_line(&format!("ATTENTION : image du serveur non enregistrée sur disque : {e}"));
                self.notice(actor, "Image modifiée, mais elle n'a pas pu être enregistrée sur le disque du serveur : l'ancienne reviendra au prochain redémarrage.").await;
            }
        }
        self.announce_branding().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_broken_or_excessive_file_never_blocks_the_server() {
        let d = std::env::temp_dir().join(format!("riftcom-branding-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(PROFILE_FILE);
        let _ = std::fs::remove_file(&p);
        assert_eq!(Branding::load(&p).file, ProfileFile::default());
        std::fs::write(&p, "{ pas du json").unwrap();
        assert_eq!(Branding::load(&p).file, ProfileFile::default());
        std::fs::write(&p, r#"{"name":"Sprint","link":"javascript:x","slots":9000,"reserved":9000}"#).unwrap();
        let f = Branding::load(&p).file;
        assert_eq!((f.name.as_str(), f.link.as_str(), f.slots, f.reserved), ("Sprint", "", MAX_SLOTS, MAX_SLOTS - 1));
        std::fs::write(d.join(ICON_FILE), "<svg></svg>").unwrap();
        assert!(Branding::load(&p).icon.is_none(), "ni SVG ni fichier quelconque");
        let _ = std::fs::remove_dir_all(&d);
    }
}
