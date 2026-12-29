use std::path::{Path, PathBuf};

use riftcom_server::store::TokenStore;
use riftcom_server::{channels, groups, identity, Config, Server};

const USAGE: &str = "\
Riftcom serveur

USAGE:
    riftcom-server [adresse[:port]] (--password <mdp> | --no-password) [options]
    riftcom-server token <groupe> [options]       crée une clé de privilège à usage unique pour ce rôle

Le mot de passe peut aussi venir de la variable d'environnement RIFTCOM_PASSWORD
(préférable : un argument de ligne de commande est visible par les autres utilisateurs de la machine).

VARIABLES D'ENVIRONNEMENT (un argument l'emporte) :
    RIFTCOM_DATA, RIFTCOM_PORT, RIFTCOM_PASSWORD, RIFTCOM_PASSWORD_FILE (fichier qui contient le mot de passe),
    RIFTCOM_NO_PASSWORD=1, RIFTCOM_LOG_CHAT=1

OPTIONS:
    --password <mdp>   mot de passe demandé aux clients
    --no-password      serveur ouvert à tous (à éviter hors réseau local)
    --data <dossier>   dossier de tous les fichiers ci-dessous, créé s'il n'existe pas (défaut : le dossier courant)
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

#[derive(Debug, Default, PartialEq)]
struct Options {
    addr: String,
    password: Option<String>,
    no_password: bool,
    log_chat: bool,
    data: Option<PathBuf>,
    key: Option<PathBuf>,
    channels: Option<PathBuf>,
    groups: Option<PathBuf>,
    identities: Option<PathBuf>,
    tokens: Option<PathBuf>,
    token_for: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Parsed {
    Run(Box<Options>),
    Help,
    Version,
}

/// Arguments et variables d'environnement ; un argument l'emporte sur la variable correspondante.
fn parse(args: &[String], env: impl Fn(&str) -> Option<String>) -> Result<Parsed, String> {
    let env = |name: &str| env(name).filter(|v| !v.is_empty());
    let flag = |name: &str| match env(name).as_deref() {
        None | Some("0" | "false" | "no" | "non") => Ok(false),
        Some("1" | "true" | "yes" | "oui") => Ok(true),
        Some(v) => Err(format!("{name} : valeur « {v} » inconnue (1 ou 0).")),
    };
    let mut o = Options { data: env("RIFTCOM_DATA").map(PathBuf::from), log_chat: flag("RIFTCOM_LOG_CHAT")?, ..Options::default() };
    let (mut open, mut addr) = (false, None);
    let mut args = args.iter().cloned().peekable();
    if args.peek().map(String::as_str) == Some("token") {
        args.next();
        o.token_for = Some(args.next().ok_or("Usage : riftcom-server token <groupe>")?);
    }
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("Il manque la valeur de {a}."));
        match a.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "--password" => o.password = Some(value()?),
            "--no-password" => open = true,
            "--log-chat" => o.log_chat = true,
            "--data" => o.data = Some(value()?.into()),
            "--key" => o.key = Some(value()?.into()),
            "--channels" => o.channels = Some(value()?.into()),
            "--groups" => o.groups = Some(value()?.into()),
            "--identities" => o.identities = Some(value()?.into()),
            "--tokens" => o.tokens = Some(value()?.into()),
            s if s.starts_with('-') => return Err(format!("Option inconnue : {s}\n\n{USAGE}")),
            s => addr = Some(s.to_string()),
        }
    }
    let port = match env("RIFTCOM_PORT") {
        Some(p) => p.parse::<u16>().ok().filter(|p| *p > 0).ok_or(format!("RIFTCOM_PORT : « {p} » n'est pas un port (1 à 65535)."))?,
        None => 9987, // celui de la voix TeamSpeak 3
    };
    o.addr = match addr {
        Some(s) if s.contains(':') => s,
        Some(s) => format!("{s}:{port}"),
        None => format!("0.0.0.0:{port}"),
    };
    if o.password.is_none() && !open {
        o.password = env("RIFTCOM_PASSWORD");
        if let (None, Some(file)) = (&o.password, env("RIFTCOM_PASSWORD_FILE")) {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("Mot de passe illisible dans {file} : {e}"))?;
            let text = text.trim_end_matches(['\r', '\n']);
            if text.is_empty() {
                return Err(format!("Le fichier du mot de passe est vide : {file}"));
            }
            o.password = Some(text.to_string());
        }
    }
    o.no_password = open || flag("RIFTCOM_NO_PASSWORD")?;
    Ok(Parsed::Run(Box::new(o)))
}

