//! Le moteur du téléphone face à un vrai serveur : le « micro » et le « haut-parleur » sont simulés.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use riftcom_client::net;
use riftcom_client::session::Session;
use riftcom_mobile::{images, pads, set_own_avatar, Failure, Phone, RATE, ROOM};
use riftcom_protocol::{fingerprint, Identity, ServerIdentity};
use riftcom_server::store::TokenStore;
use riftcom_server::{Config, Server};
use serde_json::json;

const PASSWORD: &str = "secret-de-test";
const JEUX: u64 = 3;

fn start_server(bind: &str) -> (String, String, tokio::runtime::Runtime) {
    start_with(bind, Config::default())
}

fn start_with(bind: &str, cfg: Config) -> (String, String, tokio::runtime::Runtime) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let id = ServerIdentity::generate();
    let fp = fingerprint(&id.public());
    let cfg = Config { password: Some(PASSWORD.into()), ..cfg };
    let server = rt.block_on(Server::bind(bind, id, cfg)).unwrap();
    let addr = server.local_addr().unwrap().to_string();
    rt.spawn(async move {
        let _ = server.run().await;
    });
    (addr, fp, rt)
}

fn dir() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("riftcom-mobile-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn wait(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "attente trop longue : {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// `from` parle (un la 440 Hz) pendant 600 ms ; renvoie le niveau moyen entendu par `to` sur la fin.
fn heard(from: &Phone, to: &Phone) -> f64 {
    let n = (RATE / 50) as usize;
    let mut energy = 0.0;
    let start = Instant::now();
    for i in 0..30usize {
        let pcm: Vec<i16> =
            (0..n).map(|k| ((2.0 * std::f64::consts::PI * 440.0 * (i * n + k) as f64 / RATE as f64).sin() * 8000.0) as i16).collect();
        from.mic(&pcm);
        let mut out = vec![0i16; n];
        to.fill(&mut out);
        if i >= 15 {
            energy += out.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / n as f64;
        }
        thread::sleep((start + Duration::from_millis(20 * (i as u64 + 1))).saturating_duration_since(Instant::now()));
    }
    // On vide ce qui reste en route pour que la mesure suivante parte du silence.
    for _ in 0..40 {
        to.fill(&mut vec![0i16; n]);
        thread::sleep(Duration::from_millis(5));
    }
    (energy / 15.0).sqrt()
}

#[test]
fn an_unknown_server_is_refused_until_its_fingerprint_is_accepted() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let d = dir();
    assert_eq!(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, "", "").err(), Some(Failure::Unknown(fp.clone())));
    assert!(matches!(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, "AAAA-BBBB", "").err(), Some(Failure::Unknown(_))));
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, &fp, "").ok().expect("empreinte approuvée"));
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, "", "").ok().expect("empreinte mémorisée"));
    let e = Phone::connect(d, &addr, "Alex", "faux", "", "").err();
    assert_eq!(e, Some(Failure::Password));
}

#[test]
fn a_changed_fingerprint_needs_the_typed_word() {
    let (addr, fp, rt) = start_server("127.0.0.1:0");
    let d = dir();
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap());
    rt.shutdown_timeout(Duration::from_secs(2));
    let (_, new_fp, _rt) = start_server(&addr);
    let changed = Some(Failure::Changed { expected: fp.clone(), got: new_fp.clone() });
    for (accepted, typed) in [("", ""), (new_fp.as_str(), ""), (new_fp.as_str(), "oui"), ("", "REMPLACER"), (fp.as_str(), "REMPLACER")] {
        assert_eq!(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, accepted, typed).err(), changed, "{accepted} / {typed}");
    }
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, &new_fp, "remplacer").ok().expect("mot tapé et bonne empreinte"));
    drop(Phone::connect(d, &addr, "Alex", PASSWORD, "", "").ok().expect("nouvelle empreinte mémorisée"));
}

