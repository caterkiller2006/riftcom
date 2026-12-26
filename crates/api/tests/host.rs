//! L'API hébergée par l'application serveur : démarrage automatique, rôle « api » obtenu seul, clés, arrêt.

use riftcom_api::host::{ApiHost, ApiSettings};
use riftcom_server::groups::{self, Group};
use riftcom_server::host::{self, HostSettings};

fn free_udp_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}
fn free_tcp_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[test]
fn the_api_starts_inside_the_server_app_by_itself_and_stops_cleanly() {
    let dir = std::env::temp_dir().join(format!("riftcom-apihost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // Un rôle propre à une clé (créé avant le démarrage du serveur, comme le ferait l'Admin Node).
    std::fs::create_dir_all(&dir).unwrap();
    let mut cfg = groups::default_config();
    let perms = ["manage_channels".to_string()].into_iter().collect();
    cfg.groups.push(Group { name: "api_sms".into(), display: "API SMS".into(), color: "#22c55e".into(), priority: 40, permissions: perms });
    std::fs::write(dir.join("riftcom_groups.json"), groups::to_json(&cfg)).unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let udp = free_udp_port();
    let settings = HostSettings { port: udp, password: Some("mdp-serveur".into()), ..HostSettings::default() };
    let running = rt.block_on(host::start(&dir, &settings)).unwrap();
    let server = Some((udp, settings.password.clone(), running.fingerprint.clone()));

    let tcp = free_tcp_port();
    let mut api = ApiHost::new(dir.clone());
    assert!(!api.status().enabled && !api.status().running, "désactivée par défaut");

    // Activation : rôle « api » obtenu tout seul, HTTPS prêt, réglages enregistrés.
    api.apply(ApiSettings { enabled: true, port: tcp, expose_network: false }, server.clone()).unwrap();
    let st = api.status();
    assert!(st.running, "{:?}", st.error);
    assert!(st.cert_fingerprint.as_deref().is_some_and(|f| f.len() == 95), "{:?}", st.cert_fingerprint);
    assert_eq!(st.url.as_deref(), Some(format!("https://127.0.0.1:{tcp}").as_str()));
    assert!(std::net::TcpStream::connect(("127.0.0.1", tcp)).is_ok(), "le port répond");
    assert_eq!(ApiSettings::load(&dir).port, tcp);

    // Clés d'API : créées (affichées une fois), listées, retirées ; le service reste en marche.
    let key = api.key_new("domotique", "", server.clone()).unwrap();
    assert!(key.starts_with("RFA-"));
    assert!(api.key_new("domotique", "", server.clone()).is_err(), "nom déjà pris");
    assert!(api.key_new("autre", "role_inconnu", server.clone()).unwrap_err().contains("n'existe pas"), "rôle inexistant refusé");
    let ks = api.status().keys;
    assert_eq!((ks.len(), ks[0].name.as_str(), ks[0].role.as_str(), ks[0].connected), (1, "domotique", "api", true), "{ks:?}");
    assert!(api.status().running);
    assert!(!std::fs::read_to_string(dir.join("riftcom_api_keys.json")).unwrap().contains(&key), "seule l'empreinte est conservée");
    // Vrai appel HTTPS (si `curl` est présent) : sans clé 401, avec la clé 200 et le rôle « api » sur /v1/me.
    if let Ok(out) = std::process::Command::new("curl").args(["-k", "-s", "-o", "/dev/null", "-w", "%{http_code}", &format!("https://127.0.0.1:{tcp}/v1/me")]).output() {
        assert_eq!(String::from_utf8_lossy(&out.stdout), "401");
        let out = std::process::Command::new("curl").args(["-k", "-s", "-H", &format!("Authorization: Bearer {key}"), &format!("https://127.0.0.1:{tcp}/v1/me")]).output().unwrap();
        let body = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(body.contains("\"api\""), "{body}");
    }

    // Une clé avec son propre rôle : connexion à part, pseudo = nom de la clé, droits du rôle choisi.
    let sms = api.key_new("sms", "api_sms", server.clone()).unwrap();
    let st = api.status();
    assert!(st.keys.iter().all(|k| k.connected), "{:?}", st.keys);
    assert!(api.roles().iter().any(|(n, _)| n == "api_sms"));
    if let Ok(out) = std::process::Command::new("curl").args(["-k", "-s", "-H", &format!("Authorization: Bearer {sms}"), &format!("https://127.0.0.1:{tcp}/v1/me")]).output() {
        let body = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(body.contains("\"api_sms\"") && !body.contains("\"api\""), "{body}");
        let out = std::process::Command::new("curl").args(["-k", "-s", "-H", &format!("Authorization: Bearer {key}"), &format!("https://127.0.0.1:{tcp}/v1/users")]).output().unwrap();
        let users = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(users.contains("\"nick\":\"sms\"") && users.contains("\"nick\":\"domotique\""), "chaque clé a son pseudo : {users}");
    }
    api.key_remove("sms", server.clone()).unwrap();
    api.key_remove("domotique", server.clone()).unwrap();
    assert!(api.status().keys.is_empty());

    // Redémarrage : le service tourne même sans clé (toutes les requêtes y sont refusées en 401).
    api.sync(server.clone());
    assert!(api.status().running, "{:?}", api.status().error);

    // Une autre empreinte de serveur est refusée.
    api.sync(Some((udp, settings.password.clone(), "AAAA-BBBB".into())));
    let st = api.status();
    assert!(st.running, "sans clé, aucune connexion à établir");

    // Réglage impossible (port occupé) : erreur claire et ancien réglage conservé.
    api.sync(server.clone());
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = busy.local_addr().unwrap().port();
    let err = api.apply(ApiSettings { enabled: true, port: busy_port, expose_network: false }, server.clone()).unwrap_err();
    assert!(err.contains("déjà utilisé"), "{err}");
    assert_eq!(api.settings.port, tcp, "ancien port conservé");
    assert!(api.status().running, "l'ancien service a repris");

    // Arrêt : le port est libéré.
    api.apply(ApiSettings { enabled: false, port: tcp, expose_network: false }, server).unwrap();
    assert!(!api.status().running);
    assert!(std::net::TcpListener::bind(("127.0.0.1", tcp)).is_ok(), "port libéré");
    rt.block_on(running.stop());
}
