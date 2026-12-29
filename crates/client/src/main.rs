use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::DeviceTrait;
use riftcom_client::audio;
use riftcom_client::codec::{FRAME, SAMPLE_RATE};
use riftcom_client::identity_store;
use riftcom_client::net;
use riftcom_client::session::Session;
use riftcom_client::state::Event;
use riftcom_client::trust::{KnownServers, Trust};

const USAGE: &str = "\
Riftcom client (jalon 4a : salons, utilisateurs, chat)

USAGE:
    riftcom-client <serveur[:port]> [options]
    riftcom-client --list

OPTIONS:
    --nick <nom>       pseudo (défaut : nom de session)
    --channel <n>      salon à rejoindre (défaut : celui d'arrivée du serveur)
    --password <mdp>   mot de passe du serveur (ou variable RIFTCOM_PASSWORD)
    --token <clé>      clé de privilège (rôle administrateur, commissaire…), à utiliser une seule fois
    --yes              accepter sans demander l'empreinte d'un serveur INCONNU (déconseillé ;
                       ne s'applique jamais à une empreinte qui a changé)
    --in <texte>       micro dont le nom contient <texte> (voir --list)
    --out <texte>      sortie dont le nom contient <texte> (voir --list)
    --vad <seuil>      seuil de détection de voix, 0 = toujours émettre (défaut : 0.01)
    --tone             émettre un la 440 Hz synthétique au lieu du micro (test sans micro)
    --listen-only      ne pas utiliser le micro
    --verbose          afficher niveau du micro et latence réseau
    --list             lister les périphériques audio puis quitter

COMMANDES, une fois connecté (tout autre texte est envoyé comme message dans ton salon) :
    /channels          afficher les salons et qui s'y trouve   (* = en train de parler)
    /join <n> [mdp]    aller dans le salon <n> (avec son mot de passe s'il en demande un)
    /mute              couper / rétablir le micro
    /kick <pseudo> [motif]         exclure (selon tes droits)
    /ban <pseudo> [motif]          bannir l'identité
    /rename <pseudo> <nouveau|->   imposer un pseudo (« - » : lever l'imposition)
    /role <pseudo> +<rôle>|-<rôle> donner / retirer un rôle
    /deaf              couper / rétablir le casque (coupe aussi le micro)
    /help              cette aide
    /quit              quitter
";

const HELP: &str = "Commandes : /channels, /join <n> [mot de passe], /msg <pseudo> <texte> (message privé), /mute, /deaf, /quit, et si tu as les droits : /kick, /ban, /rename, /role ; tout autre texte = message dans ton salon.";

struct Args {
    server: String,
    nick: String,
    channel: u32,
    password: String,
    token: String,
    yes: bool,
    input: Option<String>,
    output: Option<String>,
    vad: f32,
    tone: bool,
    listen_only: bool,
    verbose: bool,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut it = std::env::args().skip(1);
    let mut server = None;
    let mut a = Args {
        server: String::new(),
        nick: std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "invité".into()),
        channel: 0, // 0 : n'existe pas, le serveur choisit son salon d'arrivée
        password: std::env::var("RIFTCOM_PASSWORD").unwrap_or_default(),
        token: String::new(),
        yes: false,
        input: None,
        output: None,
        vad: 0.01,
        tone: false,
        listen_only: false,
        verbose: false,
    };
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} attend une valeur"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "-V" | "--version" => {
                println!("riftcom-client {} (protocole {})", env!("CARGO_PKG_VERSION"), riftcom_protocol::frame::VERSION);
                std::process::exit(0);
            }
            "--list" => {
                audio::list_devices();
                std::process::exit(0);
            }
            "--nick" => a.nick = val("--nick")?,
            "--channel" => a.channel = val("--channel")?.parse().map_err(|_| "--channel : entier attendu")?,
            "--password" => a.password = val("--password")?,
            "--token" => a.token = val("--token")?,
            "--yes" => a.yes = true,
            "--in" => a.input = Some(val("--in")?),
            "--out" => a.output = Some(val("--out")?),
            "--vad" => a.vad = val("--vad")?.parse().map_err(|_| "--vad : nombre attendu (ex. 0.01)")?,
            "--tone" => a.tone = true,
            "--listen-only" => a.listen_only = true,
            "--verbose" => a.verbose = true,
            s if s.starts_with('-') => return Err(format!("option inconnue : {s}")),
            s => server = Some(s.to_string()),
        }
    }
    a.server = server.ok_or("il manque l'adresse du serveur")?;
    Ok(Some(a))
}

