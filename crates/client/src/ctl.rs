//! `riftcom-ctl` : l'API de Riftcom en ligne de commande, pour automatiser l'administration d'un serveur
//! (recréer la liste des salons, fabriquer des clés de privilège…) depuis un script.
//!
//! Ce n'est pas une porte dérobée : l'outil se connecte comme n'importe quel client, avec sa propre identité, et n'a que
//! les droits de ses rôles. On lui donne le rôle `api` avec une clé de privilège (à usage unique), créée depuis l'écran
//! Admin Node ou par `riftcom-server token api`. Sans audio, sans fenêtre : il se connecte, fait sa commande, repart.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use riftcom_client::identity_store;
use riftcom_client::net;
use riftcom_client::session::Session;
use riftcom_client::state::Event;
use riftcom_client::trust::{KnownServers, Trust};

const USAGE: &str = "\
riftcom-ctl : administrer un serveur Riftcom depuis un script

USAGE:
    riftcom-ctl <serveur[:port]> [options] <commande>

COMMANDES:
    whoami                          afficher les rôles et permissions de cette identité
    channels export [fichier|-]     liste des salons en JSON (sur la sortie standard par défaut)
        --with-passwords              y inclure les mots de passe de salon (hachés)
    channels import <fichier|->     envoyer une liste de salons en JSON
        --replace                     supprimer les salons absents du fichier (leurs occupants vont dans le salon d'arrivée)
    token create <rôle>             fabriquer une clé de privilège à usage unique (affichée seule sur la sortie standard)

OPTIONS:
    --identity <fichier>   identité de l'outil (défaut : riftcom_api.key dans le dossier courant, créée au besoin).
                           Garde-la secrète, comme un mot de passe.
    --token <clé>          clé de privilège à utiliser (première connexion : rôle `api`)
    --password <mdp>       mot de passe du serveur (ou variable RIFTCOM_PASSWORD)
    --fingerprint <empr.>  empreinte attendue du serveur (obligatoire tant qu'il n'est pas connu de cette machine)
    --nick <nom>           pseudo (défaut : api)
    -h, --help             cette aide

Le résultat des commandes est écrit sur la sortie standard ; les messages et erreurs, sur la sortie d'erreur.
Code de sortie : 0 si tout s'est bien passé, 1 sinon.

EXEMPLE :
    riftcom-ctl srv.exemple.fr:9999 --password secret --token RFC-XXXX-XXXX-XXXX-XXXX --fingerprint AAAA-... whoami
    riftcom-ctl srv.exemple.fr:9999 --password secret --fingerprint AAAA-... channels import salons.json --replace
";

enum Cmd {
    Whoami,
    Export { file: Option<String>, passwords: bool },
    Import { file: String, replace: bool },
    TokenCreate { group: String },
}

struct Args {
    server: String,
    identity: String,
    token: String,
    password: String,
    fingerprint: Option<String>,
    nick: String,
    cmd: Cmd,
}

fn parse_args(argv: &[String]) -> Result<Option<Args>, String> {
    let mut server = None;
    let mut a = Args {
        server: String::new(),
        identity: "riftcom_api.key".into(),
        token: String::new(),
        password: std::env::var("RIFTCOM_PASSWORD").unwrap_or_default(),
        fingerprint: None,
        nick: "api".into(),
        cmd: Cmd::Whoami,
    };
    let (mut words, mut with_pw, mut replace) = (Vec::<String>::new(), false, false);
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} attend une valeur"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--identity" => a.identity = val("--identity")?,
            "--token" => a.token = val("--token")?,
            "--password" => a.password = val("--password")?,
            "--fingerprint" => a.fingerprint = Some(val("--fingerprint")?),
            "--nick" => a.nick = val("--nick")?,
            "--with-passwords" => with_pw = true,
            "--replace" => replace = true,
            s if s.starts_with('-') && s != "-" => return Err(format!("option inconnue : {s}")),
            s if server.is_none() => server = Some(s.to_string()),
            s => words.push(s.to_string()),
        }
    }
    a.server = server.ok_or("il manque l'adresse du serveur")?;
    let w: Vec<&str> = words.iter().map(String::as_str).collect();
    a.cmd = match w.as_slice() {
        ["whoami"] => Cmd::Whoami,
        ["channels", "export"] => Cmd::Export { file: None, passwords: with_pw },
        ["channels", "export", f] => Cmd::Export { file: (*f != "-").then(|| f.to_string()), passwords: with_pw },
        ["channels", "import", f] => Cmd::Import { file: f.to_string(), replace },
        ["token", "create", g] => Cmd::TokenCreate { group: g.to_string() },
        [] => return Err("il manque la commande (whoami, channels export, channels import, token create)".into()),
        other => return Err(format!("commande inconnue : {}", other.join(" "))),
    };
    if (with_pw && !matches!(a.cmd, Cmd::Export { .. })) || (replace && !matches!(a.cmd, Cmd::Import { .. })) {
        return Err("--with-passwords ne va qu'avec « channels export », --replace qu'avec « channels import »".into());
    }
    Ok(Some(a))
}

