//! Profil des utilisateurs : changer son propre pseudo, avatars.
//!
//! Les avatars ne vivent qu'en mémoire du serveur : ils disparaissent quand plus personne ne les utilise (déconnexion,
//! remplacement). Le serveur ne décode jamais l'image (il vérifie seulement son type et sa taille) ; il la distribue sur demande,
//! par empreinte, pour que chaque client ne la télécharge qu'une fois et la garde en cache.

use std::time::{Duration, Instant};

use riftcom_protocol::{avatar_hash, perm, sniff_image, validate_nick, AvatarHash, Control, AVATAR_CHUNK, MAX_AVATAR, NO_AVATAR};

use crate::{Server, State};

/// Changements de pseudo permis par fenêtre de temps.
const NICK_CHANGES: usize = 3;
const NICK_WINDOW: Duration = Duration::from_secs(60);
/// Délai minimal entre deux envois d'avatar par la même personne.
const AVATAR_COOLDOWN: Duration = Duration::from_secs(5);
/// Demandes d'image d'avatar par minute et par personne.
const AVATAR_REQUESTS: usize = 120;
const MIN_AVATAR: usize = 64;

impl Server {
    pub(crate) fn active_mut(&mut self, session: u32) -> Option<&mut crate::ActiveUser> {
        match self.peers.get_mut(&session).map(|p| &mut p.state) {
            Some(State::Active(u)) => Some(u),
            _ => None,
        }
    }

    // ------------------------------------------------------------ pseudo

    pub(crate) async fn set_own_nick(&mut self, session: u32, nick: &str) {
        let nick = nick.trim();
        if !validate_nick(nick) {
            self.notice(session, "Pseudo invalide (1 à 32 caractères, sans caractère spécial).").await;
            return;
        }
        let Some((identity, old)) = self.peers.get(&session).and_then(|p| p.active()).map(|u| (u.identity, u.nick.clone())) else { return };
        if self.identities.get(&identity).is_some_and(|r| r.forced_nick.is_some()) {
            self.notice(session, "Ton pseudo a été imposé par un administrateur : tu ne peux pas le changer.").await;
            return;
        }
        if old == nick {
            return;
        }
        let now = Instant::now();
        {
            let Some(u) = self.active_mut(session) else { return };
            while u.nick_changes.front().is_some_and(|t| now.duration_since(*t) > NICK_WINDOW) {
                u.nick_changes.pop_front();
            }
            if u.nick_changes.len() >= NICK_CHANGES {
                self.notice(session, "Tu changes de pseudo trop souvent : réessaie dans un moment.").await;
                return;
            }
            u.nick_changes.push_back(now);
        }
        self.identities.entry(&identity).nick = nick.to_string();
        if let Err(e) = self.identities.save() {
            slog!("ATTENTION : pseudo non enregistré sur disque : {e}");
        }
        slog!("{old} s'appelle maintenant « {nick} »");
        self.apply_nick(&identity, nick).await;
    }

    // ------------------------------------------------------------ avatars

    /// Début d'un envoi d'avatar (`size` = 0 : retrait).
    pub(crate) async fn avatar_upload(&mut self, session: u32, size: u32) {
        let size = size as usize;
        if let Some(u) = self.active_mut(session) {
            u.server_image = None;
        }
        if size == 0 {
            if let Some(u) = self.active_mut(session) {
                u.avatar_upload = None;
            }
            self.set_avatar(session, None).await;
            return;
        }
        if !(MIN_AVATAR..=MAX_AVATAR).contains(&size) {
            self.notice(session, &format!("Avatar refusé : l'image doit faire entre {MIN_AVATAR} octets et {} Ko.", MAX_AVATAR / 1024)).await;
            return;
        }
        let now = Instant::now();
        let Some(u) = self.active_mut(session) else { return };
        if u.last_avatar.is_some_and(|t| now.duration_since(t) < AVATAR_COOLDOWN) {
            u.avatar_upload = None;
            self.notice(session, "Tu changes d'avatar trop vite : réessaie dans quelques secondes.").await;
            return;
        }
        u.last_avatar = Some(now);
        u.avatar_upload = Some((size, Vec::with_capacity(size)));
    }

