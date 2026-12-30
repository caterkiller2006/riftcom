//! Conversations : le chat de chaque salon et les messages privés. En mémoire seulement, jusqu'à la déconnexion :
//! rien n'est écrit sur le téléphone, et le serveur ne garde rien non plus.

use std::collections::{HashMap, VecDeque};

use riftcom_client::state::{ChatMessage, PrivateMessage, ServerState};
use serde_json::{json, Value};

/// Le chat du salon où l'on se trouve ; les autres conversations se nomment par l'identifiant de la personne.
pub const ROOM: &str = "salon";
const MAX_LINES: usize = 300;
/// Limite du protocole, en octets : au-delà, la fin du message serait perdue sans prévenir.
pub const MAX_BYTES: usize = riftcom_protocol::MAX_CHAT;

struct Line {
    nick: String,
    color: String,
    mine: bool,
    /// Message d'arrivée du serveur.
    welcome: bool,
    /// Avatar au moment du message (la personne a pu partir depuis).
    avatar: String,
    at: u64,
    text: String,
}

#[derive(Default)]
struct Talk {
    lines: VecDeque<Line>,
    unread: u32,
    /// Nombre de messages reçus depuis le début : distingue deux messages identiques.
    received: u32,
}

impl Talk {
    fn push(&mut self, line: Line) {
        self.lines.push_back(line);
        if self.lines.len() > MAX_LINES {
            self.lines.pop_front();
        }
    }
}

struct Private {
    key: String,
    nick: String,
    talk: Talk,
}

#[derive(Default)]
pub struct Talks {
    rooms: HashMap<u32, Talk>,
    /// La plus récente en premier.
    privates: Vec<Private>,
    /// Conversation affichée à l'écran : ce qui y arrive est déjà lu.
    looking: String,
    /// Change à chaque nouveauté : l'écran ne redemande les messages que dans ce cas.
    pub version: u32,
    /// Message d'arrivée à montrer dans une fenêtre, tant qu'il n'a pas été vu.
    pub popup: String,
}

pub fn key_of(uid: u64) -> String {
    format!("{uid:016x}")
}

pub fn uid_of(key: &str) -> Option<u64> {
    (key.len() == 16).then(|| u64::from_str_radix(key, 16).ok()).flatten()
}

fn color_of(st: &ServerState, session: u32) -> String {
    let groups = st.users.get(&session).map(|u| u.groups.as_slice()).unwrap_or_default();
    groups.iter().filter_map(|g| st.groups.get(g)).max_by_key(|g| g.priority).map(|g| g.color.clone()).unwrap_or_default()
}

fn avatar_of(st: &ServerState, session: u32) -> String {
    crate::images::name(st.avatars.get(&session))
}

impl Talks {
    pub fn welcome(&mut self, st: &ServerState, now: u64) {
        let Some((popup, text)) = st.welcome.clone().filter(|w| !w.1.is_empty()) else { return };
        // Le serveur envoie le texte tel quel : c'est au client de mettre le pseudo.
        let nick = st.nick_of(st.me);
        let text = text.replace("{pseudo}", &nick).replace("{nick}", &nick);
        self.version += 1;
        if popup {
            self.popup = text;
        } else if let Some(c) = st.current_channel() {
            self.rooms.entry(c).or_default().push(Line { nick: String::new(), color: String::new(), mine: false, welcome: true, avatar: String::new(), at: now, text });
        }
    }

    pub fn chat(&mut self, st: &ServerState, m: &ChatMessage) {
        self.version += 1;
        let mine = m.session == st.me;
        let seen = mine || (self.looking == ROOM && st.current_channel() == Some(m.channel));
        let t = self.rooms.entry(m.channel).or_default();
        t.push(Line { nick: m.nick.clone(), color: color_of(st, m.session), mine, welcome: false, avatar: avatar_of(st, m.session), at: m.at, text: m.text.clone() });
        t.unread += u32::from(!seen);
    }

    pub fn private(&mut self, st: &ServerState, m: &PrivateMessage) {
        // Identifiant inconnu (déjà parti) : une conversation à part, sans réponse possible.
        let key = if m.uid != 0 { key_of(m.uid) } else { format!("s{}", m.session) };
        let line = Line { nick: m.nick.clone(), color: color_of(st, m.session), mine: false, welcome: false, avatar: avatar_of(st, m.session), at: m.at, text: m.text.clone() };
        let seen = self.looking == key;
        let t = self.front(&key, &m.nick);
        t.push(line);
        t.received += 1;
        t.unread += u32::from(!seen);
    }

    /// Le serveur ne renvoie pas nos propres messages privés : on garde notre copie.
    pub fn sent(&mut self, st: &ServerState, uid: u64, text: &str, now: u64) {
        let nick = st.nick_of(st.me);
        let color = color_of(st, st.me);
        let to = st.session_of_uid(uid).map(|s| st.nick_of(s)).unwrap_or_default();
        self.front(&key_of(uid), &to).push(Line { nick, color, mine: true, welcome: false, avatar: avatar_of(st, st.me), at: now, text: text.into() });
    }

    fn front(&mut self, key: &str, nick: &str) -> &mut Talk {
        self.version += 1;
        let p = match self.privates.iter().position(|p| p.key == key) {
            Some(i) => self.privates.remove(i),
            None => Private { key: key.into(), nick: nick.into(), talk: Talk::default() },
        };
        self.privates.insert(0, p);
        &mut self.privates[0].talk
    }

    /// L'écran montre cette conversation (vide : aucune).
    pub fn look(&mut self, place: &str, channel: u32) {
        self.looking = place.into();
        self.version += 1;
        self.read(channel);
    }

    fn read(&mut self, channel: u32) {
        if self.looking == ROOM {
            if let Some(t) = self.rooms.get_mut(&channel) {
                t.unread = 0;
            }
        } else if let Some(p) = self.privates.iter_mut().find(|p| p.key == self.looking) {
            p.talk.unread = 0;
        }
    }

    pub fn forget(&mut self, key: &str) {
        self.privates.retain(|p| p.key != key);
        self.version += 1;
    }

    pub fn lines(&self, place: &str, channel: u32) -> Value {
        let talk = if place == ROOM { self.rooms.get(&channel) } else { self.privates.iter().find(|p| p.key == place).map(|p| &p.talk) };
        talk.map_or(json!([]), |t| {
            t.lines
                .iter()
                .map(|l| json!({"nick": l.nick, "color": l.color, "mine": l.mine, "welcome": l.welcome, "avatar": l.avatar, "at": l.at, "text": l.text}))
                .collect()
        })
    }

    pub fn room_unread(&mut self, channel: u32) -> u32 {
        self.read(channel); // après un changement de salon, le chat affiché n'est plus le même
        self.rooms.get(&channel).map_or(0, |t| t.unread)
    }

    pub fn list(&mut self, st: Option<&ServerState>) -> Value {
        self.privates
            .iter_mut()
            .map(|p| {
                let session = st.and_then(|st| uid_of(&p.key).and_then(|u| st.session_of_uid(u)));
                if let (Some(st), Some(s)) = (st, session) {
                    p.nick = st.nick_of(s); // suit un changement de pseudo
                }
                let avatar = session.zip(st).map(|(s, st)| avatar_of(st, s)).unwrap_or_default();
                let last = p.talk.lines.back();
                json!({
                    "key": p.key, "nick": p.nick, "avatar": avatar, "online": session.is_some(), "unread": p.talk.unread, "received": p.talk.received,
                    "last": last.map_or("", |l| &l.text), "mine": last.is_some_and(|l| l.mine),
                })
            })
            .collect()
    }
}
