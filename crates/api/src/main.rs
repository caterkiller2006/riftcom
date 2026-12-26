//! `riftcom-api` : service REST (HTTPS) pour automatiser un serveur Riftcom. Voir README, section « API REST ».

use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use riftcom_api::{keys, router, tls, AppState, Gateway};
use riftcom_client::net;
use riftcom_client::session::Session;
use riftcom_client::trust::{KnownServers, Trust};
use riftcom_client::identity_store;

const USAGE: &str = "\
riftcom-api : API REST (HTTPS) pour automatiser un serveur Riftcom

USAGE:
    riftcom-api <serveur[:port]> [options]        démarrer le service
    riftcom-api key new <nom> [--keys <fichier>]  créer une clé d'API (affichée une seule fois)
    riftcom-api key list|remove <nom> [--keys <fichier>]

Le service se connecte au serveur Riftcom comme un client, avec le rôle (et donc les droits) de son identité : crée-lui un rôle
adapté (« api » par défaut) et une clé de privilège à usage unique pour la première connexion.

CONNEXION AU SERVEUR RIFTCOM :
    --identity <fichier>   identité du service (défaut : riftcom_api.key, créée au besoin ; à garder secrète)
    --token <clé>          clé de privilège (première connexion seulement)
    --password <mdp>       mot de passe du serveur (ou variable RIFTCOM_PASSWORD)
    --fingerprint <empr.>  empreinte attendue du serveur (obligatoire tant qu'il n'est pas connu de cette machine)
    --nick <nom>           pseudo (défaut : api)

SERVICE HTTPS :
    --listen <adr:port>    adresse d'écoute (défaut : 127.0.0.1:8443 ; 0.0.0.0:8443 pour tout le réseau)
    --cert <fichier.pem>   certificat HTTPS (défaut : riftcom_api_cert.pem)
    --key <fichier.pem>    clé privée du certificat (défaut : riftcom_api_key.pem)
    --self-signed          créer un certificat auto-signé s'il n'existe pas (l'empreinte s'affiche au démarrage)
    --tls-name <nom>       nom ou adresse IP à inscrire dans le certificat auto-signé (répétable)
    --keys <fichier>       clés d'API autorisées (défaut : riftcom_api_keys.json)
";

struct Args {
    server: String,
    identity: String,
    token: String,
    password: String,
    fingerprint: Option<String>,
    nick: String,
    listen: SocketAddr,
    cert: PathBuf,
    key: PathBuf,
    self_signed: bool,
    names: Vec<String>,
    keys: PathBuf,
}

fn parse(argv: &[String]) -> Result<Option<Args>, String> {
    let mut a = Args {
        server: String::new(),
        identity: "riftcom_api.key".into(),
        token: String::new(),
        password: std::env::var("RIFTCOM_PASSWORD").unwrap_or_default(),
        fingerprint: None,
        nick: "api".into(),
        listen: "127.0.0.1:8443".parse().unwrap(),
        cert: "riftcom_api_cert.pem".into(),
        key: "riftcom_api_key.pem".into(),
        self_signed: false,
        names: Vec::new(),
        keys: "riftcom_api_keys.json".into(),
    };
    let mut server = None;
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        let mut val = |n: &str| it.next().cloned().ok_or_else(|| format!("{n} attend une valeur"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--identity" => a.identity = val("--identity")?,
            "--token" => a.token = val("--token")?,
            "--password" => a.password = val("--password")?,
            "--fingerprint" => a.fingerprint = Some(val("--fingerprint")?),
            "--nick" => a.nick = val("--nick")?,
            "--listen" => a.listen = val("--listen")?.parse().map_err(|_| "--listen : adresse:port attendu (ex. 127.0.0.1:8443)")?,
            "--cert" => a.cert = val("--cert")?.into(),
            "--key" => a.key = val("--key")?.into(),
            "--self-signed" => a.self_signed = true,
            "--tls-name" => a.names.push(val("--tls-name")?),
            "--keys" => a.keys = val("--keys")?.into(),
            s if s.starts_with('-') => return Err(format!("option inconnue : {s}")),
            s if server.is_none() => server = Some(s.to_string()),
            s => return Err(format!("argument inattendu : {s}")),
        }
    }
    a.server = server.ok_or("il manque l'adresse du serveur Riftcom")?;
    Ok(Some(a))
}

