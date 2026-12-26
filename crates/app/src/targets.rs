//! Destinataires des profils de chuchotement : traduction « identifiant enregistré » → « ce qu'il y a sur le serveur
//! maintenant », et mise à jour des réglages quand le serveur change quelque chose (pseudo, nom de salon…).
//!
//! Les destinataires sont désignés par identifiant (voir [`WhisperTargetCfg`]) : renommer un pilote ou un salon ne casse
//! aucun profil. Les anciens profils, qui désignaient leurs destinataires par leur nom, sont convertis ici à la première
//! connexion à un serveur.

use riftcom_client::state::ServerState;
use riftcom_protocol::{WhisperTarget, MAX_WHISPER_TARGETS};

use crate::settings::{uid_from_hex, uid_to_hex, Settings, TargetKind, WhisperProfileCfg, WhisperTargetCfg, MAX_TARGETS};

/// Destinataires d'un profil sur le serveur `fingerprint`, d'après ce que l'on sait de lui à cet instant. Ceux qui ne sont
/// pas (ou plus) là sont simplement absents ; le serveur, lui, évalue salons et rôles à chaque paquet.
pub fn resolve(p: &WhisperProfileCfg, fingerprint: &str, st: &ServerState) -> Vec<WhisperTarget> {
    let mut out: Vec<WhisperTarget> = Vec::new();
    let mut add = |t: WhisperTarget| {
        if !out.contains(&t) {
            out.push(t);
        }
    };
    for t in p.targets_on(fingerprint) {
        match t.kind {
            TargetKind::User => {
                if let Some(uid) = uid_from_hex(&t.id) {
                    for u in st.users.values().filter(|u| u.uid == uid && u.session != st.me) {
                        add(WhisperTarget::User { session: u.session });
                    }
                }
            }
            TargetKind::Channel => {
                if let Some(id) = t.id.parse::<u32>().ok().filter(|id| st.channels.contains_key(id)) {
                    add(WhisperTarget::Channel { id });
                }
            }
            TargetKind::Role => {
                if st.groups.contains_key(&t.id) {
                    add(WhisperTarget::Role { name: t.id.clone() });
                }
            }
        }
    }
    out.truncate(MAX_WHISPER_TARGETS);
    out
}

/// Le destinataire tel que le serveur le montre maintenant : (identifiant, nom affiché).
fn lookup_by_id(t: &WhisperTargetCfg, st: &ServerState) -> Option<(String, String)> {
    match t.kind {
        TargetKind::User => {
            let uid = uid_from_hex(&t.id)?;
            st.users.values().find(|u| u.uid == uid).map(|u| (t.id.clone(), u.nick.clone()))
        }
        TargetKind::Channel => {
            let id: u32 = t.id.parse().ok()?;
            st.channels.get(&id).map(|c| (t.id.clone(), c.name.clone()))
        }
        TargetKind::Role => st.groups.get(&t.id).map(|g| (t.id.clone(), g.display.clone())),
    }
}

/// Retrouve un destinataire d'ancien profil par son nom (insensible à la casse).
fn lookup_by_label(t: &WhisperTargetCfg, st: &ServerState) -> Option<(String, String)> {
    let eq = |a: &str| a.eq_ignore_ascii_case(&t.label);
    match t.kind {
        TargetKind::User => st.users.values().find(|u| u.session != st.me && eq(&u.nick)).map(|u| (uid_to_hex(u.uid), u.nick.clone())),
        TargetKind::Channel => st.channels.values().find(|c| eq(&c.name)).map(|c| (c.id.to_string(), c.name.clone())),
        TargetKind::Role => st.groups.values().find(|g| eq(&g.name) || eq(&g.display)).map(|g| (g.name.clone(), g.display.clone())),
    }
}

