use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use nfctap::prelude::*;
use tokio::sync::mpsc;

use crate::decoders::custom_profile::{CustomCardProfile, load_profiles_from_dir};
use crate::decoders::ndef::encode_ndef_message;
use crate::dispatcher::inspect_card;
use crate::model::{InspectorEvent, NdefWriteOutcome, WriteNdefPayload};

/// Async receiver for background watcher events (hides `tokio` from GUI callers).
pub struct EventReceiver {
    rx: mpsc::UnboundedReceiver<InspectorEvent>,
}

impl EventReceiver {
    pub async fn recv(&mut self) -> Option<InspectorEvent> {
        self.rx.recv().await
    }
}

/// Handle for controlling the background PC/SC watcher from the UI thread.
pub struct WatcherHandle {
    pending_write: Arc<Mutex<Option<WriteNdefPayload>>>,
    shutdown_tx: Option<mpsc::Sender<()>>,
}

impl WatcherHandle {
    /// Queues an NDEF write payload to be written to the next Type A NTAG tag touched.
    pub fn queue_ndef_write(&self, payload: WriteNdefPayload) {
        if let Ok(mut guard) = self.pending_write.lock() {
            *guard = Some(payload);
        }
    }

    pub fn cancel_ndef_write(&self) {
        if let Ok(mut guard) = self.pending_write.lock() {
            *guard = None;
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

/// Spawns `nfctap::AsyncWatcher` on a lightweight single-threaded Tokio runtime and streams
/// `InspectorEvent`s to the GUI via `EventReceiver`.
pub fn start_watcher_background(profile_dirs: Vec<PathBuf>) -> (WatcherHandle, EventReceiver) {
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let (shutdown_tx, mut shutdown_rx) = mpsc::channel::<()>(1);
    let pending_write: Arc<Mutex<Option<WriteNdefPayload>>> = Arc::new(Mutex::new(None));
    let pending_write_bg = Arc::clone(&pending_write);

    std::thread::Builder::new()
        .name("nfctap-watcher".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = event_tx.send(InspectorEvent::WatcherError(format!(
                        "Failed to start Tokio runtime: {e}"
                    )));
                    return;
                }
            };

            let mut custom_profiles: Vec<CustomCardProfile> = Vec::new();
            for dir in &profile_dirs {
                custom_profiles.extend(load_profiles_from_dir(dir));
            }

            rt.block_on(async move {
                if let Ok(readers) = list_readers() {
                    let _ = event_tx.send(InspectorEvent::ReadersUpdated(readers));
                }

                let options = WatcherOptions::new().with_card_options(
                    CardOptions::new()
                        .with_share_mode(ShareMode::Exclusive)
                        .with_type_f_transport(TypeFTransportMode::Auto),
                );

                let mut watcher = match AsyncWatcher::with_options(options) {
                    Ok(w) => w,
                    Err(e) => {
                        let _ = event_tx.send(InspectorEvent::WatcherError(format!(
                            "PC/SC Watcher unavailable: {e}"
                        )));
                        return;
                    }
                };

                loop {
                    let ev = tokio::select! {
                        _ = shutdown_rx.recv() => break,
                        ev = watcher.next_event() => match ev {
                            Some(ev) => ev,
                            None => break,
                        },
                    };

                    match ev {
                        Ok(CardEvent::ReaderAdded { .. } | CardEvent::ReaderRemoved { .. }) => {
                            if let Ok(readers) = list_readers() {
                                let _ = event_tx.send(InspectorEvent::ReadersUpdated(readers));
                            }
                        }
                        Ok(CardEvent::Touched {
                            reader,
                            atr,
                            mut card,
                        }) => {
                            let maybe_write =
                                pending_write_bg.lock().ok().and_then(|mut g| g.take());

                            if let Some(payload) = maybe_write {
                                let encoded = encode_ndef_message(&payload);
                                let outcome = match card {
                                    Card::TypeAMemory(ref mut tag) => {
                                        match tag.write_ndef(&encoded) {
                                            Ok(()) => NdefWriteOutcome::Written {
                                                bytes: encoded.len(),
                                            },
                                            Err(e) => NdefWriteOutcome::Failed(e.to_string()),
                                        }
                                    }
                                    Card::Type5(ref mut tag) => match tag.write_ndef(&encoded) {
                                        Ok(()) => NdefWriteOutcome::Written {
                                            bytes: encoded.len(),
                                        },
                                        Err(e) => NdefWriteOutcome::Failed(e.to_string()),
                                    },
                                    _ => NdefWriteOutcome::NotWritableTag,
                                };
                                let _ =
                                    event_tx.send(InspectorEvent::NdefWriteFinished { outcome });
                            }

                            let result = inspect_card(reader, &atr, card, &custom_profiles);
                            let _ = event_tx.send(InspectorEvent::CardScanned(Box::new(result)));
                        }
                        Ok(_) => {}
                        Err(e) => {
                            let _ = event_tx.send(InspectorEvent::WatcherError(e.to_string()));
                        }
                    }
                }

                watcher.shutdown().await;
            });
        })
        .ok();

    (
        WatcherHandle {
            pending_write,
            shutdown_tx: Some(shutdown_tx),
        },
        EventReceiver { rx: event_rx },
    )
}