/// Compare deux empreintes sans tenir compte de la casse, des tirets ni des espaces.
fn same_fingerprint(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.chars().filter(|c| c.is_ascii_hexdigit()).map(|c| c.to_ascii_uppercase()).collect::<String>();
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

/// Attend un événement qui satisfait `pick`, au plus `secs` secondes ; une notice du serveur (refus) devient une erreur.
fn wait_for<T>(session: &Session, secs: u64, mut pick: impl FnMut(&Event) -> Option<T>) -> Result<T, String> {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if session.is_lost() {
            return Err("connexion perdue".into());
        }
        match session.next_event(Duration::from_millis(200)) {
            Some(Event::Kicked { reason, .. }) => return Err(format!("exclu du serveur ({reason})")),
            Some(Event::Notice(t)) => return Err(t),
            Some(ev) => {
                if let Some(v) = pick(&ev) {
                    return Ok(v);
                }
            }
            None => {}
        }
    }
    Err("le serveur n'a pas répondu à temps".into())
}

fn read_input(file: &str) -> Result<String, String> {
    let mut text = String::new();
    if file == "-" {
        std::io::stdin().read_to_string(&mut text).map_err(|e| format!("lecture de l'entrée standard : {e}"))?;
    } else {
        text = std::fs::read_to_string(file).map_err(|e| format!("lecture de {file} : {e}"))?;
    }
    Ok(text)
}