impl Options {
    /// Un fichier désigné à part l'emporte ; les autres sont dans le dossier des données (par défaut, le dossier courant).
    fn files(&self) -> Files {
        let at = |own: &Option<PathBuf>, name: &str| own.clone().unwrap_or_else(|| self.data.clone().unwrap_or_default().join(name));
        Files {
            key: at(&self.key, "riftcom_server.key"),
            channels: at(&self.channels, "riftcom_channels.json"),
            groups: at(&self.groups, "riftcom_groups.json"),
            identities: at(&self.identities, "riftcom_identities.json"),
            tokens: at(&self.tokens, "riftcom_tokens.json"),
        }
    }
}

/// Crée le dossier des données ; sous Linux, il n'est lisible que par le compte du serveur.
fn create_data_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// Attend qu'on demande l'arrêt : Ctrl+C, ou sous Linux le signal qu'envoient systemd et Docker.
async fn stop_requested() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate())?;
        tokio::select! {
            _ = term.recv() => Ok(()),
            r = tokio::signal::ctrl_c() => r,
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(2);
}

fn main() -> std::io::Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse(&argv, |name| std::env::var(name).ok()) {
        Ok(Parsed::Run(o)) => *o,
        Ok(Parsed::Help) => {
            print!("{USAGE}");
            return Ok(());
        }
        Ok(Parsed::Version) => {
            println!("riftcom-server {} (protocole {})", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION);
            return Ok(());
        }
        Err(e) => die(&e),
    };
    let files = opts.files();
    if let Some(dir) = &opts.data {
        create_data_dir(dir).unwrap_or_else(|e| die(&format!("Dossier des données {} : {e}", dir.display())));
    }
    let Options { mut addr, password, no_password, log_chat, token_for, .. } = opts;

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
        let stop = stop_requested();
        tokio::pin!(stop);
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
        tokio::select! {
            r = server.run() => r,
            r = &mut stop => {
                eprintln!("Arrêt demandé : le serveur s'arrête.");
                r
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str], env: &[(&str, &str)]) -> Result<Options, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let env: Vec<(String, String)> = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        match parse(&args, |n| env.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()))? {
            Parsed::Run(o) => Ok(*o),
            p => Err(format!("{p:?}")),
        }
    }

    #[test]
    fn everything_can_come_from_the_environment_and_arguments_win() {
        let o = run(&[], &[]).unwrap();
        assert_eq!((o.addr.as_str(), o.password, o.no_password), ("0.0.0.0:9987", None, false));
        let env = [("RIFTCOM_PORT", "9988"), ("RIFTCOM_PASSWORD", "secret"), ("RIFTCOM_DATA", "donnees"), ("RIFTCOM_LOG_CHAT", "1")];
        let o = run(&[], &env).unwrap();
        assert_eq!((o.addr.as_str(), o.password.as_deref(), o.log_chat), ("0.0.0.0:9988", Some("secret"), true));
        assert_eq!(o.files().tokens, Path::new("donnees").join("riftcom_tokens.json"));
        let o = run(&["127.0.0.1", "--password", "autre", "--data", "la", "--groups", "roles.json"], &env).unwrap();
        assert_eq!((o.addr.as_str(), o.password.as_deref()), ("127.0.0.1:9988", Some("autre")));
        assert_eq!((o.files().key, o.files().groups), (Path::new("la").join("riftcom_server.key"), PathBuf::from("roles.json")));
        // « Ouvert » en argument : le mot de passe de l'environnement ne s'applique plus.
        let o = run(&["[::]:9000", "--no-password"], &env).unwrap();
        assert_eq!((o.addr.as_str(), o.password, o.no_password), ("[::]:9000", None, true));
        assert_eq!(run(&["token", "admin"], &env).unwrap().token_for.as_deref(), Some("admin"));
    }

    #[test]
    fn mistakes_are_refused() {
        for (args, env) in [
            (vec!["--port"], vec![]),
            (vec!["--password"], vec![]),
            (vec!["token"], vec![]),
            (vec![], vec![("RIFTCOM_PORT", "99999")]),
            (vec![], vec![("RIFTCOM_NO_PASSWORD", "peut-être")]),
            (vec![], vec![("RIFTCOM_PASSWORD_FILE", "ce-fichier-n-existe-pas")]),
        ] {
            assert!(run(&args, &env).is_err(), "{args:?} {env:?}");
        }
    }

    #[test]
    fn the_password_file_is_read_without_its_line_ending() {
        let f = std::env::temp_dir().join(format!("riftcom-mdp-{}", std::process::id()));
        std::fs::write(&f, "mot de passe #1 \r\n").unwrap();
        let path = f.to_str().unwrap();
        assert_eq!(run(&[], &[("RIFTCOM_PASSWORD_FILE", path)]).unwrap().password.as_deref(), Some("mot de passe #1 "));
        std::fs::write(&f, "\n").unwrap();
        assert!(run(&[], &[("RIFTCOM_PASSWORD_FILE", path)]).unwrap_err().contains("vide"));
        let _ = std::fs::remove_file(&f);
    }
}
