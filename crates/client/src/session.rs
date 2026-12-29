//! Session de haut niveau : c'est l'API que l'interface (console aujourd'hui, Tauri demain) utilise.
//!
//! Elle regroupe la connexion chiffrée, le flux de contrôle fiable, l'état du serveur
//! (salons, utilisateurs), la lecture audio et les commandes (changer de salon, écrire, muet, sourd).

use std::collections::HashSet;
use std::io;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use riftcom_protocol::{Control, Message, PasswordChange, Sealer, Secret, SilenceTarget, WhisperTarget};

use crate::control::ControlLink;
use crate::net::{self, Connection, Link, Transmitter, TxControls};
use crate::playout::Playout;
use crate::state::{Event, ServerState};

/// Un locuteur est « en train de parler » si l'on a reçu sa voix il y a moins de ce délai.
const SPEAKING_WINDOW: Duration = Duration::from_millis(250);

pub struct Session {
    id: u32,
    fingerprint: String,
    sock: UdpSocket,
    sealer: Arc<Sealer>,
    ctl: Arc<ControlLink>,
    playout: Arc<Mutex<Playout>>,
    link: Arc<Link>,
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    tx_controls: Arc<TxControls>,
    muted_before_deaf: AtomicBool,
    deafened: AtomicBool,
    events: Mutex<Receiver<Event>>,
    handles: Mutex<Vec<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Session {
    /// Démarre les threads réseau à partir d'une connexion déjà établie et authentifiée.
    pub fn start(conn: Connection, verbose: bool) -> io::Result<Session> {
        let (etx, erx) = mpsc::channel();
        let ctl = ControlLink::new(conn.sock.try_clone()?, conn.sealer.clone(), etx);
        let playout = Arc::new(Mutex::new(Playout::new()));
        let link = Link::new();
        let stop = Arc::new(AtomicBool::new(false));
        let handles = vec![
            net::spawn_receiver(conn.sock.try_clone()?, conn.opener.clone(), ctl.clone(), playout.clone(), link.clone(), stop.clone(), verbose),
            net::spawn_keepalive(conn.sock.try_clone()?, conn.sealer.clone(), ctl.clone(), link.clone(), stop.clone()),
        ];
        Ok(Session {
            id: conn.session,
            fingerprint: conn.server_fingerprint,
            sock: conn.sock,
            sealer: conn.sealer,
            ctl,
            playout,
            link,
            stop,
            muted: Arc::new(AtomicBool::new(false)),
            tx_controls: TxControls::new(0.01, 32_000),
            muted_before_deaf: AtomicBool::new(false),
            deafened: AtomicBool::new(false),
            events: Mutex::new(erx),
            handles: Mutex::new(handles),
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn server_fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Lecture audio : à brancher sur la sortie (`audio::start_playback`).
    pub fn playout(&self) -> Arc<Mutex<Playout>> {
        self.playout.clone()
    }

    /// Copie de l'état actuel (salons, utilisateurs).
    pub fn snapshot(&self) -> ServerState {
        self.ctl.snapshot()
    }

    /// Attend que le serveur ait envoyé l'état initial.
    pub fn wait_synced(&self, timeout: Duration) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            if self.ctl.snapshot().synced {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// Prochain événement (arrivée, chat, déplacement…), ou `None` après `timeout`.
    pub fn next_event(&self, timeout: Duration) -> Option<Event> {
        lock(&self.events).recv_timeout(timeout).ok()
    }

    pub fn join_channel(&self, channel: u32) {
        self.join_channel_with_password(channel, "");
    }

    /// Pour un salon protégé par mot de passe. Le serveur répond par un événement `Notice` en cas de refus.
    pub fn join_channel_with_password(&self, channel: u32, password: &str) {
        self.ctl.send(&Control::SetChannel { channel, password: Secret(password.to_string()) });
    }

    /// Exclut un utilisateur (permission « kick » ; rôle strictement supérieur au sien). Le serveur répond par une notice.
    pub fn kick(&self, session: u32, reason: &str) {
        self.ctl.send(&Control::Kick { session, reason: reason.to_string() });
    }

    /// Bannit l'identité de l'utilisateur (permission « ban »).
    pub fn ban(&self, session: u32, reason: &str) {
        self.ctl.send(&Control::Ban { session, reason: reason.to_string() });
    }

    /// Impose un pseudo à un utilisateur (permission « rename_users ») ; un pseudo vide lève l'imposition.
    pub fn rename_user(&self, session: u32, nick: &str) {
        self.ctl.send(&Control::Rename { session, nick: nick.to_string() });
    }

    /// Donne (`member = true`) ou retire un rôle (permission « manage_groups », rôle inférieur au sien).
    pub fn set_group(&self, session: u32, group: &str, member: bool) {
        self.ctl.send(&Control::SetGroup { session, group: group.to_string(), member });
    }

    // ---- administration (permissions « manage_channels » et « manage_groups » ; le serveur valide tout)

    /// Crée un salon (`id` = 0) ou modifie le salon `id`.
    #[allow(clippy::too_many_arguments)]
    pub fn save_channel(&self, id: u32, parent: u32, name: &str, max_users: u16, bitrate_kbps: u16, password: PasswordChange, groups: Vec<String>) {
        self.ctl.send(&Control::ChannelSave { id, parent, name: name.to_string(), max_users, bitrate_kbps, password, groups });
    }

    /// Déplace un salon sous `parent` (`NO_PARENT` : racine), à la place `index` parmi ses frères.
    pub fn move_channel(&self, id: u32, parent: u32, index: u16) {
        self.ctl.send(&Control::ChannelMove { id, parent, index });
    }

    pub fn delete_channel(&self, id: u32) {
        self.ctl.send(&Control::ChannelDelete { id });
    }

    pub fn set_default_channel(&self, id: u32) {
        self.ctl.send(&Control::SetDefaultChannel { id });
    }

    /// Crée (`is_new`) ou modifie un rôle.
    pub fn save_group(&self, is_new: bool, name: &str, display: &str, color: &str, priority: u16, permissions: Vec<String>) {
        self.ctl.send(&Control::GroupSave { is_new, name: name.to_string(), display: display.to_string(), color: color.to_string(), priority, permissions });
    }

    /// Déplace ces utilisateurs dans un salon, même s'il leur est fermé (permission « move_users »).
    pub fn move_users(&self, sessions: Vec<u32>, channel: u32) {
        self.ctl.send(&Control::MoveUsers { sessions, channel });
    }

    /// Demande la liste des bannis (permission « ban ») ; elle arrive dans `ServerState::bans`.
    pub fn request_bans(&self) {
        self.ctl.send(&Control::BanListRequest);
    }

    /// Lève le bannissement de cette personne (identifiant stable) ; le serveur renvoie la liste à jour.
    pub fn unban(&self, uid: u64) {
        self.ctl.send(&Control::Unban { uid });
    }

    /// Déplace tous les membres connectés d'un rôle dans un salon (permission « move_users »).
    pub fn move_group(&self, group: &str, channel: u32) {
        self.ctl.send(&Control::MoveGroup { group: group.to_string(), channel });
    }

    /// Change mon pseudo (refusé par le serveur si un administrateur me l'a imposé).
    pub fn set_nick(&self, nick: &str) {
        self.ctl.send(&Control::SetNick { nick: nick.to_string() });
    }

    /// Envoie mon avatar (image PNG, JPEG ou WebP de 48 Ko au plus). Données vides : retire mon avatar.
    pub fn set_avatar(&self, data: &[u8]) {
        self.ctl.send(&Control::AvatarUpload { size: data.len() as u32 });
        for chunk in data.chunks(riftcom_protocol::AVATAR_CHUNK) {
            self.ctl.send(&Control::AvatarChunk { data: chunk.to_vec() });
        }
    }

    /// Demande une clé de privilège à usage unique pour ce rôle (permission « manage_groups »). La réponse arrive par
    /// `Event::TokenCreated`.
    pub fn create_token(&self, group: &str) {
        self.ctl.send(&Control::TokenCreate { group: group.to_string() });
    }

    /// Demande la liste des salons en JSON (permission « manage_channels »), avec ou sans les mots de passe (hachés).
    /// La réponse arrive par `Event::ChannelsExported`.
    pub fn request_channels_export(&self, passwords: bool) {
        self.ctl.send(&Control::ChannelsExportRequest { passwords });
    }

    /// Envoie une liste de salons en JSON. `replace` : les salons absents du fichier sont supprimés. Le résultat arrive par
    /// `Event::ChannelsImported`. Renvoie `false` si le texte dépasse la taille permise.
    pub fn import_channels(&self, json: &str, replace: bool) -> bool {
        let data = json.as_bytes();
        if data.is_empty() || data.len() > riftcom_protocol::MAX_DOC {
            return false;
        }
        self.ctl.send(&Control::ChannelsImportBegin { size: data.len() as u32, replace });
        for chunk in data.chunks(riftcom_protocol::DOC_CHUNK) {
            self.ctl.send(&Control::DocChunk { data: chunk.to_vec() });
        }
        true
    }

    /// Demande au serveur l'image d'un avatar annoncé.
    pub fn request_avatar(&self, hash: riftcom_protocol::AvatarHash) {
        self.ctl.send(&Control::AvatarRequest { hash });
    }

    /// Retire l'avatar d'un utilisateur de rang inférieur (permission « rename_users »).
    pub fn remove_avatar(&self, session: u32) {
        self.ctl.send(&Control::AvatarRemove { session });
    }

    /// Réduit au silence (`on`) ou rend la parole (permission « mute_users »).
    pub fn silence(&self, target: SilenceTarget, on: bool) {
        self.ctl.send(&Control::Silence { target, on });
    }

    pub fn delete_group(&self, name: &str) {
        self.ctl.send(&Control::GroupDelete { name: name.to_string() });
    }

    /// Enregistre (ou, sans destinataire, efface) un profil de chuchotement. Le serveur répond par une notice si les droits manquent.
    pub fn set_whisper(&self, slot: u8, forced: bool, targets: Vec<WhisperTarget>) {
        self.ctl.send(&Control::SetWhisper { slot, forced, targets });
    }

    /// Locuteurs dont on entend une annonce forcée à l'instant (pour le bandeau).
    pub fn forced_speakers(&self) -> Vec<u32> {
        lock(&self.playout).forced_speakers(Duration::from_millis(400))
    }

    pub fn say(&self, text: &str) {
        self.ctl.send(&Control::Say { text: text.to_string() });
    }

    /// Message privé à l'utilisateur de cette session. Le serveur le relaie sans le conserver ; s'il n'est plus là,
    /// il répond par une notice.
    pub fn send_private(&self, session: u32, text: &str) {
        self.ctl.send(&Control::Private { session, text: text.to_string() });
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    pub fn is_deafened(&self) -> bool {
        self.deafened.load(Ordering::Relaxed)
    }

    pub fn set_muted(&self, muted: bool) {
        if self.is_deafened() {
            return; // sourd : le micro reste coupé tant que le casque l'est
        }
        self.muted.store(muted, Ordering::Relaxed);
        self.ctl.send(&Control::SetState { muted, deafened: false });
    }

    /// Se rendre sourd coupe aussi le micro ; en revenant, le micro retrouve son état d'avant.
    pub fn set_deafened(&self, deafened: bool) {
        if deafened == self.is_deafened() {
            return;
        }
        if deafened {
            self.muted_before_deaf.store(self.is_muted(), Ordering::Relaxed);
            self.muted.store(true, Ordering::Relaxed);
        } else {
            self.muted.store(self.muted_before_deaf.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        self.deafened.store(deafened, Ordering::Relaxed);
        lock(&self.playout).set_deaf(deafened);
        self.ctl.send(&Control::SetState { muted: self.is_muted(), deafened });
    }

    /// Sessions dont on entend la voix à l'instant.
    pub fn speaking(&self) -> HashSet<u32> {
        lock(&self.playout).speaking(SPEAKING_WINDOW).into_iter().collect()
    }

    /// Change le nom, le lien de la bannière et les places du serveur (permission « edit_server »).
    pub fn set_server_profile(&self, name: &str, link: &str, slots: u16, reserved: u16) {
        self.ctl.send(&Control::SetServerProfile { name: name.to_string(), link: link.to_string(), slots, reserved });
    }

    /// Envoie l'icône ou la bannière du serveur (données vides : la retire). Permission « edit_server ».
    pub fn set_server_image(&self, kind: u8, data: &[u8]) {
        self.ctl.send(&Control::ServerImageUpload { kind, size: data.len() as u32 });
        for chunk in data.chunks(riftcom_protocol::AVATAR_CHUNK) {
            self.ctl.send(&Control::AvatarChunk { data: chunk.to_vec() });
        }
    }

    /// Change le message d'arrivée du serveur (permission « edit_welcome »).
    pub fn set_welcome(&self, popup: bool, text: &str) {
        self.ctl.send(&Control::SetWelcome { popup, text: text.to_string() });
    }

    /// Sessions qui nous chuchotent à l'instant (`true` : annonce forcée).
    pub fn whisperers(&self) -> Vec<(u32, bool)> {
        lock(&self.playout).whisperers(SPEAKING_WINDOW)
    }

    /// Chaîne d'émission liée à cette session (respecte le bouton « micro coupé »).
    pub fn transmitter(&self, device_rate: u32, vad_threshold: f32, verbose: bool) -> Result<Transmitter, String> {
        let sock = self.sock.try_clone().map_err(|e| e.to_string())?;
        let mut t = Transmitter::new(sock, self.sealer.clone(), device_rate, vad_threshold, verbose)?;
        t.set_mute_flag(self.muted.clone());
        self.tx_controls.set_vad(vad_threshold);
        t.set_controls(self.tx_controls.clone());
        Ok(t)
    }

    /// Réglages et mesures de l'émission (seuil de voix, débit, niveau du micro).
    pub fn tx_controls(&self) -> Arc<TxControls> {
        self.tx_controls.clone()
    }

    /// Aligne le débit d'encodage sur celui du salon où l'on se trouve.
    pub fn apply_channel_bitrate(&self) {
        let st = self.snapshot();
        if let Some(ch) = st.current_channel().and_then(|id| st.channels.get(&id)) {
            self.tx_controls.set_bitrate_bps(ch.bitrate_kbps as u32 * 1000);
        }
    }

    /// Volume d'un utilisateur, en pourcentage de son volume d'origine (0 à 200).
    pub fn set_user_volume(&self, session: u32, percent: u32) {
        lock(&self.playout).set_user_gain(session, percent.min(200) as f32 / 100.0);
    }

    /// Coupe un utilisateur pour soi seulement (les autres l'entendent toujours).
    pub fn set_user_muted_locally(&self, session: u32, muted: bool) {
        lock(&self.playout).set_user_muted(session, muted);
        // L'intéressé en est informé (le serveur ne garde rien : c'est seulement un avis).
        self.ctl.send(&Control::MuteUser { session, on: muted });
    }

    /// Volume général de sortie, de 0 à 100.
    pub fn set_master_volume(&self, percent: u32) {
        lock(&self.playout).set_master(percent.min(100) as f32 / 100.0);
    }

    /// Vrai quand le serveur ne répond plus depuis longtemps.
    pub fn is_lost(&self) -> bool {
        self.link.is_lost()
    }

    pub fn rtt_ms(&self) -> u64 {
        self.link.rtt_ms()
    }

    /// Quitte proprement : prévient le serveur et arrête les threads. Sans danger si appelé plusieurs fois.
    pub fn shutdown(&self) {
        if self.stop.swap(true, Ordering::Relaxed) {
            return;
        }
        let _ = self.sock.send(&self.sealer.seal(&Message::Leave));
        for h in lock(&self.handles).drain(..) {
            let _ = h.join();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}
