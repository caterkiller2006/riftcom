//! Chuchotements : à qui, et la garantie que la voix ne part jamais ailleurs.
//!
//! Le serveur retient une liste de destinataires par numéro (1 à 8). La voix peut le rejoindre avant une nouvelle liste :
//! chaque changement prend donc un numéro neuf. Au pire, un début de phrase n'est entendu de personne.

use riftcom_client::session::Session;
use riftcom_client::state::ServerState;
use riftcom_protocol::{perm, WhisperTarget, MAX_WHISPER_SLOTS, MAX_WHISPER_TARGETS};
use serde_json::{json, Value};

use crate::talks;

/// Numéros 1 à 6 pour la voix ; les derniers sont réservés aux sons du soundboard (`pads`).
pub(crate) const VOICE_SLOTS: u8 = MAX_WHISPER_SLOTS - 2;

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum To {
    /// Identifiant stable : le numéro de session, lui, change à chaque connexion.
    Person(u64),
    Channel(u32),
    Role(String),
}

impl To {
    /// `p:` personne, `c:` salon, `r:` rôle.
    pub(crate) fn parse(key: &str) -> Option<To> {
        let (kind, id) = key.split_once(':')?;
        match kind {
            "p" => talks::uid_of(id).map(To::Person),
            "c" => id.parse().ok().map(To::Channel),
            "r" => Some(To::Role(id.into())),
            _ => None,
        }
    }

    pub(crate) fn exists(&self, st: &ServerState) -> bool {
        match self {
            To::Person(uid) => st.session_of_uid(*uid).is_some(),
            To::Channel(id) => st.channels.contains_key(id),
            To::Role(name) => st.groups.contains_key(name),
        }
    }

    fn json(&self, st: &ServerState) -> Value {
        match self {
            To::Person(uid) => json!({"key": format!("p:{}", talks::key_of(*uid)), "kind": "p", "name": st.session_of_uid(*uid).map_or(String::new(), |s| st.nick_of(s))}),
            To::Channel(id) => json!({"key": format!("c:{id}"), "kind": "c", "name": st.channel_name(*id)}),
            To::Role(name) => json!({"key": format!("r:{name}"), "kind": "r", "name": st.groups.get(name).map_or(name, |g| if g.display.is_empty() { name } else { &g.display })}),
        }
    }
}

pub(crate) fn targets(to: &[To], st: &ServerState) -> Vec<WhisperTarget> {
    let mut out = Vec::new();
    for t in to {
        match t {
            // Pendant une reconnexion, une personne peut être présente deux fois.
            To::Person(uid) => out.extend(st.users.values().filter(|u| u.uid == *uid).map(|u| WhisperTarget::User { session: u.session })),
            To::Channel(id) => out.push(WhisperTarget::Channel { id: *id }),
            To::Role(name) => out.push(WhisperTarget::Role { name: name.clone() }),
        }
    }
    out.truncate(MAX_WHISPER_TARGETS);
    out
}

/// Une liste connue du serveur.
#[derive(Default, Clone)]
struct Line {
    slot: u8,
    to: Vec<To>,
    sent: Vec<WhisperTarget>,
}

#[derive(Default)]
pub struct Whispers {
    chosen: Vec<To>,
    /// La dernière personne qui m'a chuchoté : elle passe devant le groupe choisi, sans l'effacer.
    reply: Option<u64>,
    line: Line,
    /// La liste précédente reste valable : l'écran a pu ne pas encore montrer la nouvelle.
    before: Line,
    last: u8,
    held: u8,
    heard: Vec<u64>,
}

impl Whispers {
    pub fn choose(&mut self, keys: &[String]) {
        self.reply = None;
        self.chosen.clear();
        for t in keys.iter().filter_map(|k| To::parse(k)) {
            if !self.chosen.contains(&t) && self.chosen.len() < MAX_WHISPER_TARGETS {
                self.chosen.push(t);
            }
        }
    }

    /// La croix : ferme d'abord la réponse, puis le groupe.
    pub fn close(&mut self) {
        if self.reply.take().is_none() {
            self.chosen.clear();
        }
    }

    /// `slot` : le numéro affiché au moment de l'appui, 0 quand le doigt se lève.
    pub fn hold(&mut self, slot: u8, s: Option<&Session>) {
        if slot != 0 && slot == self.before.slot {
            std::mem::swap(&mut self.line, &mut self.before);
        }
        self.held = slot;
        if let Some(s) = s {
            s.tx_controls().set_whisper_slot(slot);
        }
    }

    /// Nouvelle liaison : le serveur a tout oublié. Un doigt resté posé chuchote toujours, il ne parle pas au salon.
    pub fn connected(&mut self, s: &Session) {
        s.tx_controls().set_whisper_slot(self.held);
        self.before = Line::default();
        if self.line.slot != 0 {
            self.line.sent = targets(&self.line.to, &s.snapshot());
            s.set_whisper(self.line.slot, false, self.line.sent.clone());
        }
    }

    /// Suit qui chuchote et qui part. `ignored` : les personnes que j'ai coupées.
    pub fn update(&mut self, s: &Session, ignored: impl Fn(u64) -> bool) {
        let st = s.snapshot();
        if !st.synced {
            return;
        }
        let me = st.uid_of(st.me);
        let now: Vec<u64> = s.whisperers().iter().filter(|w| !w.1).map(|w| st.uid_of(w.0)).filter(|&u| u != 0 && u != me && !ignored(u)).collect();
        // Quelqu'un d'autre ne prend pas la place de la personne à qui l'on s'apprête à répondre.
        if !self.reply.is_some_and(|r| now.contains(&r)) {
            if let Some(&uid) = now.iter().find(|u| !self.heard.contains(u)) {
                self.reply = Some(uid);
            }
        }
        self.heard = now;
        self.chosen.retain(|t| t.exists(&st));
        self.reply = self.reply.filter(|&u| To::Person(u).exists(&st));
        // Jamais de changement pendant une phrase, fin de mot comprise. Un son chuchoté, lui, a sa propre liste.
        if self.held != 0 || (1..=VOICE_SLOTS).contains(&s.tx_controls().sending_slot()) {
            return;
        }
        let to = match self.reply {
            _ if !st.can(perm::WHISPER) => Vec::new(),
            Some(uid) => vec![To::Person(uid)],
            None => self.chosen.clone(),
        };
        let sent = targets(&to, &st);
        if to == self.line.to && sent == self.line.sent {
            return;
        }
        if self.before.slot != 0 {
            s.set_whisper(self.before.slot, false, Vec::new());
        }
        self.before = std::mem::take(&mut self.line);
        if !to.is_empty() {
            self.last = self.last % VOICE_SLOTS + 1;
            s.set_whisper(self.last, false, sent.clone());
            self.line = Line { slot: self.last, to, sent };
        }
    }

    pub fn state(&self, st: &ServerState) -> Value {
        let to: Vec<Value> = self.line.to.iter().filter(|t| t.exists(st)).map(|t| t.json(st)).collect();
        let reply = matches!((&self.line.to[..], self.reply), ([To::Person(a)], Some(b)) if *a == b);
        let mut roles: Vec<_> = st.groups.iter().collect();
        roles.sort_by_key(|(_, g)| std::cmp::Reverse(g.priority));
        let roles: Vec<Value> = roles.into_iter().map(|(name, _)| To::Role(name.clone()).json(st)).collect();
        json!({"can": st.can(perm::WHISPER), "slot": self.line.slot, "held": self.held != 0, "reply": reply, "to": to, "roles": roles, "max": MAX_WHISPER_TARGETS})
    }
}
