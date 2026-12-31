//! Strictly user-initiated background worker bridge for Maxroll Diablo IV
//! `+ Import` and `Attach Companion Guide` requests.
//!
//! Zero network threads are spawned at startup. All Maxroll HTTPS fetches run
//! through `UreqMaxrollTransport` (owned inside `nem-diablo4-window`) off the
//! UI frame thread so `egui` stays responsive.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

use eframe::egui;
use nem_diablo4_core::{
    Clock, MaxrollError, MaxrollImportReceipt, MaxrollTransport, SystemClock,
    import_maxroll_d4_url_with, load_embedded_catalog,
};

use crate::maxroll_transport::UreqMaxrollTransport;

/// Differentiates a standalone `+ Import` from `Attach Companion Guide`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaxrollJobKind {
    NewBuild,
    AttachCompanion { target_build_id: String },
}

/// Result delivered by the background Maxroll worker thread.
#[derive(Debug)]
pub struct MaxrollImportOutcome {
    pub kind: MaxrollJobKind,
    pub raw_url: String,
    pub result: Result<MaxrollImportReceipt, MaxrollError>,
}

struct MaxrollImportWorker {
    rx: Receiver<MaxrollImportOutcome>,
    handle: Option<JoinHandle<()>>,
}

impl MaxrollImportWorker {
    fn shutdown(mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MaxrollImportWorker {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Coordinates on-demand background workers without blocking the UI frame loop.
#[derive(Default)]
pub struct BackgroundWorkers {
    maxroll: Option<MaxrollImportWorker>,
}

impl BackgroundWorkers {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_maxroll_importing(&self) -> bool {
        self.maxroll.is_some()
    }

    /// Spawns a strictly user-initiated Maxroll fetch using production `UreqMaxrollTransport`.
    pub fn start_maxroll_import(
        &mut self,
        ctx: egui::Context,
        raw_url: String,
        cache_dir: PathBuf,
        kind: MaxrollJobKind,
    ) -> Result<(), String> {
        self.start_maxroll_import_with(
            ctx,
            raw_url,
            cache_dir,
            kind,
            Arc::new(UreqMaxrollTransport),
            Arc::new(SystemClock),
        )
    }

    /// Injectable seam allowing deterministic offline tests of the background worker lifecycle.
    pub fn start_maxroll_import_with(
        &mut self,
        ctx: egui::Context,
        raw_url: String,
        cache_dir: PathBuf,
        kind: MaxrollJobKind,
        transport: Arc<dyn MaxrollTransport + Send + Sync>,
        clock: Arc<dyn Clock + Send + Sync>,
    ) -> Result<(), String> {
        if self.maxroll.is_some() {
            return Err("A Maxroll import is already in progress.".to_string());
        }
        let (tx, rx) = mpsc::channel();
        let url_clone = raw_url.clone();
        let handle = std::thread::Builder::new()
            .name("nem-d4-maxroll-import".into())
            .spawn(move || {
                let catalog = load_embedded_catalog();
                let result = import_maxroll_d4_url_with(
                    &url_clone,
                    &cache_dir,
                    catalog,
                    transport.as_ref(),
                    clock.as_ref(),
                );
                let _ = tx.send(MaxrollImportOutcome {
                    kind,
                    raw_url: url_clone,
                    result,
                });
                ctx.request_repaint();
            })
            .map_err(|e| format!("Could not spawn Maxroll import worker: {e}"))?;

        self.maxroll = Some(MaxrollImportWorker {
            rx,
            handle: Some(handle),
        });
        Ok(())
    }

    /// Non-blocking poll for completion; joins the thread cleanly when done.
    pub fn poll_maxroll_import(&mut self) -> Option<MaxrollImportOutcome> {
        let outcome = match self.maxroll.as_ref()?.rx.try_recv() {
            Ok(res) => Some(res),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Some(MaxrollImportOutcome {
                kind: MaxrollJobKind::NewBuild,
                raw_url: String::new(),
                result: Err(MaxrollError::Network(
                    "Maxroll import worker exited unexpectedly".to_string(),
                )),
            }),
        };
        if let Some(worker) = self.maxroll.take() {
            worker.shutdown();
        }
        outcome
    }

    /// Joins any in-flight background worker cleanly.
    pub fn release_all(&mut self) {
        if let Some(worker) = self.maxroll.take() {
            worker.shutdown();
        }
    }
}

impl Drop for BackgroundWorkers {
    fn drop(&mut self) {
        self.release_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    use nem_diablo4_core::MaxrollHttpResponse;

    struct StubErrorTransport;

    impl MaxrollTransport for StubErrorTransport {
        fn fetch_https(
            &self,
            _url: &str,
            _max_bytes: usize,
        ) -> Result<MaxrollHttpResponse, MaxrollError> {
            Err(MaxrollError::Network("simulated offline error".into()))
        }
    }

    struct FixedClock(u64);

    impl Clock for FixedClock {
        fn now_unix_secs(&self) -> u64 {
            self.0
        }
    }

    #[test]
    fn background_worker_executes_off_ui_thread_and_delivers_error_cleanly() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut workers = BackgroundWorkers::new();
        assert!(!workers.is_maxroll_importing());

        workers
            .start_maxroll_import_with(
                ctx.clone(),
                "https://maxroll.gg/d4/planner/pp1us908".into(),
                dir.path().to_path_buf(),
                MaxrollJobKind::NewBuild,
                Arc::new(StubErrorTransport),
                Arc::new(FixedClock(1_700_000_000)),
            )
            .expect("spawn worker");
        assert!(workers.is_maxroll_importing());

        // Reject duplicate concurrent import.
        let dup_err = workers
            .start_maxroll_import_with(
                ctx,
                "https://maxroll.gg/d4/planner/wb6xyg0u".into(),
                dir.path().to_path_buf(),
                MaxrollJobKind::NewBuild,
                Arc::new(StubErrorTransport),
                Arc::new(FixedClock(1_700_000_000)),
            )
            .expect_err("must reject concurrent import");
        assert!(dup_err.contains("already in progress"));

        let deadline = Instant::now() + Duration::from_secs(5);
        let outcome = loop {
            if let Some(res) = workers.poll_maxroll_import() {
                break res;
            }
            assert!(Instant::now() < deadline, "worker timed out");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(!workers.is_maxroll_importing());
        assert_eq!(outcome.kind, MaxrollJobKind::NewBuild);
        assert!(matches!(outcome.result, Err(MaxrollError::Network(_))));
    }
}