/// À appeler quand la liste des utilisateurs, des salons ou des rôles change (et une fois l'état initial reçu) :
/// 1. reprend les destinataires des anciens profils (désignés par nom) pour ce serveur ;
/// 2. convertit en identifiant ceux qui n'en ont pas encore et que l'on reconnaît ;
/// 3. met à jour les noms mémorisés (pseudo changé, salon renommé).
///
/// Renvoie `true` si les réglages ont changé (à enregistrer).
pub fn refresh(settings: &mut Settings, fingerprint: &str, st: &ServerState) -> bool {
    let mut changed = false;
    for p in &mut settings.whisper_profiles {
        if !p.legacy.is_empty() {
            let list = p.servers.entry(fingerprint.to_string()).or_default();
            for l in std::mem::take(&mut p.legacy) {
                let known = list.iter().any(|t| t.kind == l.kind && t.id.is_empty() && t.label.eq_ignore_ascii_case(&l.value));
                if !known && list.len() < MAX_TARGETS {
                    list.push(WhisperTargetCfg { kind: l.kind, id: String::new(), label: l.value });
                }
            }
            changed = true;
        }
        let Some(list) = p.servers.get_mut(fingerprint) else { continue };
        for t in list.iter_mut() {
            let found = if t.id.is_empty() { lookup_by_label(t, st) } else { lookup_by_id(t, st) };
            if let Some((id, label)) = found {
                if t.id != id || t.label != label {
                    t.id = id;
                    t.label = label;
                    changed = true;
                }
            }
        }
        // Deux entrées qui désignent désormais la même cible : on n'en garde qu'une.
        let before = list.len();
        let mut seen: Vec<(TargetKind, String)> = Vec::new();
        list.retain(|t| {
            if t.id.is_empty() {
                return true;
            }
            let key = (t.kind, t.id.clone());
            let fresh = !seen.contains(&key);
            seen.push(key);
            fresh
        });
        changed |= list.len() != before;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::LegacyTarget;
    use riftcom_client::state::ServerState;
    use riftcom_protocol::{ChannelInfo, Control, GroupInfo, UserInfo, NO_PARENT};

    const FP: &str = "AAAA-BBBB";

    fn user(session: u32, uid: u64, nick: &str) -> Control {
        Control::UserJoined(UserInfo { session, uid, nick: nick.into(), channel: 1, muted: false, deafened: false, groups: vec![] })
    }

    fn server() -> ServerState {
        let mut st = ServerState::default();
        for c in [
            Control::ChannelAdded(ChannelInfo { id: 1, parent: NO_PARENT, name: "Lobby".into(), max_users: 0, bitrate_kbps: 64, has_password: false, restricted: false, position: 0, is_default: false }),
            Control::ChannelAdded(ChannelInfo { id: 7, parent: NO_PARENT, name: "Direction".into(), max_users: 0, bitrate_kbps: 64, has_password: false, restricted: false, position: 0, is_default: false }),
            Control::GroupAdded(GroupInfo { name: "pilote".into(), display: "Pilote".into(), color: "#22c55e".into(), priority: 10 }),
            user(1, 0x01, "Moi"),
            user(2, 0xB0B, "Bob"),
            Control::Synced { session: 1 },
        ] {
            st.apply(c);
        }
        st
    }

    fn profile(targets: Vec<WhisperTargetCfg>) -> WhisperProfileCfg {
        WhisperProfileCfg { name: "P".into(), servers: [(FP.to_string(), targets)].into(), ..Default::default() }
    }

    fn t(kind: TargetKind, id: &str, label: &str) -> WhisperTargetCfg {
        WhisperTargetCfg { kind, id: id.into(), label: label.into() }
    }

    #[test]
    fn targets_follow_the_person_not_the_nick() {
        let mut st = server();
        let p = profile(vec![t(TargetKind::User, &uid_to_hex(0xB0B), "Bob"), t(TargetKind::Channel, "7", "Direction"), t(TargetKind::Role, "pilote", "Pilote")]);
        assert_eq!(resolve(&p, FP, &st), vec![WhisperTarget::User { session: 2 }, WhisperTarget::Channel { id: 7 }, WhisperTarget::Role { name: "pilote".into() }]);
        // Bob change de pseudo et le salon est renommé : rien à retoucher.
        st.apply(Control::UserRenamed { session: 2, nick: "Robert".into() });
        st.apply(Control::ChannelAdded(ChannelInfo { id: 7, parent: NO_PARENT, name: "Direction de course".into(), max_users: 0, bitrate_kbps: 64, has_password: false, restricted: false, position: 0, is_default: false }));
        assert_eq!(resolve(&p, FP, &st).len(), 3, "toujours trouvés");
        // Bob se déconnecte puis revient (nouvelle session, même identifiant) : retrouvé.
        st.apply(Control::UserLeft { session: 2 });
        assert_eq!(resolve(&p, FP, &st).len(), 2, "absent : ignoré, le profil reste");
        st.apply(user(9, 0xB0B, "Robert"));
        assert!(resolve(&p, FP, &st).contains(&WhisperTarget::User { session: 9 }));
        // Quelqu'un qui reprend le pseudo « Bob » n'est PAS Bob.
        st.apply(user(11, 0xFFF, "Bob"));
        assert!(!resolve(&p, FP, &st).contains(&WhisperTarget::User { session: 11 }));
    }

    #[test]
    fn targets_are_per_server_and_never_include_oneself() {
        let st = server();
        let p = profile(vec![t(TargetKind::User, &uid_to_hex(0x01), "Moi"), t(TargetKind::Channel, "7", "Direction")]);
        assert_eq!(resolve(&p, FP, &st), vec![WhisperTarget::Channel { id: 7 }], "pas de chuchotement à soi-même");
        assert!(resolve(&p, "CCCC-DDDD", &st).is_empty(), "un autre serveur n'a pas ces destinataires");
        // Identifiants absurdes : ignorés, sans erreur.
        let bad = profile(vec![t(TargetKind::User, "zz", "x"), t(TargetKind::Channel, "abc", "x"), t(TargetKind::Channel, "999", "x"), t(TargetKind::Role, "inconnu", "x")]);
        assert!(resolve(&bad, FP, &st).is_empty());
    }

    #[test]
    fn old_profiles_are_converted_by_name_on_first_connection_and_unknown_names_are_kept_for_later() {
        let mut st = server();
        let mut settings = Settings {
            whisper_profiles: vec![WhisperProfileCfg {
                name: "Ancien".into(),
                legacy: vec![
                    LegacyTarget { kind: TargetKind::User, value: "bob".into() },
                    LegacyTarget { kind: TargetKind::Channel, value: "DIRECTION".into() },
                    LegacyTarget { kind: TargetKind::Role, value: "Pilote".into() }, // par nom affiché
                    LegacyTarget { kind: TargetKind::User, value: "Léa".into() },     // pas là aujourd'hui
                ],
                ..Default::default()
            }],
            ..Settings::default()
        };
        assert!(refresh(&mut settings, FP, &st));
        let p = &settings.whisper_profiles[0];
        assert!(p.legacy.is_empty(), "ancien format effacé");
        let list = p.targets_on(FP);
        assert_eq!(list[0], t(TargetKind::User, &uid_to_hex(0xB0B), "Bob"), "nom canonique, identifiant");
        assert_eq!(list[1], t(TargetKind::Channel, "7", "Direction"));
        assert_eq!(list[2], t(TargetKind::Role, "pilote", "Pilote"));
        assert_eq!(list[3], t(TargetKind::User, "", "Léa"), "gardée, à retrouver plus tard");
        assert!(!refresh(&mut settings, FP, &st), "rien de neuf : pas de réécriture");
        // Léa arrive plus tard : elle est reconnue et convertie.
        st.apply(user(5, 0x1EA, "léa"));
        assert!(refresh(&mut settings, FP, &st));
        assert_eq!(settings.whisper_profiles[0].targets_on(FP)[3], t(TargetKind::User, &uid_to_hex(0x1EA), "léa"));
        // Et elle est maintenant suivie par son identifiant, pas par son nom.
        st.apply(Control::UserRenamed { session: 5, nick: "Léa R.".into() });
        assert!(refresh(&mut settings, FP, &st));
        assert_eq!(settings.whisper_profiles[0].targets_on(FP)[3].label, "Léa R.", "le nom mémorisé suit");
        assert_eq!(settings.whisper_profiles[0].targets_on(FP)[3].id, uid_to_hex(0x1EA));
    }

    #[test]
    fn names_are_refreshed_and_duplicates_collapse() {
        let mut st = server();
        let mut settings = Settings { whisper_profiles: vec![profile(vec![t(TargetKind::User, &uid_to_hex(0xB0B), "vieux pseudo"), t(TargetKind::User, "", "Bob")])], ..Settings::default() };
        assert!(refresh(&mut settings, FP, &st));
        assert_eq!(settings.whisper_profiles[0].targets_on(FP), &[t(TargetKind::User, &uid_to_hex(0xB0B), "Bob")], "même personne : une seule entrée, nom à jour");
        st.apply(Control::UserLeft { session: 2 });
        assert!(!refresh(&mut settings, FP, &st), "absent : on garde le dernier nom connu");
        assert_eq!(settings.whisper_profiles[0].targets_on(FP)[0].label, "Bob");
    }

    #[test]
    fn the_new_settings_format_is_validated_and_the_old_file_still_loads() {
        let old = r#"{ "nick": "David", "whisper_profiles": [
            { "name": "Direction", "key": "F9", "forced": true, "targets": [ {"kind":"role","value":"pilote"}, {"kind":"channel","value":"Direction"} ] } ] }"#;
        let s: Settings = serde_json::from_str::<Settings>(old).unwrap().sanitized();
        assert_eq!(s.whisper_profiles[0].legacy.len(), 2);
        assert!(s.whisper_profiles[0].servers.is_empty());
        // Après conversion, le fichier n'écrit plus l'ancien format.
        let mut s = s;
        refresh(&mut s, FP, &server());
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains(r#""targets""#), "{json}");
        assert!(json.contains(r#""servers""#) && json.contains(r#""id":"7""#), "{json}");
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap().sanitized(), s, "aller-retour sans perte");
        // Données invalides : nettoyées.
        let junk = Settings {
            whisper_profiles: vec![WhisperProfileCfg {
                name: "x".into(),
                servers: [
                    ("n'importe quoi".to_string(), vec![t(TargetKind::Channel, "1", "a")]),
                    (FP.to_string(), vec![t(TargetKind::User, "pas-un-id", "  Zoé  "), t(TargetKind::User, "", ""), t(TargetKind::Channel, "99999999999", ""), t(TargetKind::Role, "pilote", "Pilote"), t(TargetKind::Role, "pilote", "Pilote")]),
                ]
                .into(),
                ..Default::default()
            }],
            ..Settings::default()
        }
        .sanitized();
        let p = &junk.whisper_profiles[0];
        assert!(!p.servers.contains_key("n'importe quoi"), "empreinte invalide");
        assert_eq!(p.targets_on(FP), &[t(TargetKind::User, "", "Zoé"), t(TargetKind::Role, "pilote", "Pilote")], "identifiant invalide : redevient « à retrouver par nom » ; vides et doublons retirés");
    }

    #[test]
    fn user_ids_are_written_as_16_hex_digits() {
        assert_eq!(uid_to_hex(0xB0B), "0000000000000b0b");
        assert_eq!(uid_from_hex(&uid_to_hex(u64::MAX)), Some(u64::MAX));
        for bad in ["", "b0b", "zzzzzzzzzzzzzzzz", "00000000000000000"] {
            assert_eq!(uid_from_hex(bad), None, "{bad}");
        }
    }
}