    pub(crate) async fn avatar_chunk(&mut self, session: u32, data: Vec<u8>) {
        if self.server_image_chunk(session, &data).await {
            return;
        }
        let done = {
            let Some(u) = self.active_mut(session) else { return };
            let Some((size, buf)) = u.avatar_upload.as_mut() else { return };
            buf.extend_from_slice(&data);
            if buf.len() > *size {
                u.avatar_upload = None;
                None
            } else if buf.len() == *size {
                u.avatar_upload.take().map(|(_, b)| b)
            } else {
                return;
            }
        };
        let Some(bytes) = done else {
            self.notice(session, "Avatar refusé : plus de données que prévu.").await;
            return;
        };
        if sniff_image(&bytes).is_none() {
            self.notice(session, "Avatar refusé : seules les images PNG, JPEG et WebP sont acceptées.").await;
            return;
        }
        self.set_avatar(session, Some(bytes)).await;
    }

    /// Fixe (ou retire) l'avatar d'une session, prévient tout le monde et libère les images devenues inutiles.
    async fn set_avatar(&mut self, session: u32, bytes: Option<Vec<u8>>) {
        let hash = match bytes {
            Some(b) => {
                let h = avatar_hash(&b);
                self.avatars.insert(h, b);
                h
            }
            None => NO_AVATAR,
        };
        let Some(u) = self.active_mut(session) else { return };
        let before = u.avatar.unwrap_or(NO_AVATAR);
        u.avatar = (hash != NO_AVATAR).then_some(hash);
        let nick = u.nick.clone();
        if before == hash {
            return;
        }
        self.gc_avatars();
        slog!("{nick} {}", if hash == NO_AVATAR { "retire son avatar" } else { "change d'avatar" });
        self.broadcast(&Control::UserAvatar { session, hash }, None, None).await;
    }

    /// Oublie les images qu'aucun utilisateur connecté n'utilise plus.
    pub(crate) fn gc_avatars(&mut self) {
        let used: std::collections::HashSet<AvatarHash> = self.peers.values().filter_map(|p| p.active().and_then(|u| u.avatar)).collect();
        self.avatars.retain(|h, _| used.contains(h));
    }

    /// Un client demande l'image d'un avatar annoncé : on la lui envoie, en morceaux.
    pub(crate) async fn avatar_request(&mut self, session: u32, hash: AvatarHash) {
        let now = Instant::now();
        {
            let Some(u) = self.active_mut(session) else { return };
            while u.avatar_requests.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(60)) {
                u.avatar_requests.pop_front();
            }
            if u.avatar_requests.len() >= AVATAR_REQUESTS {
                return;
            }
            u.avatar_requests.push_back(now);
        }
        let Some(data) = self.avatars.get(&hash).or_else(|| self.branding.image(&hash)).cloned() else { return };
        if let Some(p) = self.peers.get_mut(&session) {
            p.ctl_tx.push(Control::AvatarData { hash, size: data.len() as u32 }.encode());
            for chunk in data.chunks(AVATAR_CHUNK) {
                p.ctl_tx.push(Control::AvatarChunk { data: chunk.to_vec() }.encode());
            }
        }
        self.flush(session).await;
    }

    /// Un modérateur retire l'avatar d'un utilisateur de rang inférieur.
    pub(crate) async fn avatar_remove_by_admin(&mut self, actor: u32, target: u32) {
        if let Err(m) = self.check_admin(actor, target, perm::RENAME_USERS, false) {
            self.notice(actor, m).await;
            return;
        }
        let (actor_nick, nick, has) = {
            let a = self.peers.get(&actor).and_then(|p| p.active()).map(|u| u.nick.clone()).unwrap_or_default();
            let Some((n, h)) = self.peers.get(&target).and_then(|p| p.active()).map(|u| (u.nick.clone(), u.avatar.is_some())) else { return };
            (a, n, h)
        };
        if !has {
            self.notice(actor, &format!("{nick} n'a pas d'avatar.")).await;
            return;
        }
        if let Some(u) = self.active_mut(target) {
            u.last_avatar = Some(Instant::now() + Duration::from_secs(55)); // pas de remise en place immédiate : ~1 minute de pause
        }
        self.set_avatar(target, None).await;
        slog!("{actor_nick} retire l'avatar de {nick}");
        self.notice(target, &format!("{actor_nick} a retiré ton avatar.")).await;
        self.notice(actor, &format!("Avatar de {nick} retiré.")).await;
    }
}
