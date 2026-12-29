//! Modération de masse : déplacer des utilisateurs de force, et réduire au silence une personne, un salon ou un rôle.
//!
//! Règles communes : il faut la permission (« move_users » / « mute_users »), et on n'agit que sur des utilisateurs de
//! priorité **strictement inférieure** à la sienne (on peut toujours agir sur soi pour un déplacement). Pour un salon ou un
//! rôle, ceux qui sont de rang égal ou supérieur, et l'administrateur lui-même, sont simplement laissés de côté.
//! La mise au silence se retient par identité (elle survit à une reconnexion) mais pas à un redémarrage du serveur.

use riftcom_protocol::{perm, Control, SilenceTarget, MAX_MOVE_USERS};

use crate::Server;

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Server {
    /// Déplace ces utilisateurs dans `channel`, sans tenir compte de mot de passe, de rôle requis ni de places.
    pub(crate) async fn admin_move_users(&mut self, actor: u32, sessions: Vec<u32>, channel: u32) {
        let sessions = sessions.into_iter().take(MAX_MOVE_USERS).collect();
        self.move_sessions(actor, sessions, channel).await;
    }

    /// Déplace tous les membres connectés d'un rôle (hors soi-même) dans `channel`.
    pub(crate) async fn admin_move_group(&mut self, actor: u32, group: &str, channel: u32) {
        let Some((_, perms, _)) = self.actor(actor) else { return };
        if !perms.contains(perm::MOVE_USERS) {
            self.notice(actor, "Tu n'as pas la permission de déplacer des utilisateurs.").await;
            return;
        }
        let Some(display) = self.groups.get(group).map(|g| g.display.clone()) else {
            self.notice(actor, "Ce rôle n'existe pas.").await;
            return;
        };
        let mut sessions: Vec<u32> = self.peers.iter().filter(|(s, p)| **s != actor && p.active().is_some_and(|u| u.groups.iter().any(|g| g == group))).map(|(s, _)| *s).collect();
        sessions.sort_unstable();
        if sessions.is_empty() {
            self.notice(actor, &format!("Personne n'est connecté avec le rôle « {display} ».")).await;
            return;
        }
        self.move_sessions(actor, sessions, channel).await;
    }

    async fn move_sessions(&mut self, actor: u32, sessions: Vec<u32>, channel: u32) {
        let Some((actor_nick, perms, actor_priority)) = self.actor(actor) else { return };
        if !perms.contains(perm::MOVE_USERS) {
            self.notice(actor, "Tu n'as pas la permission de déplacer des utilisateurs.").await;
            return;
        }
        let Some(name) = self.channels.get(&channel).map(|c| c.name.clone()) else {
            self.notice(actor, "Ce salon n'existe pas.").await;
            return;
        };
        let mut seen = std::collections::BTreeSet::new();
        let (mut moved, mut refused, mut already) = (Vec::new(), 0usize, 0usize);
        for s in sessions {
            if !seen.insert(s) {
                continue;
            }
            let Some(u) = self.peers.get(&s).and_then(|p| p.active()) else { continue };
            if s != actor && u.priority >= actor_priority {
                refused += 1;
            } else if u.channel == channel {
                already += 1;
            } else {
                moved.push((s, u.nick.clone(), u.channel));
            }
        }
        for (s, nick, from) in &moved {
            if let Some(u) = self.peers.get_mut(s).and_then(|p| match &mut p.state {
                crate::State::Active(u) => Some(u),
                _ => None,
            }) {
                u.channel = channel;
            }
            slog!("{actor_nick} déplace {nick} : « {} » → « {name} »", self.channel_name(*from));
            self.broadcast(&Control::UserMoved { session: *s, channel }, None, None).await;
            if *s != actor {
                self.notice(*s, &format!("{actor_nick} t'a déplacé dans « {name} ».")).await;
            }
        }
        let mut parts = vec![format!("{} dans « {name} »", plural(moved.len(), "personne déplacée", "personnes déplacées"))];
        if already > 0 {
            parts.push(format!("{already} y étai{} déjà", if already == 1 { "t" } else { "ent" }));
        }
        if refused > 0 {
            parts.push(format!("{} (rôle égal ou supérieur au tien)", plural(refused, "ignorée", "ignorées")));
        }
        self.notice(actor, &parts.join(" ; ")).await;
    }

    /// Réduit au silence (ou rétablit) une personne, les occupants d'un salon ou les membres d'un rôle.
    pub(crate) async fn admin_silence(&mut self, actor: u32, target: SilenceTarget, on: bool) {
        let Some((actor_nick, perms, actor_priority)) = self.actor(actor) else { return };
        if !perms.contains(perm::MUTE_USERS) {
            self.notice(actor, "Tu n'as pas la permission de réduire des utilisateurs au silence.").await;
            return;
        }
        let (label, candidates): (String, Vec<u32>) = match &target {
            SilenceTarget::User(s) => {
                let Some(u) = self.peers.get(s).and_then(|p| p.active()) else {
                    self.notice(actor, "Cet utilisateur n'est plus connecté.").await;
                    return;
                };
                if *s == actor {
                    self.notice(actor, "Tu ne peux pas faire ça sur toi-même.").await;
                    return;
                }
                (u.nick.clone(), vec![*s])
            }
            SilenceTarget::Channel(c) => {
                let Some(name) = self.channels.get(c).map(|c| c.name.clone()) else {
                    self.notice(actor, "Ce salon n'existe pas.").await;
                    return;
                };
                let v = self.peers.iter().filter(|(_, p)| p.active().is_some_and(|u| u.channel == *c)).map(|(s, _)| *s).collect();
                (format!("le salon « {name} »"), v)
            }
            SilenceTarget::Group(g) => {
                let Some(display) = self.groups.get(g).map(|x| x.display.clone()) else {
                    self.notice(actor, "Ce rôle n'existe pas.").await;
                    return;
                };
                let v = self.peers.iter().filter(|(_, p)| p.active().is_some_and(|u| u.groups.contains(g))).map(|(s, _)| *s).collect();
                (format!("le rôle « {display} »"), v)
            }
        };
        let single = matches!(target, SilenceTarget::User(_));
        let (mut changed, mut skipped, mut unchanged) = (0usize, 0usize, 0usize);
        for s in candidates {
            if s == actor {
                continue; // jamais soi-même dans un lot
            }
            let Some(u) = self.peers.get(&s).and_then(|p| p.active()) else { continue };
            if u.priority >= actor_priority {
                skipped += 1;
                continue;
            }
            if u.silenced == on {
                unchanged += 1;
                continue;
            }
            let (identity, nick) = (u.identity, u.nick.clone());
            if on {
                self.silenced.insert(identity);
            } else {
                self.silenced.remove(&identity);
            }
            slog!("{actor_nick} {} {nick}", if on { "réduit au silence" } else { "rend la parole à" });
            for session in self.sessions_of(&identity) {
                if let Some(crate::State::Active(u)) = self.peers.get_mut(&session).map(|p| &mut p.state) {
                    u.silenced = on;
                }
                self.broadcast(&Control::Silenced { session, on }, None, None).await;
            }
            let msg = if on { format!("{actor_nick} t'a réduit au silence : on ne t'entend plus.") } else { format!("{actor_nick} t'a rendu la parole.") };
            self.notice(s, &msg).await;
            changed += 1;
        }
        let verb = if on { "réduit au silence" } else { "rendu la parole" };
        let text = if single {
            if skipped > 0 {
                "Son rôle est égal ou supérieur au tien.".to_string()
            } else if unchanged > 0 {
                format!("{label} était déjà {}.", if on { "réduit au silence" } else { "libre de parler" })
            } else {
                format!("{label} : {verb}.")
            }
        } else {
            let mut t = format!("{label} : {} ({verb})", plural(changed, "personne", "personnes"));
            if skipped > 0 {
                t.push_str(&format!(" ; {} (rôle égal ou supérieur au tien)", plural(skipped, "ignorée", "ignorées")));
            }
            t.push('.');
            t
        };
        self.notice(actor, &text).await;
    }
}