fn print_event(s: &Session, ev: &Event) {
    s.apply_channel_bitrate();
    let state = s.snapshot();
    match ev {
        Event::Synced => {
            eprintln!("\nTu es connecté. Salons :\n{}", state.render_tree(&s.speaking()));
            eprintln!("{HELP}\n");
        }
        Event::ChannelsChanged => {}
        Event::UserJoined { nick, channel, .. } => eprintln!("[+] {nick} arrive dans « {} »", state.channel_name(*channel)),
        Event::UserLeft { nick, .. } => eprintln!("[-] {nick} est parti"),
        Event::UserMoved { nick, channel, .. } => eprintln!("[>] {nick} va dans « {} »", state.channel_name(*channel)),
        Event::UserState { nick, muted, deafened, .. } => {
            let what = if *deafened { "casque coupé" } else if *muted { "micro coupé" } else { "de retour" };
            eprintln!("[~] {nick} : {what}");
        }
        Event::AvatarChanged { .. } | Event::AvatarReceived { .. } | Event::BansChanged | Event::WelcomeChanged | Event::ServerProfileChanged => {}
        Event::TokenCreated { group, token } => eprintln!("[clé] pour le rôle « {group} » : {token}"),
        Event::ChannelsExported { json } => println!("{json}"),
        Event::ChannelsImported { ok, text } => eprintln!("[import] {}{text}", if *ok { "" } else { "refusé : " }),
        Event::MutedByUser { nick, on, .. } => eprintln!("[~] {nick} {} votre son", if *on { "a coupé" } else { "a rétabli" }),
        Event::UserSilenced { nick, on, .. } => eprintln!("[~] {nick} : {}", if *on { "réduit au silence" } else { "parole rendue" }),
        Event::Chat(m) => eprintln!("[{}] <{}> {}", state.channel_name(m.channel), m.nick, m.text),
        Event::Private(m) => eprintln!("[MP de {}] {}", m.nick, m.text),
        Event::Notice(t) => eprintln!("[!] {t}"),
        Event::RolesChanged => {}
        Event::UserRenamed { old, nick, .. } => eprintln!("[~] {old} s'appelle maintenant {nick}"),
        Event::Kicked { reason, banned } => {
            let why = if reason.is_empty() { String::new() } else { format!(" Motif : {reason}") };
            eprintln!("[!] Tu as été {} du serveur.{why}", if *banned { "banni" } else { "exclu" });
        }
    }
}

/// Retrouve un utilisateur par son pseudo (sans tenir compte de la casse) ou par `#numéro` de session.
fn find_user(session: &Session, who: &str) -> Result<u32, String> {
    let state = session.snapshot();
    if let Some(n) = who.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()) {
        return state.users.contains_key(&n).then_some(n).ok_or_else(|| format!("Aucun utilisateur #{n}."));
    }
    let found: Vec<u32> = state.users.values().filter(|u| u.nick.eq_ignore_ascii_case(who)).map(|u| u.session).collect();
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("Aucun utilisateur nommé « {who} ».")),
        _ => Err(format!("Plusieurs utilisateurs s'appellent « {who} » : utilise #numéro de session (voir /channels).")),
    }
}

