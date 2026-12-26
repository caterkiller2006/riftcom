//! Côté client du flux de contrôle fiable : numérote et retransmet ce que l'on envoie,
//! acquitte et remet dans l'ordre ce que l'on reçoit, et tient à jour le `ServerState`.

use std::net::UdpSocket;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use riftcom_protocol::reliable::{ReliableRx, ReliableTx};
use riftcom_protocol::{Control, Message, Sealer};

use crate::state::{Event, ServerState};

pub struct ControlLink {
    sock: UdpSocket,
    sealer: Arc<Sealer>,
    tx: Mutex<ReliableTx>,
    rx: Mutex<ReliableRx>,
    state: Mutex<ServerState>,
    events: Mutex<Sender<Event>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ControlLink {
    pub fn new(sock: UdpSocket, sealer: Arc<Sealer>, events: Sender<Event>) -> Arc<Self> {
        Arc::new(Self {
            sock,
            sealer,
            tx: Mutex::new(ReliableTx::new()),
            rx: Mutex::new(ReliableRx::new()),
            state: Mutex::new(ServerState::default()),
            events: Mutex::new(events),
        })
    }

    /// Envoie un message de contrôle (fiable : retransmis jusqu'à l'accusé de réception).
    pub fn send(&self, ctl: &Control) {
        lock(&self.tx).push(ctl.encode());
        self.flush();
    }

    fn flush(&self) {
        let due = lock(&self.tx).due(Instant::now());
        for (seq, body) in due {
            let _ = self.sock.send(&self.sealer.seal(&Message::Reliable { seq, body }));
        }
    }

    /// À appeler régulièrement : retransmet ce qui n'a pas été acquitté.
    pub fn pump(&self) {
        self.flush();
    }

    pub fn on_ack(&self, next: u32) {
        lock(&self.tx).on_ack(next);
        self.flush();
    }

    /// Traite un message reçu : accusé de réception, remise en ordre, mise à jour de l'état, événements.
    pub fn on_reliable(&self, seq: u32, body: Vec<u8>) {
        let (bodies, next) = {
            let mut rx = lock(&self.rx);
            let bodies = rx.on_packet(seq, body);
            (bodies, rx.ack_next())
        };
        let _ = self.sock.send(&self.sealer.seal(&Message::Ack { next }));
        for b in bodies {
            let Ok(ctl) = Control::decode(&b) else { continue };
            let ev = lock(&self.state).apply(ctl);
            if let Some(ev) = ev {
                let _ = lock(&self.events).send(ev);
            }
        }
    }

    pub fn snapshot(&self) -> ServerState {
        lock(&self.state).clone()
    }
}
