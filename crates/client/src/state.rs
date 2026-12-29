//! Modèle local de ce que le serveur annonce : salons, utilisateurs, chat.
//! Il est mis à jour uniquement par les messages de contrôle du serveur (`apply`),
//! et chaque changement produit un `Event` que l'interface peut afficher.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use riftcom_protocol::{avatar_hash, ServerProfile, BanEntry, sniff_image, AvatarHash, ChannelInfo, Control, GroupInfo, UserInfo, NO_PARENT};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub session: u32,
    pub nick: String,
    pub channel: u32,
    /// Secondes Unix (heure du serveur).
    pub at: u64,
    pub text: String,
}

/// Message privé reçu. `uid` : identifiant stable de l'expéditeur (0 s'il n'est plus dans la liste).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateMessage {
    pub session: u32,
    pub uid: u64,
    pub nick: String,
    pub at: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// L'état initial est complet : salons et utilisateurs connus.
    Synced,
    ChannelsChanged,
    UserJoined { session: u32, nick: String, channel: u32 },
    UserLeft { session: u32, nick: String },
    UserMoved { session: u32, nick: String, channel: u32 },
    UserState { session: u32, nick: String, muted: bool, deafened: bool },
    /// Un administrateur a réduit cet utilisateur au silence (`on`) ou lui a rendu la parole.
    UserSilenced { session: u32, nick: String, on: bool },
    /// Cette personne a coupé (ou rétabli) ton son chez elle.
    MutedByUser { session: u32, nick: String, on: bool },
    Chat(ChatMessage),
    Private(PrivateMessage),
    Notice(String),
    /// Rôles ou permissions modifiés (définitions, les miens, ceux d'un utilisateur).
    RolesChanged,
    UserRenamed { session: u32, old: String, nick: String },
    /// L'avatar de cet utilisateur a changé (`hash` : `None` = plus d'avatar). L'image se demande avec `Session::request_avatar`.
    AvatarChanged { session: u32, hash: Option<AvatarHash> },
    /// Une image d'avatar demandée est arrivée, complète et vérifiée.
    AvatarReceived { hash: AvatarHash, data: Vec<u8> },
    /// La clé de privilège demandée est créée (en clair : à transmettre, elle ne sera plus affichée).
    TokenCreated { group: String, token: String },
    /// La liste des salons demandée est arrivée, au format JSON.
    ChannelsExported { json: String },
    /// Résultat d'une liste de salons envoyée au serveur.
    ChannelsImported { ok: bool, text: String },
    /// La liste des bannis a été reçue (ou mise à jour) : voir `ServerState::bans`.
    BansChanged,
    /// Quelqu'un a modifié le message d'arrivée (reçu seulement si j'ai « edit_welcome »).
    WelcomeChanged,
    /// Le serveur a changé de nom, d'icône, de bannière ou de nombre de places.
    ServerProfileChanged,
    /// Le serveur t'a exclu ; `banned` : définitivement. La session est terminée.
    Kicked { reason: String, banned: bool },
}

#[derive(Debug, Clone, Default)]
pub struct ServerState {
    /// Notre propre session (connue une fois `Synced` reçu).
    pub me: u32,
    pub synced: bool,
    pub channels: BTreeMap<u32, ChannelInfo>,
    pub users: BTreeMap<u32, UserInfo>,
    /// Rôles définis par le serveur.
    pub groups: BTreeMap<String, GroupInfo>,
    /// Mes rôles et mes permissions (« kick », « ban »…).
    pub my_groups: Vec<String>,
    pub my_permissions: BTreeSet<String>,
    /// Version du logiciel du serveur (vide tant qu'elle n'est pas reçue, ou pour un serveur qui ne l'annonce pas).
    pub server_version: String,
    /// Message d'arrivée : (dans une fenêtre ?, texte). `None` : serveur qui ne connaît pas cette fonction (avant 0.30.0).
    pub welcome: Option<(bool, String)>,
    /// Présentation du serveur ; `None` : serveur antérieur à la 0.33.0.
    pub server_profile: Option<ServerProfile>,
    /// Permissions de chaque rôle (reçues seulement si j'ai « manage_groups »).
    pub group_perms: BTreeMap<String, Vec<String>>,
    /// Rôles autorisés dans chaque salon réservé (reçus seulement si j'ai « manage_channels »).
    pub channel_access: BTreeMap<u32, Vec<String>>,
    /// Sessions réduites au silence par un administrateur.
    pub silenced: BTreeSet<u32>,
    /// Sessions qui ont coupé mon son chez elles.
    pub muted_by: BTreeSet<u32>,
    /// Document en cours de réception (type, taille annoncée, octets reçus).
    incoming_doc: Option<(u8, usize, Vec<u8>)>,
    /// Empreinte de l'avatar de chaque utilisateur qui en a un.
    pub avatars: BTreeMap<u32, AvatarHash>,
    /// Image d'avatar en cours de réception : (empreinte annoncée, taille annoncée, octets reçus).
    /// Bannis (reçus à la demande, avec la permission « ban »).
    pub bans: Vec<BanEntry>,
    bans_incoming: Vec<BanEntry>,
    pub incoming_avatar: Option<(AvatarHash, usize, Vec<u8>)>,
}

