use std::path::PathBuf;

use riftcom_server::store::TokenStore;
use riftcom_server::{channels, groups, identity, Config, Server};

const USAGE: &str = "\
Riftcom serveur

USAGE:
    riftcom-server [adresse[:port]] (--password <mdp> | --no-password) [options]
    riftcom-server token <groupe> [options]       crée une clé de privilège à usage unique pour ce rôle

Le mot de passe peut aussi venir de la variable d'environnement RIFTCOM_PASSWORD
(préférable : un argument de ligne de commande est visible par les autres utilisateurs de la machine).

OPTIONS:
    --password <mdp>   mot de passe demandé aux clients
    --no-password      serveur ouvert à tous (à éviter hors réseau local)
    --key <fichier>    fichier de la clé d'identité du serveur (défaut : riftcom_server.key)
    --log-chat         écrire aussi le contenu des messages de chat dans le journal (désactivé par défaut)
    --channels <fich.> salons (défaut : riftcom_channels.json, créé s'il n'existe pas)
    --groups <fich.>   rôles et permissions (défaut : riftcom_groups.json, créé s'il n'existe pas)
    --identities <f.>  registre des utilisateurs : rôles, bans, pseudos imposés (défaut : riftcom_identities.json)
    --tokens <fich.>   clés de privilège en attente (défaut : riftcom_tokens.json)

Au tout premier démarrage, une clé de privilège ADMINISTRATEUR est affichée : à saisir (une seule fois) dans le
champ « Clé de privilège » de l'application pour devenir administrateur. En perdre une ? `riftcom-server token admin`.
";

struct Files {
    key: PathBuf,
    channels: PathBuf,
    groups: PathBuf,
    identities: PathBuf,
    tokens: PathBuf,
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(2);
}

fn main() -> std::io::Result<()> {
    let mut addr = "0.0.0.0:9987".to_string(); // port 9987 : celui de la voix TeamSpeak 3
    let mut password = std::env::var("RIFTCOM_PASSWORD").ok().filter(|p| !p.is_empty());
    let mut no_password = false;
    let mut log_chat = false;
    let mut files = Files {
        key: "riftcom_server.key".into(),
        channels: "riftcom_channels.json".into(),
        groups: "riftcom_groups.json".into(),
        identities: "riftcom_identities.json".into(),
        tokens: "riftcom_tokens.json".into(),
    };
    let mut token_for: Option<String> = None;

    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("token") {
        args.next();
        token_for = Some(args.next().unwrap_or_else(|| die("Usage : riftcom-server token <groupe>")));
    }
    while let Some(a) = args.next() {
        let mut path = |dst: &mut PathBuf| {
            if let Some(v) = args.next() {
                *dst = PathBuf::from(v);
            }
        };
        match a.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("riftcom-server {} (protocole {})", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION);
                return Ok(());
            }
            "--password" => password = args.next(),
            "--no-password" => no_password = true,
            "--log-chat" => log_chat = true,
            "--key" => path(&mut files.key),
            "--channels" => path(&mut files.channels),
            "--groups" => path(&mut files.groups),
            "--identities" => path(&mut files.identities),
            "--tokens" => path(&mut files.tokens),
            s if s.starts_with('-') => die(&format!("Option inconnue : {s}\n\n{USAGE}")),
            s => addr = if s.contains(':') { s.to_string() } else { format!("{s}:9987") },
        }
    }

    // « localhost » peut désigner l'adresse IPv6 (::1) : le serveur n'écouterait alors que là, et les clients en IPv4 ne le verraient pas.
    if let Some(port) = addr.strip_prefix("localhost:") {
        addr = format!("127.0.0.1:{port}");
    }

    let groups_cfg = groups::load_or_create(&files.groups).unwrap_or_else(|e| die(&format!("Erreur dans le fichier des rôles : {e}")));

    // Sous-commande : créer une clé de privilège (le serveur en marche la prendra en compte tout de suite).
    if let Some(group) = token_for {
        if groups_cfg.get(&group).is_none() {
            let names: Vec<String> = groups_cfg.groups.iter().map(|g| g.name.clone()).collect();
            die(&format!("Le rôle « {group} » n'existe pas. Rôles disponibles : {}", names.join(", ")));
        }
        let token = TokenStore::load(&files.tokens)?.create(&group)?;
        println!("Clé de privilège pour le rôle « {group} » (à usage unique) :\n\n    {token}\n\nÀ saisir dans le champ « Clé de privilège » de l'application, à la connexion.");
        return Ok(());
    }

    if password.is_none() && !no_password {
        die(&format!("Choisis explicitement : --password <mdp> (ou RIFTCOM_PASSWORD), ou --no-password.\n\n{USAGE}"));
    }
    if password.is_some() && no_password {
        die("--password et --no-password sont incompatibles.");
    }

    let (id, created) = identity::load_or_create(&files.key)?;
    let chans_cfg = channels::load_or_create(&files.channels).unwrap_or_else(|e| die(&format!("Erreur dans le fichier des salons : {e}")));
    if let Err(e) = chans_cfg.validate_groups(&groups_cfg.names()) {
        die(&format!("Erreur dans le fichier des salons : {e}"));
    }

    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let n_channels = chans_cfg.channels.len();
        let n_protected = chans_cfg.channels.iter().filter(|c| c.password.is_some()).count();
        let n_restricted = chans_cfg.channels.iter().filter(|c| !c.allowed_groups.is_empty()).count();
        let n_groups = groups_cfg.groups.len();
        let cfg = Config {
            password,
            channels: chans_cfg.channels,
            default_channel: Some(chans_cfg.default_channel),
            log_chat,
            groups: groups_cfg,
            identities_path: Some(files.identities.clone()),
            tokens_path: Some(files.tokens.clone()),
            channels_path: Some(files.channels.clone()),
            welcome_path: Some(files.groups.with_file_name("riftcom_welcome.json")), // à côté du fichier des rôles
            profile_path: Some(files.groups.with_file_name(riftcom_server::branding::PROFILE_FILE)),
            groups_path: Some(files.groups.clone()),
            next_channel_id: Some(chans_cfg.next_id),
            ..Config::default()
        };
        let mut server = Server::bind(&addr, id, cfg).await?;
        eprintln!("Riftcom {} (protocole {}) écoute sur {}", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION, server.local_addr()?);
        if created {
            eprintln!("Nouvelle clé d'identité créée : {}", files.key.display());
        }
        eprintln!("{n_channels} salons chargés depuis {} ({n_protected} avec mot de passe, {n_restricted} réservé(s) à des rôles)", files.channels.display());
        eprintln!("{n_groups} rôles chargés depuis {}", files.groups.display());
        eprintln!("Empreinte du serveur : {}", server.fingerprint());
        eprintln!("(Communique-la à tes utilisateurs : ils la vérifieront à leur première connexion.)");
        eprintln!("(Les heures du journal sont en UTC.)");
        if let Some(token) = server.bootstrap_admin_token()? {
            eprintln!();
            eprintln!("==================================================================");
            eprintln!(" PREMIÈRE CONFIGURATION : clé de privilège ADMINISTRATEUR");
            eprintln!();
            eprintln!("     {token}");
            eprintln!();
            eprintln!(" À saisir (une seule fois) dans le champ « Clé de privilège » de");
            eprintln!(" l'application, à ta première connexion. Elle te donne le rôle admin.");
            eprintln!(" (Une autre plus tard : riftcom-server token admin)");
            eprintln!("==================================================================");
            eprintln!();
        }
        server.run().await
    })
}