/// Lit les commandes tapées au clavier.
fn spawn_console(session: Arc<Session>, quit: mpsc::Sender<()>) {
    thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match line.split_once(' ').unwrap_or((line, "")) {
                ("/quit" | "/exit", _) => {
                    let _ = quit.send(());
                    break;
                }
                ("/help", _) => eprintln!("{HELP}"),
                ("/channels" | "/who", _) => eprintln!("{}", session.snapshot().render_tree(&session.speaking())),
                ("/join", args) => {
                    let (n, password) = args.trim().split_once(' ').unwrap_or((args.trim(), ""));
                    match n.parse::<u32>() {
                        Ok(id) => session.join_channel_with_password(id, password.trim()),
                        Err(_) => eprintln!("Usage : /join <numéro du salon> [mot de passe] (voir /channels)"),
                    }
                }
                ("/msg" | "/mp", args) => match args.trim().split_once(' ') {
                    Some((who, text)) if !text.trim().is_empty() => match find_user(&session, who) {
                        Ok(id) => session.send_private(id, text.trim()),
                        Err(e) => eprintln!("{e}"),
                    },
                    _ => eprintln!("Usage : /msg <pseudo> <message>"),
                },
                ("/mute", _) => {
                    if session.is_deafened() {
                        eprintln!("Tu es sourd : rétablis d'abord le casque avec /deaf.");
                    } else {
                        let m = !session.is_muted();
                        session.set_muted(m);
                        eprintln!("Micro {}.", if m { "coupé" } else { "actif" });
                    }
                }
                ("/kick" | "/ban", args) => {
                    let (who, reason) = args.trim().split_once(' ').unwrap_or((args.trim(), ""));
                    match find_user(&session, who) {
                        Ok(id) if line.starts_with("/ban") => session.ban(id, reason.trim()),
                        Ok(id) => session.kick(id, reason.trim()),
                        Err(e) => eprintln!("{e}"),
                    }
                }
                ("/rename", args) => match args.trim().split_once(' ') {
                    Some((who, nick)) => match find_user(&session, who) {
                        Ok(id) => session.rename_user(id, if nick.trim() == "-" { "" } else { nick.trim() }),
                        Err(e) => eprintln!("{e}"),
                    },
                    None => eprintln!("Usage : /rename <pseudo> <nouveau pseudo | ->"),
                },
                ("/role", args) => match args.trim().split_once(' ') {
                    Some((who, change)) if change.starts_with('+') || change.starts_with('-') => match find_user(&session, who) {
                        Ok(id) => session.set_group(id, change[1..].trim(), change.starts_with('+')),
                        Err(e) => eprintln!("{e}"),
                    },
                    _ => eprintln!("Usage : /role <pseudo> +<rôle> | -<rôle>"),
                },
                ("/deaf", _) => {
                    let d = !session.is_deafened();
                    session.set_deafened(d);
                    eprintln!("Casque {}.", if d { "coupé (micro coupé aussi)" } else { "rétabli" });
                }
                (cmd, _) if cmd.starts_with('/') => eprintln!("Commande inconnue. {HELP}"),
                _ => session.say(line),
            }
        }
    });
}