// ------------------------------------------------------------------ liste des bannis

impl Server {
    /// Envoie la liste des bannis (les plus récents d'abord) à qui a la permission « ban ».
    pub(crate) async fn send_ban_list(&mut self, session: u32) {
        let Some((_, perms, _)) = self.actor(session) else { return };
        if !perms.contains(perm::BAN) {
            self.notice(session, "Tu n'as pas la permission de voir les bannissements.").await;
            return;
        }
        let mut entries: Vec<riftcom_protocol::BanEntry> = self
            .identities
            .banned()
            .into_iter()
            .filter_map(|(key, r)| {
                let b = r.ban.as_ref()?;
                Some(riftcom_protocol::BanEntry { uid: self.identity.user_id(&key), nick: r.effective_nick().to_string(), reason: b.reason.clone(), by: b.by.clone(), at: b.at })
            })
            .collect();
        entries.sort_by(|a, b| b.at.cmp(&a.at));
        entries.truncate(riftcom_protocol::MAX_BAN_LIST);
        if let Some(p) = self.peers.get_mut(&session) {
            for e in entries {
                p.ctl_tx.push(Control::BanEntry(e).encode());
            }
            p.ctl_tx.push(Control::BanListEnd.encode());
        }
        self.flush(session).await;
    }

    /// Lève le bannissement d'une personne ; renvoie ensuite la liste à jour à l'administrateur.
    pub(crate) async fn admin_unban(&mut self, session: u32, uid: u64) {
        let Some((actor_nick, perms, _)) = self.actor(session) else { return };
        if !perms.contains(perm::BAN) {
            self.notice(session, "Tu n'as pas la permission de lever un bannissement.").await;
            return;
        }
        let found = self.identities.banned().into_iter().find(|(k, _)| self.identity.user_id(k) == uid).map(|(k, r)| (k, r.effective_nick().to_string()));
        let Some((key, nick)) = found else {
            self.notice(session, "Cette personne n'est pas (ou plus) bannie.").await;
            self.send_ban_list(session).await;
            return;
        };
        self.identities.entry(&key).ban = None;
        if let Err(e) = self.identities.save() {
            slog!("ATTENTION : débannissement non enregistré sur disque : {e}");
            self.notice(session, "Débannissement appliqué, mais non enregistré sur le disque du serveur : il reviendra au prochain redémarrage.").await;
        }
        slog!("{actor_nick} lève le bannissement de {nick}");
        self.notice(session, &format!("{nick} n'est plus banni.")).await;
        self.send_ban_list(session).await;
    }
}
