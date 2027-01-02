//! Essai du micro dans les Réglages, sans être connecté : même chaîne que la vraie voix, mais sans réseau. Rien n'est envoyé ni gardé.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use riftcom_client::audio;
use riftcom_client::net::{Transmitter, TxControls};

use crate::dto::MicDto;

/// Le micro reste ouvert tant que cette valeur existe.
pub(crate) struct MicTest {
    pub device: Option<String>,
    pub controls: Arc<TxControls>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl MicTest {
    /// `emit` reçoit le niveau à chaque `period`, puis un dernier à zéro.
    pub fn start(device: Option<String>, controls: Arc<TxControls>, period: Duration, emit: impl Fn(MicDto) + Send + 'static) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready) = mpsc::channel::<Result<(), String>>();
        let (name, c, s) = (device.clone(), controls.clone(), stop.clone());
        // Le flux audio ne change pas de thread : il est ouvert et fermé dans celui-ci.
        let body = move || {
            let open = || -> Result<_, String> {
                let d = audio::pick_input(name.as_deref())?;
                let cfg = audio::input_config(&d)?;
                let (ptx, prx) = mpsc::channel::<Vec<f32>>();
                let mut tx = Transmitter::without_network(cfg.sample_rate().0, c.vad())?;
                tx.set_controls(c.clone());
                Ok((audio::start_capture(&d, &cfg, ptx)?, prx, tx))
            };
            let (_stream, chunks, mut tx) = match open() {
                Ok(x) => {
                    let _ = ready_tx.send(Ok(()));
                    x
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let mut last = Instant::now();
            while !s.load(Ordering::Relaxed) {
                if let Ok(chunk) = chunks.recv_timeout(Duration::from_millis(50)) {
                    tx.feed(&chunk);
                }
                if last.elapsed() >= period {
                    last = Instant::now();
                    emit(MicDto { level: c.level(), speaking: false, cut: false, clipping: c.take_clipping() });
                }
            }
            emit(MicDto { level: 0.0, speaking: false, cut: false, clipping: false });
        };
        let worker = thread::Builder::new().name("riftcom-essai-micro".into()).spawn(body).map_err(|e| e.to_string())?;
        ready.recv().unwrap_or_else(|_| Err("le micro n'a pas répondu".into()))?;
        Ok(MicTest { device, controls, stop, worker: Some(worker) })
    }
}

impl Drop for MicTest {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
