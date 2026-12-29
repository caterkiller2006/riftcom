//! Administration à distance des salons et des rôles (depuis l'écran « Admin Node » de l'application).
//!
//! Règles (toutes vérifiées ici, jamais dans le client) :
//! - **Salons** : permission `manage_channels`. Le salon d'arrivée ne peut ni être supprimé ni être protégé par mot de
//!   passe ; un salon qui a des sous-salons ne se supprime pas ; un salon ne se déplace ni dans lui-même ni sous
//!   huit niveaux ; les numéros supprimés ne sont jamais réattribués.
//! - **Rôles** : permission `manage_groups`. On ne crée, ne modifie et ne supprime que des rôles de priorité
//!   **strictement inférieure** à la sienne, on ne peut donner que des permissions qu'on a soi-même, et un rôle encore
//!   utilisé par un salon réservé ne se supprime pas (le salon deviendrait public). Le nom interne d'un rôle ne change jamais.
//! - Les mots de passe de salon ne sont conservés que hachés dès que le serveur écrit le fichier, et ne sont jamais journalisés.
//! - Chaque modification est écrite dans le fichier JSON (écriture atomique) puis diffusée aux clients.

use std::collections::{BTreeSet, HashSet};

use riftcom_protocol::{perm, ChannelInfo, Control, GroupInfo, PasswordChange, MAX_CHANNELS, MAX_CHANNEL_NAME, MAX_GROUPS, MAX_GROUP_NAME, MAX_PASSWORD, NO_PARENT};

use crate::channels::{self, ChannelSpec, ChannelsConfig, BITRATE_RANGE, MAX_DEPTH};
use crate::groups::{self, Group};
use crate::{store, Server, State};

fn full_permissions() -> BTreeSet<String> {
    perm::ALL.iter().map(|p| p.to_string()).collect()
}