#[test]
fn voice_goes_through_and_the_buttons_really_cut_it() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let a = Phone::connect(dir(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap();
    let b = Phone::connect(dir(), &addr, "Camille", PASSWORD, &fp, "").ok().unwrap();
    // Un son pur n'est pas une voix : la réduction de bruit l'effacerait.
    a.set_noise(false);
    assert!(heard(&a, &b) > 1000.0, "la voix passe");
    a.set_muted(true);
    assert!(heard(&a, &b) < 50.0, "micro coupé");
    a.set_muted(false);
    a.set_ptt(true);
    assert!(heard(&a, &b) < 50.0, "maintenir pour parler, bouton relâché");
    a.hold(true);
    assert!(heard(&a, &b) > 1000.0, "bouton maintenu");
    a.hold(false);
    assert!(heard(&a, &b) < 50.0, "bouton relâché de nouveau");
    a.hold(true);
    b.set_deafened(true);
    assert!(heard(&a, &b) < 50.0, "casque coupé");
}

#[test]
fn changing_network_reconnects_and_keeps_everything() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let a = Phone::connect(dir(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap();
    let b = Phone::connect(dir(), &addr, "Camille", PASSWORD, &fp, "").ok().unwrap();
    a.set_noise(false);
    for p in [&a, &b] {
        p.join(JEUX as u32, "");
        wait("changement de salon", || p.state()["channel"] == JEUX);
    }
    a.set_ptt(true);
    a.hold(true);
    a.network_changed();
    wait("reconnexion", || a.state()["reconnections"] == 1 && a.state()["status"] == "online");
    wait("salon retrouvé", || a.state()["channel"] == JEUX);
    wait("l'ancienne présence a disparu", || {
        let s = b.state();
        let c = s["channels"].as_array().unwrap().iter().find(|c| c["id"] == JEUX).unwrap().clone();
        c["users"].as_array().unwrap().len() == 2
    });
    assert!(heard(&a, &b) < 50.0, "le micro ne se rouvre pas tout seul");
    assert_eq!(a.state()["held"], false, "l'écran l'affiche bien relâché");
    a.hold(true);
    assert_eq!(a.state()["held"], true);
    assert!(heard(&a, &b) > 1000.0, "la voix repasse");
}

#[test]
fn a_volume_follows_the_person_and_survives_reconnections() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let (da, db) = (dir(), dir());
    let a = Phone::connect(da.clone(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap();
    a.set_noise(false);
    let b = Phone::connect(db.clone(), &addr, "Camille", PASSWORD, &fp, "").ok().unwrap();
    // Alex vu par `p` : (numéro de session, volume, coupé)
    let seen = |p: &Phone| {
        let s = p.state();
        let all: Vec<_> = s["channels"].as_array().unwrap().iter().flat_map(|c| c["users"].as_array().unwrap().clone()).collect();
        let u = all.iter().find(|u| u["nick"] == "Alex")?.clone();
        Some((u["id"].as_u64()? as u32, u["volume"].as_u64()?, u["cut"].as_bool()?))
    };
    wait("Alex visible", || seen(&b).is_some());
    let id = seen(&b).unwrap().0;
    let normal = heard(&a, &b);
    b.set_volume(id, 0);
    assert!(heard(&a, &b) < 50.0, "volume à zéro");
    // Une nouvelle connexion, donc un autre numéro de session et un autre `Phone` : le volume est retrouvé.
    drop(b);
    let b = Phone::connect(db, &addr, "Camille", PASSWORD, "", "").ok().unwrap();
    assert_eq!(seen(&b).unwrap().1, 0);
    assert!(heard(&a, &b) < 50.0, "volume retrouvé");
    b.set_volume(id, 100);
    assert!(heard(&a, &b) > normal / 2.0, "volume rétabli");
    b.mute_user(id, true);
    a.network_changed();
    wait("Alex revient", || seen(&b).is_some_and(|s| s.0 != id));
    wait("reconnexion", || a.state()["status"] == "online" && a.state()["reconnections"] == 1);
    assert!(heard(&a, &b) < 50.0, "toujours coupé après sa reconnexion");
    assert!(seen(&b).unwrap().2);
    drop(da);
}

#[test]
fn chat_and_private_messages_count_as_read_only_when_on_screen() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let a = Phone::connect(dir(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap();
    let b = Phone::connect(dir(), &addr, "Camille", PASSWORD, &fp, "").ok().unwrap();
    let key = |p: &Phone, nick: &str| {
        let s = p.state();
        let u = s["channels"].as_array().unwrap().iter().flat_map(|c| c["users"].as_array().unwrap().clone()).find(|u| u["nick"] == nick);
        u.map(|u| u["key"].as_str().unwrap().to_string())
    };
    wait("Camille visible", || key(&a, "Camille").is_some());
    let (alex, camille) = (key(&b, "Alex").unwrap(), key(&a, "Camille").unwrap());

    // Salon : chacun voit le message une fois, l'auteur ne se le signale pas à lui-même.
    a.write(ROOM, "  Bonsoir 👋 ").unwrap();
    wait("message du salon", || b.state()["room_unread"] == 1 && a.lines(ROOM).as_array().unwrap().len() == 1);
    assert_eq!((b.lines(ROOM)[0]["text"].clone(), b.lines(ROOM)[0]["mine"].clone()), ("Bonsoir 👋".into(), false.into()));
    assert_eq!((a.lines(ROOM)[0]["mine"].clone(), a.state()["room_unread"].clone()), (true.into(), 0.into()));
    b.look(ROOM);
    assert_eq!(b.state()["room_unread"], 0);

    // Privé : non lu tant que la conversation n'est pas à l'écran, même si le salon l'est.
    a.write(&camille, "Un secret").unwrap();
    wait("message privé", || b.state()["privates"][0]["unread"] == 1);
    let p = b.state()["privates"][0].clone();
    assert_eq!((p["key"].as_str(), p["nick"].as_str(), p["last"].as_str()), (Some(alex.as_str()), Some("Alex"), Some("Un secret")));
    assert_eq!(b.lines(ROOM).as_array().unwrap().len(), 1, "jamais dans le chat du salon");
    b.look(&alex);
    a.write(&camille, "Encore").unwrap();
    wait("deuxième message", || b.state()["privates"][0]["received"] == 2);
    assert_eq!(b.state()["privates"][0]["unread"], 0, "déjà à l'écran");
    b.look("");
    b.write(&alex, "Reçu").unwrap();
    assert_eq!(b.lines(&alex).as_array().unwrap().len(), 3);
    wait("réponse", || a.state()["privates"][0]["unread"] == 1);

    // Une coupure réseau n'efface rien, et la conversation continue avec la même personne.
    let old = a.state()["me"].clone();
    a.network_changed();
    wait("reconnexion", || a.state()["status"] == "online" && a.state()["me"] != old && a.state()["me"] != 0);
    assert_eq!(a.lines(&camille).as_array().unwrap().len(), 3);
    wait("Alex de retour", || b.write(&alex, "Toujours là ?").is_ok());
    wait("même conversation", || a.lines(&camille).as_array().unwrap().len() >= 4);
    assert_eq!(a.state()["privates"].as_array().unwrap().len(), 1);

    // Refus expliqués, sans rien envoyer.
    assert!(a.write(ROOM, "   ").is_err());
    assert!(a.write(ROOM, &"é".repeat(251)).unwrap_err().contains("trop long"));
    drop(b);
    wait("Camille partie", || a.state()["privates"][0]["online"] == false);
    assert!(a.write(&camille, "Tu es là ?").unwrap_err().contains("plus connectée"));
    a.forget(&camille);
    assert!(a.state()["privates"].as_array().unwrap().is_empty());
}

#[test]
fn avatars_travel_are_cached_and_come_back_after_a_reconnection() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let (da, db) = (dir(), dir());
    let png = |n: usize| [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], &vec![7; n]].concat();
    // Choisi avant même de se connecter.
    set_own_avatar(&da, &png(20_000), None).unwrap();
    assert!(set_own_avatar(&da, b"<svg/>", None).is_err());
    assert!(set_own_avatar(&da, &png(60_000), None).is_err());
    assert!(images::own(&da).starts_with("data:image/png;base64,"), "un refus garde l'image d'avant");
    let b = Phone::connect(db.clone(), &addr, "Camille", PASSWORD, &fp, "").ok().unwrap();
    let a = Phone::connect(da.clone(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap();
    let hash = |p: &Phone, nick: &str| {
        let s = p.state();
        let u = s["channels"].as_array().unwrap().iter().flat_map(|c| c["users"].as_array().unwrap().clone()).find(|u| u["nick"] == nick);
        u.map(|u| u["avatar"].as_str().unwrap().to_string()).unwrap_or_default()
    };
    wait("image d'Alex reçue", || images::cached(&db, &hash(&b, "Alex")) == images::own(&da));
    a.write(ROOM, "Coucou").unwrap();
    wait("message", || b.lines(ROOM).as_array().unwrap().len() == 1);
    assert_eq!(b.lines(ROOM)[0]["avatar"], hash(&b, "Alex"));

    let first = hash(&b, "Alex");
    set_own_avatar(&da, &png(500), Some(&a)).unwrap();
    wait("nouvelle image", || hash(&b, "Alex") != first && images::cached(&db, &hash(&b, "Alex")) == images::own(&da));
    let second = hash(&b, "Alex");
    a.network_changed();
    wait("reconnexion", || a.state()["reconnections"] == 1 && a.state()["status"] == "online");
    wait("avatar toujours là", || hash(&b, "Alex") == second);
    set_own_avatar(&da, &[], Some(&a)).unwrap();
    wait("avatar retiré", || hash(&b, "Alex").is_empty());
    assert_eq!((images::own(&da), images::cached(&db, "../../identity.key")), (String::new(), String::new()));
}

#[test]
fn someone_arriving_late_gets_every_avatar() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let here: Vec<Phone> = (0..5u8)
        .map(|i| {
            let d = dir();
            // Presque la taille maximale : les demandes partent toutes d'un coup, les images se suivent.
            set_own_avatar(&d, &[&[0xFF, 0xD8, 0xFF][..], &vec![i; 47_000]].concat(), None).unwrap();
            Phone::connect(d, &addr, &format!("P{i}"), PASSWORD, &fp, "").ok().unwrap()
        })
        .collect();
    thread::sleep(Duration::from_millis(500));
    let d = dir();
    let late = Phone::connect(d.clone(), &addr, "Alex", PASSWORD, &fp, "").ok().unwrap();
    wait("toutes les images", || {
        let s = late.state();
        let all: std::collections::HashSet<String> =
            s["channels"].as_array().unwrap().iter().flat_map(|c| c["users"].as_array().unwrap()).map(|u| images::cached(&d, u["avatar"].as_str().unwrap())).filter(|i| !i.is_empty()).collect();
        all.len() == here.len()
    });
}

fn key(p: &Phone, nick: &str) -> String {
    let s = p.state();
    let found = s["channels"].as_array().unwrap().iter().flat_map(|c| c["users"].as_array().unwrap()).find(|u| u["nick"] == nick).cloned();
    format!("p:{}", found.unwrap_or_else(|| panic!("{nick} absent"))["key"].as_str().unwrap())
}

fn slot(p: &Phone) -> u8 {
    p.state()["whisper"]["slot"].as_u64().unwrap() as u8
}

/// Alex, Camille et Nolan dans le même salon ; Alex et `other` ont un rôle qui permet de chuchoter. L'administrateur est à part.
struct Trio {
    a: Phone,
    b: Phone,
    c: Phone,
    fp: String,
    _admin: Session,
    _rt: tokio::runtime::Runtime,
}

fn trio(other: &str) -> Trio {
    trio_in(dir(), other)
}

/// `home` : dossier d'Alex.
fn trio_in(home: PathBuf, other: &str) -> Trio {
    let d = dir();
    let tokens = d.join("tokens.json");
    let cfg = Config { identities_path: Some(d.join("identities.json")), tokens_path: Some(tokens.clone()), ..Config::default() };
    let (addr, fp, rt) = start_with("127.0.0.1:0", cfg);
    let token = TokenStore::load(&tokens).unwrap().create("admin").unwrap();
    let conn = net::connect(&addr, "root", 6, PASSWORD, &Identity::generate(), &token, &mut |_: &str, _: &[u8; 32]| true).unwrap();
    let admin = Session::start(conn, false).unwrap();
    let [a, b, c] = [("Alex", home), ("Camille", dir()), ("Nolan", dir())].map(|(n, d)| Phone::connect(d, &addr, n, PASSWORD, &fp, "").ok().unwrap());
    wait("tout le monde se voit", || admin.snapshot().users.len() == 4 && [&a, &b, &c].iter().all(|p| p.state()["count"] == 4));
    assert_eq!(a.state()["whisper"]["can"], false, "sans rôle, pas de chuchotement");
    a.whisper_to(&["c:3".into()]);
    assert_eq!(slot(&a), 0, "rien n'est proposé sans le droit");
    a.whisper_close();
    for u in admin.snapshot().users.values().filter(|u| u.nick == "Alex" || u.nick == other) {
        admin.set_group(u.session, "commissaire", true);
    }
    wait("rôle reçu", || a.state()["whisper"]["can"] == true);
    a.set_noise(false);
    b.set_noise(false);
    Trio { a, b, c, fp, _admin: admin, _rt: rt }
}

/// Comme `heard`, pour deux personnes à la fois.
fn heard_by(from: &Phone, a: &Phone, b: &Phone) -> (bool, bool) {
    (heard(from, a) > 1000.0, { heard(from, b); heard(from, b) > 1000.0 })
}

#[test]
fn a_whisper_reaches_only_its_targets() {
    let Trio { a, b, c, _admin, _rt, .. } = trio("Nolan");
    assert_eq!(a.state()["whisper"]["to"].as_array().unwrap().len(), 0);
    // Détection de voix : sans chuchotement, tout le salon entend.
    assert_eq!(heard_by(&a, &b, &c), (true, true));
    a.whisper_to(&[key(&a, "Camille")]);
    let first = slot(&a);
    a.whisper(first);
    assert_eq!(heard_by(&a, &b, &c), (true, false), "vers Camille seulement");
    // Changer de destinataire ne vaut qu'à la phrase suivante, et sous un autre numéro.
    a.whisper_to(&[key(&a, "Nolan")]);
    assert_eq!(slot(&a), first);
    a.whisper(0);
    heard(&a, &c);
    wait("nouveau destinataire", || slot(&a) != first);
    a.whisper(slot(&a));
    assert_eq!(heard_by(&a, &b, &c), (false, true), "vers Nolan seulement");
    a.hold(false);
    assert_eq!(a.state()["whisper"]["held"], false, "tout relâcher referme aussi le chuchotement");
    assert_eq!(heard_by(&a, &b, &c), (true, true), "retour au salon");
    // Un salon entier, sans y être.
    c.join(JEUX as u32, "");
    wait("Nolan a changé de salon", || c.state()["channel"] == JEUX);
    a.whisper_to(&[format!("c:{JEUX}")]);
    wait("salon choisi", || a.state()["whisper"]["to"][0]["kind"] == "c");
    a.whisper(slot(&a));
    assert_eq!(heard_by(&a, &b, &c), (false, true), "le salon visé, pas le mien");
    a.whisper(0);
    heard(&a, &b);
    // Un rôle : Nolan est commissaire, Camille non.
    let before = slot(&a);
    a.whisper_to(&["r:commissaire".into()]);
    wait("rôle choisi", || slot(&a) != before);
    a.whisper(slot(&a));
    assert_eq!(heard_by(&a, &b, &c), (false, true), "le rôle visé");
    a.whisper(0);
}

#[test]
fn a_whisper_never_falls_back_to_the_room() {
    let Trio { a, b, c, _admin, _rt, .. } = trio("personne");
    a.whisper_to(&[key(&a, "Camille")]);
    a.whisper(slot(&a));
    a.network_changed();
    wait("reconnexion", || a.state()["reconnections"] == 1 && a.state()["status"] == "online");
    assert_eq!(heard_by(&a, &b, &c), (true, false), "doigt resté posé pendant la coupure");
    drop(b);
    wait("Camille est partie", || a.state()["whisper"]["to"].as_array().unwrap().is_empty());
    assert!(heard(&a, &c) < 50.0, "plus personne à qui chuchoter : le salon n'entend rien");
    a.whisper(0);
    heard(&a, &c);
    wait("barre fermée", || slot(&a) == 0);
}

#[test]
fn answering_a_whisper_keeps_the_chosen_group() {
    let Trio { a, b, c, _admin, _rt, .. } = trio("Camille");
    a.whisper_to(&[key(&a, "Nolan"), format!("c:{JEUX}")]);
    b.whisper_to(&[key(&b, "Alex")]);
    b.whisper(slot(&b));
    assert!(heard(&b, &a) > 1000.0);
    wait("réponse proposée", || a.state()["whisper"]["reply"] == true);
    assert_eq!(a.state()["whisper"]["to"][0]["name"], "Camille");
    assert_eq!(c.state()["whisper"]["reply"], false, "les autres ne savent rien");
    b.whisper(0);
    thread::sleep(Duration::from_millis(600));
    a.whisper_close();
    wait("le groupe revient", || a.state()["whisper"]["to"].as_array().unwrap().len() == 2);
    assert_eq!(a.state()["whisper"]["reply"], false);
    a.whisper_close();
    wait("plus rien", || slot(&a) == 0);
}

/// Un son d'une note continue, ajouté comme le ferait l'application.
fn pad(d: &std::path::Path, seconds: f64, rate: u32) -> String {
    let pcm: Vec<u8> = (0..(seconds * rate as f64) as usize)
        .flat_map(|k| (((2.0 * std::f64::consts::PI * 440.0 * k as f64 / rate as f64).sin() * 12000.0) as i16).to_le_bytes())
        .collect();
    let (sound, length) = pads::add(d, &pcm, rate).unwrap();
    assert!((length as f64 - seconds).abs() < 0.01);
    sound
}

/// Micro silencieux pendant 500 ms : qui entend quelque chose ? Le premier est celui qui joue le son.
fn sound_heard(all: [&Phone; 3]) -> [bool; 3] {
    let n = (RATE / 50) as usize;
    let mut energy = [0f64; 3];
    let start = Instant::now();
    for i in 0..25u64 {
        all[0].mic(&vec![0; n]);
        for (p, e) in all.iter().zip(&mut energy) {
            let mut out = vec![0i16; n];
            p.fill(&mut out);
            if i >= 15 {
                *e += out.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / n as f64;
            }
        }
        thread::sleep((start + Duration::from_millis(20 * (i + 1))).saturating_duration_since(Instant::now()));
    }
    energy.map(|e| (e / 10.0).sqrt() > 1000.0)
}

/// Le silence revient : rien en route avant la mesure suivante.
fn quiet(all: [&Phone; 3]) {
    sound_heard(all);
    assert_eq!(sound_heard(all), [false; 3]);
}

#[test]
fn a_sound_goes_to_the_room_to_one_person_or_only_to_me() {
    let d = dir();
    let Trio { a, b, c, fp, _admin: admin, _rt } = trio_in(d.clone(), "personne");
    let all = [&a, &b, &c];
    let sound = pad(&d, 20.0, 44_100);
    let long = pad(&d, 31.0, RATE);
    let list = |to: &str, server: &str| {
        let p = |id: u64, sound: &str, to: &str| json!({"id": id, "name": "Note", "color": "#1d4ed8", "sound": sound, "volume": 80, "cut": true, "to": to, "to_name": "Camille", "server": server});
        pads::save(&d, &json!({"cols": 2, "pads": [p(1, &sound, ""), p(2, &sound, to), p(3, &long, "")]}).to_string()).unwrap();
    };
    list(&key(&a, "Camille"), &fp);
    let playing = |p: &Phone| p.state()["board"]["playing"].clone();
    assert!(b.play_pad(1, false).unwrap_err().contains("permission"), "sans le droit, rien ne part");
    let rights = |list: &[&str]| admin.save_group(false, "commissaire", "Commissaire", "#38bdf8", 60, list.iter().map(|r| r.to_string()).collect());
    rights(&["whisper", "soundboard"]);
    wait("droit reçu", || a.state()["board"]["can"] == true);
    assert_eq!(b.state()["board"]["can"], false);
    assert!(a.play_pad(3, false).unwrap_err().contains("Sons longs"));
    a.play_pad(3, true).unwrap();
    rights(&["whisper", "soundboard", "long_sounds"]);
    wait("long son accepté", || a.play_pad(3, false).is_ok());
    rights(&["whisper", "soundboard"]);
    wait("droit retiré : le son s'arrête", || playing(&a).is_null());
    quiet(all);

    a.play_pad(1, false).unwrap();
    assert_eq!(sound_heard(all), [true; 3], "tout le salon, et moi");
    assert_eq!((playing(&a)["id"].clone(), a.state()["board"]["cut"].clone()), (json!(1), json!(true)));
    a.stop_pad();
    assert!(playing(&a).is_null());
    quiet(all);

    a.play_pad(1, true).unwrap();
    assert_eq!(sound_heard(all), [true, false, false], "pour moi seul");
    // Un autre son remplace le premier : vers Camille seulement.
    a.play_pad(2, false).unwrap();
    sound_heard(all);
    assert_eq!(sound_heard(all), [true, true, false], "chuchoté à Camille");
    // Changer la cible de la voix pendant ce temps ne change pas celle du son.
    a.whisper_to(&[key(&a, "Nolan")]);
    assert_eq!(sound_heard(all), [true, true, false]);
    a.whisper_close();
    // Micro coupé : le son s'arrête, et on ne peut pas en relancer.
    a.set_muted(true);
    wait("son arrêté par le micro coupé", || playing(&a).is_null());
    assert!(a.play_pad(1, false).unwrap_err().contains("micro"));
    a.play_pad(1, true).unwrap();
    a.stop_pad();
    a.set_muted(false);
    quiet(all);

    // Le même choix sur un autre serveur ne désigne personne : refusé, jamais envoyé au salon.
    list("c:3", "autre-serveur");
    assert!(a.play_pad(2, false).unwrap_err().contains("Choisis"));
    list(&key(&a, "Camille"), &fp);
    // Une coupure arrête le son ; il ne reprend pas tout seul.
    a.play_pad(2, false).unwrap();
    a.network_changed();
    wait("reconnexion", || a.state()["reconnections"] == 1 && a.state()["status"] == "online");
    assert!(playing(&a).is_null());
    assert_eq!(sound_heard(all), [false; 3]);
    drop(b);
    wait("Camille est partie", || a.state()["count"] == 3);
    assert!(a.play_pad(2, false).unwrap_err().contains("Camille n'est pas connecté"));
}

#[test]
fn unused_sounds_are_erased_and_bad_ones_refused() {
    let d = dir();
    let (one, two) = (pad(&d, 0.5, RATE), pad(&d, 0.7, RATE));
    let files = || std::fs::read_dir(d.join("soundboard")).unwrap().count();
    assert_eq!(files(), 2);
    pads::save(&d, &json!({"pads": [{"id": 1, "sound": one}]}).to_string()).unwrap();
    assert_eq!((files(), pads::load(&d)["pads"][0]["sound"] == one), (1, true));
    assert_ne!(one, two);
    assert!(pads::save(&d, "{").is_err());
    assert_eq!(pads::load(&d)["pads"].as_array().unwrap().len(), 1, "une liste illisible ne remplace rien");
    assert!(pads::add(&d, &[], RATE).is_err() && pads::add(&d, &[0; 8], 0).is_err());
    assert!(pads::add(&d, &vec![0; 2 * 8000 * 301], 8000).unwrap_err().contains("5 minutes"));
}
