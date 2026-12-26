//! Fonctions d'administration pensées pour l'automatisation (« API ») et pour l'écran Admin Node :
//! création de clés de privilège, export et import de la liste des salons en JSON.
//!
//! Il n'y a pas de seconde porte d'entrée : une personne, ou un programme (`riftcom-ctl`), se connecte comme n'importe
//! quel client, avec sa propre identité, et ses droits viennent de ses rôles. Un programme obtient le rôle `api` avec
//! une clé de privilège, comme n'importe qui obtient un rôle.
//!
//! Règles (vérifiées ici) :
//! - **Clé de privilège** : permission `manage_groups`, et uniquement pour un rôle de priorité **strictement inférieure** à
//!   la sienne (un administrateur ne fabrique donc pas de clé « admin » : celle-là vient de la console du serveur).
//!   Le serveur ne garde que l'empreinte de la clé ; elle n'est montrée qu'à celui qui l'a demandée, une seule fois.
//! - **Export** : permission `manage_channels`. Les mots de passe de salon ne sont inclus (hachés) que si on le demande.
//! - **Import** : permission `manage_channels`. Tout ou rien : le fichier est vérifié en entier avant la moindre
//!   modification. Les salons sont reconnus à leur nom (chemin Parent › Enfant), les occupants d'un salon supprimé vont
//!   dans le salon d'arrivée, et un salon sans mot de passe dans le fichier garde le sien.

use std::collections::{BTreeMap, HashMap, HashSet};

use riftcom_protocol::{perm, Control, Secret, DOC_CHANNELS, DOC_CHUNK, MAX_CHANNELS, MAX_DOC};

use crate::channels::{self, ChannelSpec, ImportChannel, ImportFile};
use crate::{Server, State};

/// Réception d'un document en cours (un seul à la fois par personne).
pub(crate) struct DocIn {
    replace: bool,
    size: usize,
    buf: Vec<u8>,
}

/// Résultat d'une vérification d'import : le nouvel état complet, prêt à être appliqué.
pub(crate) struct ImportPlan {
    channels: BTreeMap<u32, ChannelSpec>,
    order: Vec<u32>,
    default: u32,
    next_id: u32,
    created: usize,
    updated: usize,
    removed: Vec<u32>,
    touched: Vec<u32>,
}

impl ImportPlan {
    pub(crate) fn summary(&self) -> String {
        format!("{} salon(s) créé(s), {} mis à jour, {} supprimé(s).", self.created, self.updated, self.removed.len())
    }
}

struct Planner<'a> {
    server: &'a Server,
    channels: BTreeMap<u32, ChannelSpec>,
    used: HashSet<u32>,
    order: Vec<u32>,
    next_id: u32,
    created: usize,
    updated: usize,
    touched: Vec<u32>,
    file_ids: HashMap<u32, u32>,
    default_flag: Option<u32>,
}

impl Planner<'_> {
    fn walk(&mut self, nodes: &[ImportChannel], parent: Option<u32>, path: &str) -> Result<(), String> {
        for node in nodes {
            let here = if path.is_empty() { node.name.clone() } else { format!("{path} › {}", node.name) };
            if let Some(g) = node.groups.iter().find(|g| self.server.groups.get(g).is_none()) {
                return Err(format!("salon « {here} » : le rôle « {g} » n'existe pas"));
            }
            let mut groups: Vec<String> = Vec::new();
            for g in &node.groups {
                if !groups.contains(g) {
                    groups.push(g.clone());
                }
            }
            let existing = self.server.order.iter().copied().find(|id| !self.used.contains(id) && self.server.channels.get(id).is_some_and(|c| c.parent == parent && c.name == node.name));
            let id = match existing {
                Some(id) => {
                    self.used.insert(id);
                    let spec = self.channels.get_mut(&id).expect("salon existant");
                    let new_password = node.password.as_ref().map(|p| if channels::is_hashed(p) { p.clone() } else { channels::hash_password(&p.0) });
                    let changed = spec.max_users != node.max_users || spec.bitrate_kbps != node.bitrate_kbps || spec.allowed_groups != groups || new_password.as_ref().is_some_and(|p| !same_secret(spec.password.as_ref(), p, node.password.as_ref()));
                    spec.max_users = node.max_users;
                    spec.bitrate_kbps = node.bitrate_kbps;
                    spec.allowed_groups = groups;
                    if let Some(p) = new_password {
                        spec.password = Some(p);
                    }
                    if changed {
                        self.updated += 1;
                        self.touched.push(id);
                    }
                    id
                }
                None => {
                    let id = self.next_id;
                    self.next_id = id.saturating_add(1);
                    let password = node.password.as_ref().map(|p| if channels::is_hashed(p) { p.clone() } else { channels::hash_password(&p.0) });
                    self.channels.insert(id, ChannelSpec { id, parent, max_users: node.max_users, bitrate_kbps: node.bitrate_kbps, name: node.name.clone(), password, allowed_groups: groups });
                    self.created += 1;
                    self.touched.push(id);
                    id
                }
            };
            self.order.push(id);
            if let Some(f) = node.file_id {
                self.file_ids.insert(f, id);
            }
            if node.default {
                self.default_flag = Some(id);
            }
            self.walk(&node.children, Some(id), &here)?;
        }
        Ok(())
    }
}

