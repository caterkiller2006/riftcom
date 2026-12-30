//! Le moteur du téléphone face à un vrai serveur : le « micro » et le « haut-parleur » sont simulés.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use riftcom_mobile::{Failure, Phone, RATE};
use riftcom_protocol::{fingerprint, ServerIdentity};
use riftcom_server::{Config, Server};

const PASSWORD: &str = "secret-de-test";
const JEUX: u64 = 3;

fn start_server(bind: &str) -> (String, String, tokio::runtime::Runtime) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let id = ServerIdentity::generate();
    let fp = fingerprint(&id.public());
    let cfg = Config { password: Some(PASSWORD.into()), ..Config::default() };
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
    assert_eq!(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, "").err(), Some(Failure::Unknown(fp.clone())));
    assert!(matches!(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, "AAAA-BBBB").err(), Some(Failure::Unknown(_))));
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, &fp).ok().expect("empreinte approuvée"));
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, "").ok().expect("empreinte mémorisée"));
    let e = Phone::connect(d, &addr, "Alex", "faux", "").err();
    assert_eq!(e, Some(Failure::Other("Mot de passe refusé.".into())));
}

#[test]
fn a_changed_fingerprint_is_never_accepted() {
    let (addr, fp, rt) = start_server("127.0.0.1:0");
    let d = dir();
    drop(Phone::connect(d.clone(), &addr, "Alex", PASSWORD, &fp).ok().unwrap());
    rt.shutdown_timeout(Duration::from_secs(2));
    let (_, new_fp, _rt) = start_server(&addr);
    let e = Phone::connect(d, &addr, "Alex", PASSWORD, &new_fp).err();
    assert_eq!(e, Some(Failure::Changed { expected: fp, got: new_fp }), "même en redonnant la nouvelle empreinte");
}

#[test]
fn voice_goes_through_and_the_buttons_really_cut_it() {
    let (addr, fp, _rt) = start_server("127.0.0.1:0");
    let a = Phone::connect(dir(), &addr, "Alex", PASSWORD, &fp).ok().unwrap();
    let b = Phone::connect(dir(), &addr, "Camille", PASSWORD, &fp).ok().unwrap();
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
    let a = Phone::connect(dir(), &addr, "Alex", PASSWORD, &fp).ok().unwrap();
    let b = Phone::connect(dir(), &addr, "Camille", PASSWORD, &fp).ok().unwrap();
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