fn same_fingerprint(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.chars().filter(|c| c.is_ascii_hexdigit()).map(|c| c.to_ascii_uppercase()).collect::<String>();
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

/// `riftcom-api key new|list|remove …`
fn key_command(argv: &[String]) -> Result<(), String> {
    let mut keys_path = PathBuf::from("riftcom_api_keys.json");
    let mut words = Vec::new();
    let mut it = argv.iter();
    while let Some(a) = it.next() {
        if a == "--keys" {
            keys_path = it.next().ok_or("--keys attend une valeur")?.into();
        } else {
            words.push(a.as_str());
        }
    }
    let mut store = keys::KeyStore::load(&keys_path).map_err(|e| e.to_string())?;
    match words.as_slice() {
        ["new", name] => {
            let role = "";
            let key = keys::generate();
            store.add(name, &key, &role)?;
            store.save(&keys_path).map_err(|e| format!("écriture de {} : {e}", keys_path.display()))?;
            println!("{key}");
            eprintln!("Clé « {name} » créée. Elle ne sera plus affichée : note-la maintenant ; seule son empreinte est enregistrée dans {}.", keys_path.display());
            Ok(())
        }
        ["list"] => {
            for (n, _) in store.list() {
                println!("{n}");
            }
            Ok(())
        }
        ["remove", name] => {
            if !store.remove(name) {
                return Err(format!("aucune clé nommée « {name} »"));
            }
            store.save(&keys_path).map_err(|e| e.to_string())?;
            eprintln!("Clé « {name} » retirée.");
            Ok(())
        }
        _ => Err("usage : riftcom-api key new <nom> | list | remove <nom>".into()),
    }
}

fn run(a: Args) -> Result<(), String> {
    let store = keys::KeyStore::load(&a.keys).map_err(|e| e.to_string())?;
    if store.is_empty() {
        return Err(format!("aucune clé d'API dans {} : crée-en une avec « riftcom-api key new <nom> »", a.keys.display()));
    }
    let material = tls::prepare(&a.cert, &a.key, a.self_signed, &a.names).map_err(|e| e.to_string())?;
    if !a.listen.ip().is_loopback() && material.self_signed {
        eprintln!("Attention : service ouvert au réseau avec un certificat auto-signé ; vérifie bien l'empreinte côté client.");
    }

    // --- connexion au serveur Riftcom (même règles de confiance que riftcom-ctl : jamais d'empreinte acceptée par défaut)
    let known = KnownServers::at(KnownServers::default_path());
    let wanted = a.fingerprint.clone();
    let mut trust = |host: &str, key: &[u8; 32]| -> bool {
        let fp = riftcom_protocol::fingerprint(key);
        if let Some(w) = &wanted {
            if same_fingerprint(w, &fp) {
                return true;
            }
            eprintln!("Empreinte du serveur {host} : {fp}\nCe n'est pas celle qui est attendue ({w}) : connexion abandonnée.");
            return false;
        }
        match known.check(host, &fp) {
            Trust::Known => true,
            Trust::Unknown => {
                eprintln!("Serveur {host} inconnu de cette machine (empreinte {fp}).\nRelance avec --fingerprint {fp} après avoir vérifié qu'elle est bien celle de ton serveur.");
                false
            }
            Trust::Mismatch { expected } => {
                eprintln!("!!! L'IDENTITÉ DU SERVEUR {host} A CHANGÉ (mémorisée : {expected}, présentée : {fp}) : connexion abandonnée.");
                false
            }
        }
    };
    riftcom_client::trust::migrate_legacy_config_default();
    let identity = identity_store::load_or_create(std::path::Path::new(&a.identity)).map_err(|e| format!("identité illisible ({}) : {e}", a.identity))?;
    let conn = net::connect(&a.server, &a.nick, 0, &a.password, &identity, &a.token, &mut trust).map_err(|e| format!("connexion impossible : {e}"))?;
    let session = Session::start(conn, false).map_err(|e| e.to_string())?;
    if !session.wait_synced(Duration::from_secs(10)) {
        return Err("le serveur n'a pas envoyé l'état initial".into());
    }
    std::thread::sleep(Duration::from_millis(400)); // les droits arrivent juste après l'état initial
    let gw = Arc::new(Gateway::new(session));
    {
        let st = gw.snapshot();
        eprintln!("Connecté à {} (rôles : {}).", a.server, if st.my_groups.is_empty() { "aucun".into() } else { st.my_groups.join(", ") });
    }
    // Connexion perdue : on s'arrête, le gestionnaire de services (tâche planifiée, systemd…) relance un processus neuf.
    {
        let gw = gw.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            if gw.is_lost() {
                eprintln!("Connexion au serveur Riftcom perdue : arrêt (relance automatique attendue).");
                std::process::exit(2);
            }
        });
    }

    let app = router(AppState::shared(gw, store));
    eprintln!("API HTTPS sur https://{}  — empreinte SHA-256 du certificat :\n  {}", a.listen, material.fingerprint);
    let _ = std::io::stderr().flush();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let cfg = axum_server::tls_rustls::RustlsConfig::from_pem_file(&a.cert, &a.key).await.map_err(|e| format!("certificat HTTPS : {e}"))?;
        axum_server::bind_rustls(a.listen, cfg).serve(app.into_make_service()).await.map_err(|e| format!("service HTTPS : {e}"))
    })
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "-V" || a == "--version") {
        println!("riftcom-api {} (protocole {})", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION);
        return;
    }
    let result = if argv.first().map(String::as_str) == Some("key") {
        key_command(&argv[1..])
    } else {
        match parse(&argv) {
            Ok(Some(a)) => run(a),
            Ok(None) => {
                print!("{USAGE}");
                Ok(())
            }
            Err(e) => {
                eprintln!("Erreur : {e}\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    };
    if let Err(e) = result {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}