/// Un mot de passe défini dans le fichier est « inchangé » s'il correspond à l'actuel (en clair : on le vérifie ; haché : égalité).
fn same_secret(current: Option<&Secret>, new_hashed: &Secret, given: Option<&Secret>) -> bool {
    match (current, given) {
        (Some(cur), Some(g)) if !channels::is_hashed(g) => channels::verify_password(cur, &g.0),
        (Some(cur), _) => cur.0 == new_hashed.0,
        _ => false,
    }
}

impl Server {
    /// Calcule, sans rien modifier, ce que donnerait l'import de ce fichier.
    pub(crate) fn plan_import(&self, file: &ImportFile, replace: bool) -> Result<ImportPlan, String> {
        let mut pl = Planner {
            server: self,
            channels: self.channels.clone(),
            used: HashSet::new(),
            order: Vec::new(),
            next_id: self.next_channel_id,
            created: 0,
            updated: 0,
            touched: Vec::new(),
            file_ids: HashMap::new(),
            default_flag: None,
        };
        pl.walk(&file.roots, None, "")?;
        let unmatched: Vec<u32> = self.order.iter().copied().filter(|id| !pl.used.contains(id)).collect();
        let mut removed = Vec::new();
        if replace {
            for id in &unmatched {
                pl.channels.remove(id);
            }
            removed = unmatched;
        } else {
            pl.order.extend(unmatched); // conservés, dans leur ordre actuel (leurs parents sont déjà placés)
        }
        if pl.channels.len() > MAX_CHANNELS {
            return Err(format!("trop de salons après l'import ({} ; maximum {MAX_CHANNELS})", pl.channels.len()));
        }
        let default = pl
            .default_flag
            .or_else(|| file.default_file_id.and_then(|f| pl.file_ids.get(&f).copied()))
            .or_else(|| pl.channels.contains_key(&self.default_channel).then_some(self.default_channel))
            .or_else(|| pl.order.first().copied())
            .ok_or("aucun salon")?;
        if pl.channels.get(&default).is_some_and(|c| c.password.is_some()) {
            return Err(format!("le salon d'arrivée (« {} ») ne peut pas être protégé par un mot de passe", pl.channels[&default].name));
        }
        Ok(ImportPlan { channels: pl.channels, order: pl.order, default, next_id: pl.next_id, created: pl.created, updated: pl.updated, removed, touched: pl.touched })
    }

    // ------------------------------------------------------------ clés de privilège

    pub(crate) async fn token_create(&mut self, actor: u32, group: &str) {
        let Some((nick, perms, priority)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_GROUPS) {
            self.notice(actor, "Tu n'as pas la permission de créer des clés de privilège.").await;
            return;
        }
        let Some(g) = self.groups.get(group).cloned() else {
            self.notice(actor, "Ce rôle n'existe pas.").await;
            return;
        };
        if g.priority >= priority {
            self.notice(actor, "Tu ne peux créer une clé que pour un rôle inférieur au tien.").await;
            return;
        }
        match self.tokens.create(&g.name) {
            Ok(token) => {
                slog!("{nick} crée une clé de privilège pour le rôle « {} »", g.name);
                self.queue(actor, &Control::TokenCreated { group: g.name, token: Secret(token) }).await;
            }
            Err(e) => {
                slog!("ATTENTION : clé de privilège non enregistrée sur disque : {e}");
                self.notice(actor, "La clé n'a pas pu être enregistrée sur le disque du serveur.").await;
            }
        }
    }

    // ------------------------------------------------------------ export / import des salons