impl ServerState {
    pub fn nick_of(&self, session: u32) -> String {
        self.users.get(&session).map(|u| u.nick.clone()).unwrap_or_else(|| "?".into())
    }

    /// Identifiant stable de l'utilisateur de cette session (0 si inconnu).
    pub fn uid_of(&self, session: u32) -> u64 {
        self.users.get(&session).map_or(0, |u| u.uid)
    }

    /// Session actuelle d'une personne, si elle est connectée.
    pub fn session_of_uid(&self, uid: u64) -> Option<u32> {
        self.users.values().find(|u| u.uid == uid).map(|u| u.session)
    }

    pub fn channel_name(&self, id: u32) -> String {
        self.channels.get(&id).map(|c| c.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    pub fn can(&self, permission: &str) -> bool {
        self.my_permissions.contains(permission)
    }

    /// Rang le plus haut parmi ces rôles (0 sans rôle).
    pub fn priority_of(&self, names: &[String]) -> u16 {
        names.iter().filter_map(|n| self.groups.get(n)).map(|g| g.priority).max().unwrap_or(0)
    }

    pub fn my_priority(&self) -> u16 {
        self.priority_of(&self.my_groups)
    }

    pub fn current_channel(&self) -> Option<u32> {
        self.users.get(&self.me).map(|u| u.channel)
    }

    pub fn users_in(&self, channel: u32) -> Vec<&UserInfo> {
        let mut v: Vec<&UserInfo> = self.users.values().filter(|u| u.channel == channel).collect();
        v.sort_by_key(|u| u.nick.to_lowercase());
        v
    }

    /// Salons enfants de `parent` (`None` = racine), dans l'ordre voulu par l'administrateur (puis par numéro).
    pub fn children(&self, parent: Option<u32>) -> Vec<&ChannelInfo> {
        let want = parent.unwrap_or(NO_PARENT);
        let mut v: Vec<&ChannelInfo> = self.channels.values().filter(|c| c.parent == want).collect();
        v.sort_by_key(|c| (c.position, c.id));
        v
    }

    /// Applique un message du serveur ; renvoie l'événement à signaler à l'interface, s'il y en a un.
    pub fn apply(&mut self, c: Control) -> Option<Event> {
        match c {
            Control::ChannelAdded(ch) => {
                self.channels.insert(ch.id, ch);
                Some(Event::ChannelsChanged)
            }
            Control::ChannelRemoved { id } => {
                self.channel_access.remove(&id);
                self.channels.remove(&id).map(|_| Event::ChannelsChanged)
            }
            Control::MutedBy { session, on } => {
                if on {
                    self.muted_by.insert(session);
                } else {
                    self.muted_by.remove(&session);
                }
                let nick = self.nick_of(session);
                Some(Event::MutedByUser { session, nick, on })
            }
            Control::Silenced { session, on } => {
                if on {
                    self.silenced.insert(session);
                } else {
                    self.silenced.remove(&session);
                }
                let nick = self.nick_of(session);
                Some(Event::UserSilenced { session, nick, on })
            }
            Control::ChannelAccess { id, groups } => {
                if groups.is_empty() {
                    self.channel_access.remove(&id);
                } else {
                    self.channel_access.insert(id, groups);
                }
                Some(Event::ChannelsChanged)
            }
            Control::GroupRemoved { name } => {
                self.group_perms.remove(&name);
                self.groups.remove(&name).map(|_| Event::RolesChanged)
            }
            Control::GroupPerms { name, permissions } => {
                self.group_perms.insert(name, permissions);
                Some(Event::RolesChanged)
            }
            Control::UserJoined(u) => {
                let ev = Event::UserJoined { session: u.session, nick: u.nick.clone(), channel: u.channel };
                self.users.insert(u.session, u);
                // Pendant l'état initial, pas un événement par utilisateur déjà présent.
                self.synced.then_some(ev)
            }
            Control::UserLeft { session } => {
                self.silenced.remove(&session);
                self.muted_by.remove(&session);
                self.avatars.remove(&session);
                self.users.remove(&session).map(|u| Event::UserLeft { session, nick: u.nick })
            }
            Control::UserMoved { session, channel } => {
                let u = self.users.get_mut(&session)?;
                u.channel = channel;
                Some(Event::UserMoved { session, nick: u.nick.clone(), channel })
            }
            Control::UserState { session, muted, deafened } => {
                let u = self.users.get_mut(&session)?;
                u.muted = muted;
                u.deafened = deafened;
                Some(Event::UserState { session, nick: u.nick.clone(), muted, deafened })
            }
            Control::Chat { session, channel, at, text } => {
                Some(Event::Chat(ChatMessage { session, nick: self.nick_of(session), channel, at, text }))
            }
            Control::Notice { text } => Some(Event::Notice(text)),
            Control::Welcome { popup, text } => {
                self.welcome = Some((popup, text));
                self.synced.then_some(Event::WelcomeChanged)
            }
            Control::ServerProfile(mut p) => {
                // Texte venu du serveur : revérifié avant d'être affiché ou ouvert.
                p.name = riftcom_protocol::sanitize_server_name(&p.name).unwrap_or_default();
                p.link = riftcom_protocol::sanitize_server_link(&p.link).unwrap_or_default();
                self.server_profile = Some(p);
                self.synced.then_some(Event::ServerProfileChanged)
            }
            Control::ServerInfo { version } => {
                self.server_version = version;
                None
            }
            Control::PrivateFrom { session, at, text } => {
                Some(Event::Private(PrivateMessage { session, uid: self.uid_of(session), nick: self.nick_of(session), at, text }))
            }
            Control::Synced { session } => {
                self.me = session;
                self.synced = true;
                Some(Event::Synced)
            }
            Control::GroupAdded(g) => {
                self.groups.insert(g.name.clone(), g);
                Some(Event::RolesChanged)
            }
            Control::YouAre { groups, permissions } => {
                self.my_groups = groups;
                self.my_permissions = permissions.into_iter().collect();
                Some(Event::RolesChanged)
            }
            Control::UserGroups { session, groups } => {
                let u = self.users.get_mut(&session)?;
                u.groups = groups;
                Some(Event::RolesChanged)
            }
            Control::BanEntry(e) => {
                self.bans_incoming.push(e);
                None
            }
            Control::BanListEnd => {
                self.bans = std::mem::take(&mut self.bans_incoming);
                Some(Event::BansChanged)
            }
            Control::TokenCreated { group, token } => Some(Event::TokenCreated { group, token: token.0 }),
            Control::ChannelsImportResult { ok, text } => Some(Event::ChannelsImported { ok, text }),
            Control::DocBegin { kind, size } => {
                let size = size as usize;
                self.incoming_doc = (kind == riftcom_protocol::DOC_CHANNELS && size > 0 && size <= riftcom_protocol::MAX_DOC).then(|| (kind, size, Vec::with_capacity(size)));
                None
            }
            Control::DocChunk { data } => {
                let (_, size, buf) = self.incoming_doc.as_mut()?;
                buf.extend_from_slice(&data);
                if buf.len() > *size {
                    self.incoming_doc = None;
                    return None;
                }
                if buf.len() < *size {
                    return None;
                }
                let (_, _, bytes) = self.incoming_doc.take()?;
                String::from_utf8(bytes).ok().map(|json| Event::ChannelsExported { json })
            }
            Control::UserAvatar { session, hash } => {
                let hash = (hash != riftcom_protocol::NO_AVATAR).then_some(hash);
                match hash {
                    Some(h) => self.avatars.insert(session, h),
                    None => self.avatars.remove(&session),
                };
                Some(Event::AvatarChanged { session, hash })
            }
            Control::AvatarData { hash, size } => {
                let size = size as usize;
                self.incoming_avatar = (size > 0 && size <= riftcom_protocol::MAX_BANNER).then(|| (hash, size, Vec::with_capacity(size)));
                None
            }
            Control::AvatarChunk { data } => {
                let (_, size, buf) = self.incoming_avatar.as_mut()?;
                buf.extend_from_slice(&data);
                if buf.len() > *size {
                    self.incoming_avatar = None;
                    return None;
                }
                if buf.len() < *size {
                    return None;
                }
                let (hash, _, data) = self.incoming_avatar.take()?;
                // On ne fait confiance ni au serveur ni au réseau : empreinte et type d'image sont revérifiés.
                (avatar_hash(&data) == hash && sniff_image(&data).is_some()).then_some(Event::AvatarReceived { hash, data })
            }
            Control::UserRenamed { session, nick } => {
                let u = self.users.get_mut(&session)?;
                let old = std::mem::replace(&mut u.nick, nick.clone());
                Some(Event::UserRenamed { session, old, nick })
            }
            Control::Kicked { reason, banned } => Some(Event::Kicked { reason, banned }),
            // Messages réservés au sens client -> serveur.
            Control::TokenCreate { .. }
            | Control::SetWelcome { .. }
            | Control::SetServerProfile { .. }
            | Control::ServerImageUpload { .. }
            | Control::ChannelsExportRequest { .. }
            | Control::ChannelsImportBegin { .. }
            | Control::SetChannel { .. }
            | Control::SetState { .. }
            | Control::Say { .. }
            | Control::Private { .. }
            | Control::Kick { .. }
            | Control::Ban { .. }
            | Control::Rename { .. }
            | Control::SetGroup { .. }
            | Control::ChannelSave { .. }
            | Control::ChannelMove { .. }
            | Control::ChannelDelete { .. }
            | Control::SetDefaultChannel { .. }
            | Control::MuteUser { .. }
            | Control::GroupSave { .. }
            | Control::GroupDelete { .. }
            | Control::MoveUsers { .. }
            | Control::MoveGroup { .. }
            | Control::BanListRequest
            | Control::Unban { .. }
            | Control::SetNick { .. }
            | Control::AvatarUpload { .. }
            | Control::AvatarRequest { .. }
            | Control::AvatarRemove { .. }
            | Control::Silence { .. }
            | Control::SetWhisper { .. } => None,
        }
    }

    /// Arborescence lisible, pour la console. `speaking` : sessions en train de parler.
    pub fn render_tree(&self, speaking: &HashSet<u32>) -> String {
        let mut out = String::new();
        self.render_level(None, 0, speaking, &mut out);
        out
    }

    fn render_level(&self, parent: Option<u32>, depth: usize, speaking: &HashSet<u32>, out: &mut String) {
        for ch in self.children(parent) {
            let users = self.users_in(ch.id);
            let mut load = if ch.max_users > 0 { format!(" ({}/{})", users.len(), ch.max_users) } else { String::new() };
            if ch.has_password {
                load.push_str(" [mot de passe]");
            }
            out.push_str(&format!("{}[{}] {}{}\n", "  ".repeat(depth), ch.id, ch.name, load));
            for u in users {
                let mut flags = String::new();
                if u.session == self.me {
                    flags.push_str(" (vous)");
                }
                if !u.groups.is_empty() {
                    flags.push_str(&format!(" <{}>", u.groups.join(",")));
                }
                if u.deafened {
                    flags.push_str(" [sourd]");
                } else if u.muted {
                    flags.push_str(" [muet]");
                }
                let talk = if speaking.contains(&u.session) { "*" } else { "-" };
                out.push_str(&format!("{}  {talk} {}{flags}\n", "  ".repeat(depth), u.nick));
            }
            self.render_level(Some(ch.id), depth + 1, speaking, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(id: u32, parent: u32, name: &str, max: u16) -> Control {
        Control::ChannelAdded(ChannelInfo { id, parent, name: name.into(), max_users: max, bitrate_kbps: 64, has_password: false, restricted: false, position: 0, is_default: false })
    }
    fn user(session: u32, nick: &str, channel: u32) -> Control {
        Control::UserJoined(UserInfo { session, uid: u64::from(session) + 1000, nick: nick.into(), channel, muted: false, deafened: false, groups: vec![] })
    }

    fn synced_state() -> ServerState {
        let mut s = ServerState::default();
        s.apply(ch(1, NO_PARENT, "Lobby", 0));
        s.apply(ch(3, NO_PARENT, "Jeux", 0));
        s.apply(ch(4, 3, "Équipe A", 5));
        s.apply(user(10, "alice", 1));
        s.apply(user(11, "bob", 4));
        assert_eq!(s.apply(Control::Synced { session: 10 }), Some(Event::Synced));
        s
    }

    #[test]
    fn initial_snapshot_is_silent_then_changes_emit_events() {
        let mut s = ServerState::default();
        assert_eq!(s.apply(user(10, "alice", 1)), None, "pas d'événement avant Synced");
        s.apply(Control::Synced { session: 10 });
        assert_eq!(
            s.apply(user(11, "bob", 1)),
            Some(Event::UserJoined { session: 11, nick: "bob".into(), channel: 1 })
        );
        assert_eq!(s.apply(Control::UserLeft { session: 11 }), Some(Event::UserLeft { session: 11, nick: "bob".into() }));
        assert_eq!(s.apply(Control::UserLeft { session: 11 }), None, "départ d'un inconnu : ignoré");
    }

    #[test]
    fn moves_and_states_update_the_model() {
        let mut s = synced_state();
        assert_eq!(s.current_channel(), Some(1));
        s.apply(Control::UserMoved { session: 10, channel: 4 });
        assert_eq!(s.current_channel(), Some(4));
        let ev = s.apply(Control::UserState { session: 11, muted: true, deafened: false });
        assert_eq!(ev, Some(Event::UserState { session: 11, nick: "bob".into(), muted: true, deafened: false }));
        assert!(s.users[&11].muted);
        assert_eq!(s.apply(Control::UserMoved { session: 99, channel: 1 }), None);
    }

    #[test]
    fn roles_permissions_renames_and_kicks_update_the_model() {
        let mut s = synced_state();
        let g = |name: &str, priority| Control::GroupAdded(GroupInfo { name: name.into(), display: name.into(), color: "#ffffff".into(), priority });
        assert_eq!(s.apply(g("admin", 100)), Some(Event::RolesChanged));
        s.apply(g("commissaire", 60));
        assert!(!s.can("kick") && s.my_priority() == 0);
        s.apply(Control::YouAre { groups: vec!["commissaire".into()], permissions: vec!["kick".into(), "whisper".into()] });
        assert!(s.can("kick") && !s.can("ban") && s.my_priority() == 60);
        assert_eq!(s.priority_of(&["admin".into(), "commissaire".into()]), 100);
        assert_eq!(s.apply(Control::UserGroups { session: 11, groups: vec!["admin".into()] }), Some(Event::RolesChanged));
        assert_eq!(s.users[&11].groups, vec!["admin".to_string()]);
        assert_eq!(s.apply(Control::UserGroups { session: 99, groups: vec![] }), None);
        assert_eq!(
            s.apply(Control::UserRenamed { session: 11, nick: "Pilote 7".into() }),
            Some(Event::UserRenamed { session: 11, old: "bob".into(), nick: "Pilote 7".into() })
        );
        assert_eq!(s.nick_of(11), "Pilote 7");
        assert_eq!(
            s.apply(Control::Kicked { reason: "Test".into(), banned: true }),
            Some(Event::Kicked { reason: "Test".into(), banned: true })
        );
        assert!(s.render_tree(&HashSet::new()).contains("<admin>"));
    }

    #[test]
    fn chat_resolves_the_nick() {
        let mut s = synced_state();
        let ev = s.apply(Control::Chat { session: 11, channel: 4, at: 5, text: "yo".into() });
        assert_eq!(ev, Some(Event::Chat(ChatMessage { session: 11, nick: "bob".into(), channel: 4, at: 5, text: "yo".into() })));
    }

    #[test]
    fn protected_channels_are_marked_in_the_tree() {
        let mut s = ServerState::default();
        s.apply(Control::ChannelAdded(ChannelInfo { id: 7, parent: NO_PARENT, name: "Admin".into(), max_users: 0, bitrate_kbps: 64, has_password: true, restricted: false, position: 0, is_default: false }));
        assert_eq!(s.render_tree(&Default::default()), "[7] Admin [mot de passe]\n");
    }

    #[test]
    fn tree_rendering() {
        let mut s = synced_state();
        s.apply(Control::UserState { session: 11, muted: true, deafened: false });
        let tree = s.render_tree(&HashSet::from([11]));
        let expected = "\
[1] Lobby
  - alice (vous)
[3] Jeux
  [4] Équipe A (1/5)
    * bob [muet]
";
        assert_eq!(tree, expected);
    }
}