fn run(a: Args) -> Result<(), String> {
    let known = KnownServers::at(KnownServers::default_path());
    let yes = a.yes;
    let mut trust = |host: &str, key: &[u8; 32]| -> bool {
        let fp = riftcom_protocol::fingerprint(key);
        match known.check(host, &fp) {
            Trust::Known => true,
            Trust::Unknown => {
                eprintln!("Première connexion à {host}.");
                eprintln!("Empreinte du serveur : {fp}");
                eprintln!("Vérifie qu'elle est identique à celle affichée par le serveur (demande-la à son administrateur).");
                let accepted = yes || ask("Faire confiance à ce serveur ? [o/N] ");
                if accepted {
                    if let Err(e) = known.remember(host, &fp) {
                        eprintln!("(impossible de mémoriser l'empreinte dans {} : {e})", known.path().display());
                    }
                }
                accepted
            }
            Trust::Mismatch { expected } => {
                eprintln!();
                eprintln!("!!! ATTENTION : L'IDENTITÉ DU SERVEUR {host} A CHANGÉ !!!");
                eprintln!("Empreinte mémorisée : {expected}");
                eprintln!("Empreinte présentée : {fp}");
                eprintln!();
                eprintln!("Cela arrive légitimement si le serveur a été réinstallé ou si sa clé a été régénérée.");
                eprintln!("Mais cela peut aussi signaler que quelqu'un se fait passer pour lui.");
                eprintln!("Ne continue que si l'administrateur t'a confirmé la NOUVELLE empreinte (par un autre moyen que ce serveur).");
                eprintln!();
                // Volontairement plus exigeant qu'un simple « o/N », et jamais automatique (même avec --yes).
                let confirmed = ask_text("Pour remplacer l'empreinte mémorisée, tape REMPLACER (autre chose = abandon) : ")
                    .is_some_and(|t| t.eq_ignore_ascii_case("remplacer"));
                if confirmed {
                    match known.replace(host, &fp) {
                        Ok(()) => eprintln!("Nouvelle empreinte mémorisée."),
                        Err(e) => eprintln!("(impossible de mémoriser l'empreinte dans {} : {e})", known.path().display()),
                    }
                }
                confirmed
            }
        }
    };
    riftcom_client::trust::migrate_legacy_config_default();
    let identity_path = riftcom_client::trust::config_dir().join("identity.key");
    let identity = identity_store::load_or_create(&identity_path).map_err(|e| format!("identité illisible : {e}"))?;
    let conn = net::connect(&a.server, &a.nick, a.channel, &a.password, &identity, &a.token, &mut trust)
        .map_err(|e| format!("connexion impossible : {e}"))?;
    eprintln!("Connecté à {} en tant que « {} ». Connexion chiffrée, serveur {}.", a.server, a.nick, conn.server_fingerprint);
    let session = Arc::new(Session::start(conn, a.verbose).map_err(|e| e.to_string())?);

    // --- Lecture ---
    let out_dev = audio::pick_output(a.output.as_deref())?;
    let out_cfg = audio::output_config(&out_dev)?;
    eprintln!("Sortie : {} ({} Hz, {} canaux)", out_dev.name().unwrap_or_default(), out_cfg.sample_rate().0, out_cfg.channels());
    let _out_stream = audio::start_playback(&out_dev, &out_cfg, session.playout())?;

    // --- Émission ---
    let stop = Arc::new(AtomicBool::new(false));
    let mut workers = Vec::new();
    let mut _in_stream = None;
    if a.tone {
        eprintln!("Mode test : émission d'un la 440 Hz en continu.");
        let mut tx = session.transmitter(SAMPLE_RATE, 0.0, a.verbose)?;
        let stop = stop.clone();
        workers.push(thread::spawn(move || {
            let mut n = 0u64;
            let start = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let frame: Vec<f32> = (0..FRAME)
                    .map(|i| 0.2 * (2.0 * std::f32::consts::PI * 440.0 * (n * FRAME as u64 + i as u64) as f32 / SAMPLE_RATE as f32).sin())
                    .collect();
                tx.feed(&frame);
                n += 1;
                thread::sleep((start + Duration::from_millis(20 * n)).saturating_duration_since(Instant::now()));
            }
        }));
    } else if !a.listen_only {
        let in_dev = audio::pick_input(a.input.as_deref())?;
        let in_cfg = audio::input_config(&in_dev)?;
        eprintln!(
            "Micro : {} ({} Hz, {} canaux) — seuil de voix {}",
            in_dev.name().unwrap_or_default(),
            in_cfg.sample_rate().0,
            in_cfg.channels(),
            a.vad
        );
        let (ptx, prx) = mpsc::channel::<Vec<f32>>();
        _in_stream = Some(audio::start_capture(&in_dev, &in_cfg, ptx)?);
        let mut tx = session.transmitter(in_cfg.sample_rate().0, a.vad, a.verbose)?;
        let stop = stop.clone();
        workers.push(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Ok(chunk) = prx.recv_timeout(Duration::from_millis(200)) {
                    tx.feed(&chunk);
                }
            }
        }));
    }

    // Canal « quitter » : Ctrl+C, /quit, ou exclusion par le serveur.
    let (qtx, qrx) = mpsc::channel::<()>();

    // --- Événements du serveur affichés au fil de l'eau ---
    {
        let s = session.clone();
        let stop = stop.clone();
        let quit = qtx.clone();
        workers.push(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Some(ev) = s.next_event(Duration::from_millis(200)) {
                    print_event(&s, &ev);
                    if matches!(ev, Event::Kicked { .. }) {
                        let _ = quit.send(()); // exclu : la session est terminée
                    }
                }
            }
        }));
    }

    // --- Commandes au clavier et Ctrl+C ---
    {
        let q = qtx.clone();
        ctrlc::set_handler(move || {
            let _ = q.send(());
        })
        .map_err(|e| e.to_string())?;
    }
    spawn_console(session.clone(), qtx);

    let mut lost = false;
    loop {
        match qrx.recv_timeout(Duration::from_millis(250)) {
            Ok(()) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if session.is_lost() {
                    lost = true;
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if lost {
        eprintln!("Connexion perdue : le serveur ne répond plus. Relance le client pour te reconnecter.");
    }
    eprintln!("Arrêt…");
    stop.store(true, Ordering::Relaxed);
    session.shutdown();
    for w in workers {
        let _ = w.join();
    }
    if lost { Err("connexion perdue".into()) } else { Ok(()) }
}

/// Pose une question sur la console et renvoie la réponse (`None` si l'entrée est fermée).
fn ask_text(prompt: &str) -> Option<String> {
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(n) if n > 0 => Some(line.trim().to_string()),
        _ => None,
    }
}

/// Question oui/non (non par défaut).
fn ask(prompt: &str) -> bool {
    ask_text(prompt).is_some_and(|a| matches!(a.to_lowercase().as_str(), "o" | "oui" | "y" | "yes"))
}

fn main() {
    match parse_args() {
        Ok(Some(a)) => {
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