fn run(a: Args) -> Result<(), String> {
    let known = KnownServers::at(KnownServers::default_path());
    let wanted = a.fingerprint.clone();
    let mut trust = |host: &str, key: &[u8; 32]| -> bool {
        let fp = riftcom_protocol::fingerprint(key);
        // Jamais de confiance automatique : l'empreinte doit être donnée (ou déjà connue de cette machine), et correcte.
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
    let identity = identity_store::load_or_create(std::path::Path::new(&a.identity)).map_err(|e| format!("identité illisible ({}) : {e}", a.identity))?;
    let conn = net::connect(&a.server, &a.nick, 0, &a.password, &identity, &a.token, &mut trust).map_err(|e| format!("connexion impossible : {e}"))?;
    let session = Session::start(conn, false).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        wait_for(&session, 10, |ev| matches!(ev, Event::Synced).then_some(()))?;
        let st = session.snapshot();
        match &a.cmd {
            Cmd::Whoami => {
                println!("rôles : {}", if st.my_groups.is_empty() { "(aucun)".to_string() } else { st.my_groups.join(", ") });
                println!("permissions : {}", if st.my_permissions.is_empty() { "(aucune)".to_string() } else { st.my_permissions.iter().cloned().collect::<Vec<_>>().join(", ") });
                println!("serveur : {} (protocole {})", st.server_version, riftcom_protocol::frame::VERSION);
            }
            Cmd::Export { file, passwords } => {
                session.request_channels_export(*passwords);
                let json = wait_for(&session, 15, |ev| match ev {
                    Event::ChannelsExported { json } => Some(json.clone()),
                    _ => None,
                })?;
                match file {
                    Some(f) => {
                        std::fs::write(f, &json).map_err(|e| format!("écriture de {f} : {e}"))?;
                        eprintln!("{} salon(s) exporté(s) dans {f}.", json.matches("\"name\"").count());
                    }
                    None => {
                        let mut out = std::io::stdout().lock();
                        out.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
                        let _ = out.flush();
                    }
                }
            }
            Cmd::Import { file, replace } => {
                let json = read_input(file)?;
                if !session.import_channels(&json, *replace) {
                    return Err(format!("fichier vide ou trop gros (maximum {} Ko)", riftcom_protocol::MAX_DOC / 1024));
                }
                let (ok, text) = wait_for(&session, 20, |ev| match ev {
                    Event::ChannelsImported { ok, text } => Some((*ok, text.clone())),
                    _ => None,
                })?;
                if !ok {
                    return Err(text);
                }
                eprintln!("{text}");
            }
            Cmd::TokenCreate { group } => {
                session.create_token(group);
                let token = wait_for(&session, 10, |ev| match ev {
                    Event::TokenCreated { token, .. } => Some(token.clone()),
                    _ => None,
                })?;
                println!("{token}");
            }
        }
        Ok(())
    })();
    session.shutdown();
    result
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "-V" || a == "--version") {
        println!("riftcom-ctl {} (protocole {})", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION);
        return;
    }
    match parse_args(&argv) {
        Ok(Some(a)) => {
            riftcom_client::trust::migrate_legacy_config_default();
            if let Err(e) = run(a) {
                eprintln!("Erreur : {e}");
                std::process::exit(1);
            }
        }
        Ok(None) => print!("{USAGE}"),
        Err(e) => {
            eprintln!("Erreur : {e}\n\n{USAGE}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Result<Option<Args>, String> {
        parse_args(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands_and_options_are_parsed() {
        let a = args("srv:9999 --password p --token RFC-A --fingerprint AB-CD channels import salons.json --replace").unwrap().unwrap();
        assert_eq!((a.server.as_str(), a.password.as_str(), a.token.as_str()), ("srv:9999", "p", "RFC-A"));
        assert!(matches!(a.cmd, Cmd::Import { ref file, replace: true } if file == "salons.json"));
        let a = args("srv channels export --with-passwords").unwrap().unwrap();
        assert!(matches!(a.cmd, Cmd::Export { file: None, passwords: true }));
        let a = args("srv channels export out.json").unwrap().unwrap();
        assert!(matches!(a.cmd, Cmd::Export { file: Some(ref f), passwords: false } if f == "out.json"));
        let a = args("srv token create api").unwrap().unwrap();
        assert!(matches!(a.cmd, Cmd::TokenCreate { ref group } if group == "api"));
        assert!(matches!(args("srv whoami").unwrap().unwrap().cmd, Cmd::Whoami));
        assert!(args("--help").unwrap().is_none());
    }

    #[test]
    fn mistakes_are_reported() {
        assert!(args("srv").is_err(), "pas de commande");
        assert!(args("srv channels").is_err());
        assert!(args("srv whoami --replace").is_err(), "--replace seulement pour import");
        assert!(args("srv token create api --with-passwords").is_err());
        assert!(args("srv --bidule whoami").is_err());
        assert!(args("whoami").is_err(), "« whoami » est pris pour le serveur, la commande manque");
    }

    #[test]
    fn fingerprints_compare_loosely_but_never_empty() {
        assert!(same_fingerprint("ab12-cd34", "AB12CD34"));
        assert!(same_fingerprint(" AB12 CD34 ", "ab12-cd34"));
        assert!(!same_fingerprint("AB12", "AB13"));
        assert!(!same_fingerprint("", ""));
        assert!(!same_fingerprint("zzzz", "zzzz"), "rien d'hexadécimal : jamais égal");
    }
}