/// Permissions d'un groupe, `*` développé.
fn expand(perms: &BTreeSet<String>) -> BTreeSet<String> {
    if perms.contains("*") {
        full_permissions()
    } else {
        perms.clone()
    }
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

fn valid_group_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= MAX_GROUP_NAME && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn clean_name(name: &str, max: usize) -> Option<String> {
    let n = name.trim();
    (!n.is_empty() && n.len() <= max && !n.chars().any(char::is_control)).then(|| n.to_string())
}

impl Server {
    // ------------------------------------------------------------ lecture de l'état

    /// Salons dans l'ordre voulu, avec leur rang parmi leurs frères.
    pub(crate) fn channel_infos(&self) -> Vec<ChannelInfo> {
        let mut next_rank: std::collections::HashMap<Option<u32>, u16> = std::collections::HashMap::new();
        self.order
            .iter()
            .filter_map(|id| self.channels.get(id))
            .map(|c| {
                let rank = next_rank.entry(c.parent).or_insert(0);
                let mut info = c.info();
                info.position = *rank;
                info.is_default = c.id == self.default_channel;
                *rank = rank.saturating_add(1);
                info
            })
            .collect()
    }

    pub(crate) fn channels_config(&self) -> ChannelsConfig {
        ChannelsConfig {
            channels: self.order.iter().filter_map(|id| self.channels.get(id).cloned()).collect(),
            default_channel: self.default_channel,
            next_id: self.next_channel_id,
        }
    }

    fn depth_of(&self, id: u32) -> usize {
        let mut depth = 0;
        let mut cur = Some(id);
        while let Some(c) = cur.and_then(|i| self.channels.get(&i)) {
            depth += 1;
            cur = c.parent;
            if depth > 64 {
                break; // jamais de cycle, mais on ne boucle pas pour autant
            }
        }
        depth
    }

    /// Nombre de niveaux de l'arbre qui part de `id` (lui compris).
    fn height_of(&self, id: u32) -> usize {
        1 + self.channels.values().filter(|c| c.parent == Some(id)).map(|c| self.height_of(c.id)).max().unwrap_or(0)
    }

    fn is_descendant(&self, id: u32, ancestor: u32) -> bool {
        let mut cur = self.channels.get(&id).and_then(|c| c.parent);
        let mut guard = 0;
        while let Some(p) = cur {
            if p == ancestor {
                return true;
            }
            cur = self.channels.get(&p).and_then(|c| c.parent);
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        false
    }

    // ------------------------------------------------------------ enregistrement

    /// Écrit le fichier des salons. Les mots de passe encore en clair (fichier écrit à la main) sont hachés au passage.
    pub(crate) fn save_channels(&mut self) -> std::io::Result<()> {
        for c in self.channels.values_mut() {
            if let Some(p) = &c.password {
                if !channels::is_hashed(p) {
                    c.password = Some(channels::hash_password(&p.0));
                }
            }
        }
        match &self.cfg.channels_path {
            Some(path) => store::write_atomic(path, &channels::to_json(&self.channels_config())),
            None => Ok(()),
        }
    }

    fn save_groups(&self) -> std::io::Result<()> {
        match &self.cfg.groups_path {
            Some(path) => store::write_atomic(path, &groups::to_json(&self.groups)),
            None => Ok(()),
        }
    }

    pub(crate) async fn warn_if_unsaved(&mut self, actor: u32, result: std::io::Result<()>, what: &str) {
        if let Err(e) = result {
            slog!("ATTENTION : {what} non enregistrés sur disque : {e}");
            self.notice(actor, &format!("Modification appliquée, mais {what} n'ont pas pu être enregistrés sur le disque du serveur : ils reviendront à l'ancien état au prochain redémarrage.")).await;
        }
    }

    // ------------------------------------------------------------ informations réservées aux administrateurs

    /// Permissions des rôles (pour qui gère les rôles) et accès des salons (pour qui gère les salons).
    pub(crate) fn admin_details_for(&self, perms: &BTreeSet<String>) -> Vec<Control> {
        let mut out = Vec::new();
        if perms.contains(perm::MANAGE_GROUPS) {
            out.extend(self.groups.groups.iter().map(|g| Control::GroupPerms { name: g.name.clone(), permissions: g.permissions.iter().cloned().collect() }));
        }
        if perms.contains(perm::MANAGE_CHANNELS) {
            out.extend(self.channels.values().filter(|c| !c.allowed_groups.is_empty()).map(|c| Control::ChannelAccess { id: c.id, groups: c.allowed_groups.clone() }));
        }
        out
    }

    /// Renvoie à un utilisateur tout ce que ses permissions actuelles lui permettent de voir (après un changement de rôle).
    pub(crate) async fn send_admin_details(&mut self, session: u32) {
        let Some(perms) = self.peers.get(&session).and_then(|p| p.active()).map(|u| u.perms.clone()) else { return };
        for c in self.admin_details_for(&perms) {
            if let Some(p) = self.peers.get_mut(&session) {
                p.ctl_tx.push(c.encode());
            }
        }
        self.flush(session).await;
    }

    /// Envoie un message d'administration à tous ceux qui ont la permission `needed`.
    pub(crate) async fn broadcast_to_admins(&mut self, needed: &str, ctl: &Control) {
        let body = ctl.encode();
        let sessions: Vec<u32> = self
            .peers
            .iter_mut()
            .filter(|(_, p)| p.active().is_some_and(|u| u.perms.contains(needed)))
            .map(|(s, p)| {
                p.ctl_tx.push(body.clone());
                *s
            })
            .collect();
        for s in sessions {
            self.flush(s).await;
        }
    }

    pub(crate) async fn broadcast_channel_tree(&mut self) {
        for info in self.channel_infos() {
            self.broadcast(&Control::ChannelAdded(info), None, None).await;
        }
    }

    pub(crate) fn actor(&self, session: u32) -> Option<(String, BTreeSet<String>, u16)> {
        self.peers.get(&session).and_then(|p| p.active()).map(|u| (u.nick.clone(), u.perms.clone(), u.priority))
    }

    // ------------------------------------------------------------ salons

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn admin_channel_save(&mut self, actor: u32, id: u32, parent: u32, name: &str, max_users: u16, bitrate: u16, password: PasswordChange, groups: Vec<String>) {
        let Some((actor_nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let Some(name) = clean_name(name, MAX_CHANNEL_NAME) else {
            self.notice(actor, "Nom de salon invalide (vide, trop long ou caractères de contrôle).").await;
            return;
        };
        if !BITRATE_RANGE.contains(&bitrate) {
            self.notice(actor, &format!("Débit invalide : entre {} et {} kb/s.", BITRATE_RANGE.start(), BITRATE_RANGE.end())).await;
            return;
        }
        let mut allowed: Vec<String> = Vec::new();
        for g in groups {
            if self.groups.get(&g).is_none() {
                self.notice(actor, &format!("Le rôle « {g} » n'existe pas.")).await;
                return;
            }
            if !allowed.contains(&g) {
                allowed.push(g);
            }
        }
        if let PasswordChange::Set(p) = &password {
            if p.0.is_empty() || p.0.len() > MAX_PASSWORD || p.0.chars().any(char::is_control) {
                self.notice(actor, &format!("Mot de passe invalide (1 à {MAX_PASSWORD} caractères, sans caractère de contrôle).")).await;
                return;
            }
        }
        let creating = id == 0;
        if creating {
            if self.channels.len() >= MAX_CHANNELS {
                self.notice(actor, &format!("Limite atteinte : {MAX_CHANNELS} salons au plus.")).await;
                return;
            }
            let parent_id = (parent != NO_PARENT).then_some(parent);
            if let Some(p) = parent_id {
                if !self.channels.contains_key(&p) {
                    self.notice(actor, "Le salon parent n'existe pas.").await;
                    return;
                }
                if self.depth_of(p) + 1 > MAX_DEPTH {
                    self.notice(actor, &format!("Imbrication trop profonde (maximum {MAX_DEPTH} niveaux).")).await;
                    return;
                }
            }
            let new_id = self.next_channel_id;
            let password = match password {
                PasswordChange::Set(p) => Some(channels::hash_password(&p.0)),
                PasswordChange::Keep | PasswordChange::Clear => None,
            };
            self.next_channel_id = new_id.saturating_add(1);
            self.channels.insert(new_id, ChannelSpec { id: new_id, parent: parent_id, max_users, bitrate_kbps: bitrate, name: name.clone(), password, allowed_groups: allowed });
            self.order.push(new_id);
            slog!("{actor_nick} crée le salon « {name} » (n° {new_id})");
        } else {
            let Some(existing) = self.channels.get(&id) else {
                self.notice(actor, "Ce salon n'existe plus.").await;
                return;
            };
            if id == self.default_channel && matches!(password, PasswordChange::Set(_)) {
                self.notice(actor, "Le salon d'arrivée ne peut pas être protégé par un mot de passe.").await;
                return;
            }
            let new_password = match password {
                PasswordChange::Keep => existing.password.clone(),
                PasswordChange::Clear => None,
                PasswordChange::Set(p) => Some(channels::hash_password(&p.0)),
            };
            let old_name = existing.name.clone();
            if let Some(c) = self.channels.get_mut(&id) {
                c.name = name.clone();
                c.max_users = max_users;
                c.bitrate_kbps = bitrate;
                c.password = new_password;
                c.allowed_groups = allowed;
            }
            slog!("{actor_nick} modifie le salon « {old_name} »{}", if old_name != name { format!(" (devient « {name} »)") } else { String::new() });
        }
        let saved = self.save_channels();
        self.warn_if_unsaved(actor, saved, "les salons").await;
        let id = if creating { self.next_channel_id - 1 } else { id };
        if let Some(info) = self.channel_infos().into_iter().find(|c| c.id == id) {
            self.broadcast(&Control::ChannelAdded(info), None, None).await;
        }
        let groups = self.channels.get(&id).map(|c| c.allowed_groups.clone()).unwrap_or_default();
        self.broadcast_to_admins(perm::MANAGE_CHANNELS, &Control::ChannelAccess { id, groups }).await;
    }

    pub(crate) async fn admin_channel_move(&mut self, actor: u32, id: u32, parent: u32, index: u16) {
        let Some((actor_nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let Some(name) = self.channels.get(&id).map(|c| c.name.clone()) else {
            self.notice(actor, "Ce salon n'existe plus.").await;
            return;
        };
        let new_parent = (parent != NO_PARENT).then_some(parent);
        if let Some(p) = new_parent {
            if !self.channels.contains_key(&p) {
                self.notice(actor, "Le salon de destination n'existe pas.").await;
                return;
            }
            if p == id || self.is_descendant(p, id) {
                self.notice(actor, "Un salon ne peut pas être déplacé dans lui-même ni dans un de ses sous-salons.").await;
                return;
            }
            if self.depth_of(p) + self.height_of(id) > MAX_DEPTH {
                self.notice(actor, &format!("Imbrication trop profonde (maximum {MAX_DEPTH} niveaux).")).await;
                return;
            }
        }
        // Nouvelle place parmi ses futurs frères.
        self.order.retain(|x| *x != id);
        if let Some(c) = self.channels.get_mut(&id) {
            c.parent = new_parent;
        }
        let siblings: Vec<u32> = self.order.iter().copied().filter(|s| self.channels.get(s).is_some_and(|c| c.parent == new_parent)).collect();
        let at = match siblings.get(index as usize) {
            Some(before) => self.order.iter().position(|x| x == before).unwrap_or(self.order.len()),
            None => match siblings.last() {
                Some(last) => self.order.iter().position(|x| x == last).map_or(self.order.len(), |i| i + 1),
                None => self.order.len(),
            },
        };
        self.order.insert(at, id);
        slog!("{actor_nick} déplace le salon « {name} »");
        let saved = self.save_channels();
        self.warn_if_unsaved(actor, saved, "les salons").await;
        self.broadcast_channel_tree().await;
    }

    pub(crate) async fn admin_channel_delete(&mut self, actor: u32, id: u32) {
        let Some((actor_nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let Some(name) = self.channels.get(&id).map(|c| c.name.clone()) else {
            self.notice(actor, "Ce salon n'existe plus.").await;
            return;
        };
        if id == self.default_channel {
            self.notice(actor, "C'est le salon d'arrivée : choisis d'abord un autre salon d'arrivée.").await;
            return;
        }
        if self.channels.values().any(|c| c.parent == Some(id)) {
            self.notice(actor, "Ce salon contient des sous-salons : déplace-les ou supprime-les d'abord.").await;
            return;
        }
        let default = self.default_channel;
        let moved: Vec<u32> = self
            .peers
            .iter_mut()
            .filter_map(|(s, p)| match &mut p.state {
                State::Active(u) if u.channel == id => {
                    u.channel = default;
                    Some(*s)
                }
                _ => None,
            })
            .collect();
        self.channels.remove(&id);
        self.order.retain(|x| *x != id);
        slog!("{actor_nick} supprime le salon « {name} » ({} utilisateur(s) renvoyé(s) au salon d'arrivée)", moved.len());
        let saved = self.save_channels();
        self.warn_if_unsaved(actor, saved, "les salons").await;
        for s in moved {
            self.broadcast(&Control::UserMoved { session: s, channel: default }, None, None).await;
        }
        self.broadcast(&Control::ChannelRemoved { id }, None, None).await;
        self.broadcast_channel_tree().await;
    }

    pub(crate) async fn admin_set_default_channel(&mut self, actor: u32, id: u32) {
        let Some((actor_nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let Some((name, protected)) = self.channels.get(&id).map(|c| (c.name.clone(), c.password.is_some())) else {
            self.notice(actor, "Ce salon n'existe plus.").await;
            return;
        };
        if protected {
            self.notice(actor, "Le salon d'arrivée ne peut pas être protégé par un mot de passe.").await;
            return;
        }
        self.default_channel = id;
        slog!("{actor_nick} choisit « {name} » comme salon d'arrivée");
        let saved = self.save_channels();
        self.warn_if_unsaved(actor, saved, "les salons").await;
        self.broadcast_channel_tree().await;
        self.notice(actor, &format!("Salon d'arrivée : « {name} ».")).await;
    }

    // ------------------------------------------------------------ rôles

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn admin_group_save(&mut self, actor: u32, is_new: bool, name: &str, display: &str, color: &str, priority: u16, permissions: Vec<String>) {
        let Some((actor_nick, actor_perms, actor_priority)) = self.actor(actor) else { return };
        if !actor_perms.contains(perm::MANAGE_GROUPS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les rôles.").await;
            return;
        }
        if !valid_group_name(name) {
            self.notice(actor, &format!("Nom interne invalide (1 à {MAX_GROUP_NAME} caractères : minuscules, chiffres, - et _).")).await;
            return;
        }
        let Some(display) = clean_name(display, MAX_CHANNEL_NAME) else {
            self.notice(actor, "Nom affiché invalide.").await;
            return;
        };
        if !valid_color(color) {
            self.notice(actor, "Couleur invalide (format #rrggbb).").await;
            return;
        }
        if !(1..=1000).contains(&priority) {
            self.notice(actor, "La priorité doit être entre 1 et 1000.").await;
            return;
        }
        let existing = self.groups.get(name).cloned();
        let mut wanted: BTreeSet<String> = BTreeSet::new();
        for p in permissions {
            if p != "*" && !perm::ALL.contains(&p.as_str()) {
                self.notice(actor, &format!("Permission inconnue « {p} ».")).await;
                return;
            }
            wanted.insert(p);
        }
        // Changement d'APPARENCE seulement (nom affiché et couleur ; priorité et permissions identiques) : un rôle qui a toutes les
        // permissions peut le faire sur n'importe quel rôle, y compris le sien et ceux de rang égal ou supérieur (le rôle administrateur
        // peut ainsi s'appeler « Amiral » ou changer de couleur). Cela n'accorde ni ne retire aucun pouvoir.
        let cosmetic = !is_new
            && actor_perms.is_superset(&full_permissions())
            && existing.as_ref().is_some_and(|old| old.priority == priority && old.permissions == wanted);
        if priority >= actor_priority && !cosmetic {
            self.notice(actor, "Tu ne peux gérer que des rôles dont la priorité est inférieure à la tienne.").await;
            return;
        }
        match (&existing, is_new) {
            (Some(_), true) => {
                self.notice(actor, "Un rôle porte déjà ce nom interne.").await;
                return;
            }
            (None, false) => {
                self.notice(actor, "Ce rôle n'existe plus.").await;
                return;
            }
            _ => {}
        }
        if existing.is_none() && self.groups.groups.len() >= MAX_GROUPS {
            self.notice(actor, &format!("Limite atteinte : {MAX_GROUPS} rôles au plus.")).await;
            return;
        }
        if let Some(old) = &existing {
            if old.priority >= actor_priority && !cosmetic {
                self.notice(actor, "Ce rôle est égal ou supérieur au tien : tu ne peux pas le modifier.").await;
                return;
            }
        }
        // Pas d'escalade : seules des permissions qu'on possède soi-même peuvent être ajoutées ou retirées.
        let wanted_x = expand(&wanted);
        let old_x = existing.as_ref().map(|g| expand(&g.permissions)).unwrap_or_default();
        let changed: BTreeSet<&String> = wanted_x.symmetric_difference(&old_x).collect();
        if let Some(p) = changed.into_iter().find(|p| !actor_perms.contains(*p)) {
            self.notice(actor, &format!("Tu ne peux pas accorder ni retirer la permission « {p} » : tu ne l'as pas toi-même.")).await;
            return;
        }
        if wanted.contains("*") && !actor_perms.is_superset(&full_permissions()) {
            self.notice(actor, "Seul un rôle qui a toutes les permissions peut en créer un autre.").await;
            return;
        }
        let group = Group { name: name.to_string(), display, color: color.to_lowercase(), priority, permissions: wanted };
        match self.groups.groups.iter_mut().find(|g| g.name == name) {
            Some(slot) => *slot = group.clone(),
            None => self.groups.groups.push(group.clone()),
        }
        slog!("{actor_nick} {} le rôle « {name} »", if is_new { "crée" } else { "modifie" });
        let saved = self.save_groups();
        self.warn_if_unsaved(actor, saved, "les rôles").await;
        self.broadcast(&Control::GroupAdded(GroupInfo { name: group.name.clone(), display: group.display.clone(), color: group.color.clone(), priority: group.priority }), None, None).await;
        self.broadcast_to_admins(perm::MANAGE_GROUPS, &Control::GroupPerms { name: group.name.clone(), permissions: group.permissions.iter().cloned().collect() }).await;
        self.recompute_rights().await;
    }

    pub(crate) async fn admin_group_delete(&mut self, actor: u32, name: &str) {
        let Some((actor_nick, actor_perms, actor_priority)) = self.actor(actor) else { return };
        if !actor_perms.contains(perm::MANAGE_GROUPS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les rôles.").await;
            return;
        }
        let Some(group) = self.groups.get(name).cloned() else {
            self.notice(actor, "Ce rôle n'existe plus.").await;
            return;
        };
        if group.priority >= actor_priority {
            self.notice(actor, "Ce rôle est égal ou supérieur au tien : tu ne peux pas le supprimer.").await;
            return;
        }
        let used: Vec<String> = self.channels.values().filter(|c| c.allowed_groups.iter().any(|g| g == name)).map(|c| format!("« {} »", c.name)).collect();
        if !used.is_empty() {
            self.notice(actor, &format!("Ce rôle réserve encore des salons ({}) : modifie-les d'abord, sinon ils deviendraient publics.", used.join(", "))).await;
            return;
        }
        let rest_full = self.groups.groups.iter().any(|g| g.name != name && (g.permissions.contains("*") || expand(&g.permissions).is_superset(&full_permissions())));
        if !rest_full {
            self.notice(actor, "Il doit rester au moins un rôle administrateur.").await;
            return;
        }
        self.groups.groups.retain(|g| g.name != name);
        let members = self.identities.remove_group(name);
        if let Err(e) = self.identities.save() {
            slog!("ATTENTION : retrait du rôle supprimé non enregistré sur disque : {e}");
        }
        slog!("{actor_nick} supprime le rôle « {name} » ({members} membre(s) concerné(s))");
        let saved = self.save_groups();
        self.warn_if_unsaved(actor, saved, "les rôles").await;
        self.broadcast(&Control::GroupRemoved { name: name.to_string() }, None, None).await;
        self.recompute_rights().await;
    }

    /// Après une modification de rôle : recalcule les droits de chaque utilisateur connecté et prévient ceux qui changent.
    pub(crate) async fn recompute_rights(&mut self) {
        let sessions: Vec<(u32, [u8; 32])> = self.peers.iter().filter_map(|(s, p)| p.active().map(|u| (*s, u.identity))).collect();
        let mut seen: HashSet<u32> = HashSet::new();
        for (session, identity) in sessions {
            let all = self.identities.get(&identity).map(|r| r.groups.clone()).unwrap_or_default();
            let groups = self.groups.known(&all);
            let perms = self.groups.permissions_of(&groups);
            let priority = self.groups.priority_of(&groups);
            let (groups_changed, rights_changed) = match self.peers.get_mut(&session).map(|p| &mut p.state) {
                Some(State::Active(u)) => {
                    let gc = u.groups != groups;
                    let rc = gc || u.perms != perms || u.priority != priority;
                    u.groups = groups.clone();
                    u.perms = perms.clone();
                    u.priority = priority;
                    (gc, rc)
                }
                _ => continue,
            };
            if rights_changed && seen.insert(session) {
                self.queue(session, &Control::YouAre { groups: groups.clone(), permissions: perms.into_iter().collect() }).await;
                self.send_admin_details(session).await;
            }
            if groups_changed {
                self.broadcast(&Control::UserGroups { session, groups }, None, None).await;
            }
        }
        self.close_extra_connections().await;
    }
}
