//! Narzędzie `scan`: skan w tle z postępem i anulowaniem.
use super::{send, Bad, Job, Server, WAIT};
use crate::{ops, query};
use px_core::{fmt_size, store, trf, ROOT};
use px_scan::Progress;
use serde_json::{json, Value};
use std::sync::{atomic::Ordering, Arc};
use std::time::{Duration, Instant};

impl Server {
    pub(super) fn scan(&mut self, id: &Value, a: &Value, token: &Value) -> Result<Option<(Value, String)>, Bad> {
        let root = ops::drive_path(a["root"].as_str().unwrap_or(""))?;
        if let Some(j) = &self.job {
            if !j.h.is_finished() && px_core::norm(&j.root) != px_core::norm(&root) {
                return Err(
                    format!("A scan of {} is still running. Wait for it: call scan with that root.", j.root).into()
                );
            }
            if px_core::norm(&j.root) != px_core::norm(&root) {
                self.job = None;
            } // porzucony, gotowy wynik jest już w pliku
        }
        if self.job.is_none() {
            if !std::path::Path::new(&root).is_dir() {
                return Err(format!("{root} is not an existing folder or drive").into());
            }
            let p = Arc::new(Progress::default());
            let (q, r) = (p.clone(), root.clone());
            self.job = Some(Job {
                root: root.clone(),
                p,
                h: std::thread::spawn(move || {
                    let t = query::scan(&r, &q)?;
                    t.save(&store::snapshot_path(&r))
                        .map_err(|e| format!("The scan finished but could not be saved: {e}"))?;
                    Ok(Arc::new(t))
                }),
            });
        }
        let j = self.job.as_ref().unwrap();
        let (end, mut told) =
            (Instant::now() + Duration::from_secs(a["wait_seconds"].as_u64().unwrap_or(WAIT)), Instant::now());
        while !j.h.is_finished() {
            if self.sh.take(id) || self.sh.eof.load(Ordering::Relaxed) {
                j.p.cancel.store(true, Ordering::Relaxed);
                let _ = self.job.take().unwrap().h.join();
                return Ok(None);
            }
            let (files, bytes) = (j.p.files.load(Ordering::Relaxed), j.p.bytes.load(Ordering::Relaxed));
            if Instant::now() >= end {
                return Ok(Some((
                    json!({ "status": "running", "root": j.root, "files_so_far": files, "size_so_far": fmt_size(bytes), "note": "The scan continues in the background. Call scan again with the same root to wait for the result." }),
                    trf!("{root} (trwa)", "{root} (running)"),
                )));
            }
            if !token.is_null() && told.elapsed() > Duration::from_secs(1) {
                told = Instant::now();
                send(
                    &json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": { "progressToken": token, "progress": files, "message": format!("{files} files, {}", fmt_size(bytes)) } }),
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let t = self.job.take().unwrap().h.join().map_err(|_| "The scan failed unexpectedly")??;
        self.store.put(&store::snapshot_path(&root), t.clone());
        let mut v = query::summary(&t);
        v["status"] = "done".into();
        Ok(Some((
            v,
            trf!(
                "{root} ({} plików, {})",
                "{root} ({} files, {})",
                px_core::fmt_num(t.get(ROOT).files as u64),
                fmt_size(t.get(ROOT).size)
            ),
        )))
    }
}
