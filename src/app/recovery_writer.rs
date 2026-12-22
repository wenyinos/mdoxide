//! Single background writer for crash-recovery snapshots.
//!
//! The UI thread captures metadata + changed tab bodies and submits one job;
//! JSON serialization, fsync and file writes happen on this worker so a large
//! document cannot stall a frame.

use crate::config::{
    save_crash_recovery_state, save_recovery_content, RecoveryTabJob, SessionState,
};
use log::{debug, warn};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

pub(crate) struct RecoveryJob {
    pub session: SessionState,
    pub tabs: Vec<RecoveryTabJob>,
}

pub(crate) struct RecoveryWriter {
    tx: Option<Sender<RecoveryJob>>,
    ack_rx: Receiver<Vec<(usize, u64)>>,
    handle: Option<JoinHandle<()>>,
}

impl RecoveryWriter {
    pub(crate) fn new() -> Self {
        let (tx, rx) = mpsc::channel::<RecoveryJob>();
        let (ack_tx, ack_rx) = mpsc::channel::<Vec<(usize, u64)>>();
        let handle = std::thread::Builder::new()
            .name("mdoxide-recovery-writer".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let mut acks = Vec::with_capacity(job.tabs.len());
                    for tab in job.tabs {
                        if save_recovery_content(
                            tab.tab_id,
                            &tab.content,
                            tab.path.as_deref(),
                            tab.disk_hash,
                        ) {
                            acks.push((tab.tab_id, tab.content_version));
                        } else {
                            warn!(
                                "Recovery writer: failed to save recovery content for tab {}",
                                tab.tab_id
                            );
                        }
                    }
                    if !save_crash_recovery_state(&job.session) {
                        warn!("Recovery writer: failed to save session metadata");
                        continue;
                    }
                    if !acks.is_empty() {
                        let _ = ack_tx.send(acks);
                    }
                    debug!("Recovery writer: snapshot written");
                }
            })
            .ok();

        Self {
            tx: Some(tx),
            ack_rx,
            handle,
        }
    }

    /// Queue a snapshot. Returns false if the worker is gone.
    pub(crate) fn submit(&self, job: RecoveryJob) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.send(job).is_ok())
    }

    /// Drain confirmed `(tab_id, content_version)` writes from the worker.
    pub(crate) fn poll_acks(&self) -> Vec<(usize, u64)> {
        let mut acks = Vec::new();
        while let Ok(batch) = self.ack_rx.try_recv() {
            acks.extend(batch);
        }
        acks
    }

    /// Drop the queue sender and wait for any in-flight write. Call before the
    /// synchronous shutdown write so an older snapshot cannot overwrite it.
    pub(crate) fn shutdown(&mut self) {
        self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