    pub(crate) async fn channels_export(&mut self, actor: u32, passwords: bool) {
        let Some((nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.notice(actor, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let text = channels::to_json_export(&self.channels_config(), passwords);
        if text.len() > MAX_DOC {
            self.notice(actor, "La liste des salons est trop volumineuse pour être exportée.").await;
            return;
        }
        slog!("{nick} exporte la liste des salons{}", if passwords { " (avec les mots de passe hachés)" } else { "" });
        if let Some(p) = self.peers.get_mut(&actor) {
            p.ctl_tx.push(Control::DocBegin { kind: DOC_CHANNELS, size: text.len() as u32 }.encode());
            for chunk in text.as_bytes().chunks(DOC_CHUNK) {
                p.ctl_tx.push(Control::DocChunk { data: chunk.to_vec() }.encode());
            }
        }
        self.flush(actor).await;
    }

    pub(crate) async fn channels_import_begin(&mut self, actor: u32, size: u32, replace: bool) {
        let Some((_, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.import_result(actor, false, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let size = size as usize;
        if size == 0 || size > MAX_DOC {
            self.import_result(actor, false, &format!("Fichier refusé : de 1 octet à {} Ko attendus.", MAX_DOC / 1024)).await;
            return;
        }
        if let Some(Some(u)) = self.peers.get_mut(&actor).map(|p| match &mut p.state {
            State::Active(u) => Some(u),
            _ => None,
        }) {
            u.doc_in = Some(DocIn { replace, size, buf: Vec::with_capacity(size) });
        }
    }

    pub(crate) async fn doc_chunk(&mut self, actor: u32, data: Vec<u8>) {
        let done = {
            let Some(State::Active(u)) = self.peers.get_mut(&actor).map(|p| &mut p.state) else { return };
            let Some(d) = u.doc_in.as_mut() else { return };
            d.buf.extend_from_slice(&data);
            if d.buf.len() > d.size {
                u.doc_in = None;
                Some(Err(()))
            } else if d.buf.len() == d.size {
                u.doc_in.take().map(|d| Ok(d))
            } else {
                None
            }
        };
        match done {
            None => {}
            Some(Err(())) => self.import_result(actor, false, "Fichier refusé : plus de données que prévu.").await,
            Some(Ok(d)) => match String::from_utf8(d.buf) {
                Ok(text) => self.channels_import_apply(actor, &text, d.replace).await,
                Err(_) => self.import_result(actor, false, "Fichier refusé : ce n'est pas du texte UTF-8.").await,
            },
        }
    }

    async fn import_result(&mut self, actor: u32, ok: bool, text: &str) {
        self.queue(actor, &Control::ChannelsImportResult { ok, text: text.to_string() }).await;
    }

    async fn channels_import_apply(&mut self, actor: u32, text: &str, replace: bool) {
        let Some((nick, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MANAGE_CHANNELS) {
            self.import_result(actor, false, "Tu n'as pas la permission de gérer les salons.").await;
            return;
        }
        let plan = channels::parse_import(text).and_then(|f| self.plan_import(&f, replace));
        let plan = match plan {
            Ok(p) => p,
            Err(e) => {
                slog!("{nick} : import des salons refusé ({e})");
                self.import_result(actor, false, &format!("Import refusé, rien n'a été modifié : {e}")).await;
                return;
            }
        };
        let default = plan.default;
        let moved: Vec<u32> = self
            .peers
            .iter_mut()
            .filter_map(|(s, p)| match &mut p.state {
                State::Active(u) if plan.removed.contains(&u.channel) => {
                    u.channel = default;
                    Some(*s)
                }
                _ => None,
            })
            .collect();
        let summary = plan.summary();
        self.channels = plan.channels;
        self.order = plan.order;
        self.default_channel = plan.default;
        self.next_channel_id = plan.next_id;
        slog!("{nick} importe une liste de salons ({}) : {summary}", if replace { "remplacement" } else { "fusion" });
        let saved = self.save_channels();
        self.warn_if_unsaved(actor, saved, "les salons").await;
        for id in &plan.removed {
            self.broadcast(&Control::ChannelRemoved { id: *id }, None, None).await;
        }
        for s in moved {
            self.broadcast(&Control::UserMoved { session: s, channel: default }, None, None).await;
        }
        self.broadcast_channel_tree().await;
        for id in &plan.touched {
            let groups = self.channels.get(id).map(|c| c.allowed_groups.clone()).unwrap_or_default();
            self.broadcast_to_admins(perm::MANAGE_CHANNELS, &Control::ChannelAccess { id: *id, groups }).await;
        }
        self.import_result(actor, true, &summary).await;
    }
}
