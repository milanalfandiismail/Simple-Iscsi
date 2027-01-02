use super::*;
use parking_lot::Mutex;
use std::sync::mpsc::{self, SyncSender};

type FlushJob = Box<dyn FnOnce() -> io::Result<()> + Send>;

struct FlushState {
    error: Mutex<Option<String>>,
}

enum FlushRequest {
    Job(FlushJob),
    Barrier(SyncSender<io::Result<()>>),
}

pub struct FlushManager {
    tx: mpsc::Sender<FlushRequest>,
}

impl FlushManager {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<FlushRequest>();
        let state = Arc::new(FlushState { error: Mutex::new(None) });
        let worker_state = Arc::clone(&state);
        std::thread::Builder::new()
            .name("iscsi-flush".into())
            .spawn(move || {
                while let Ok(req) = rx.recv() {
                    match req {
                        FlushRequest::Job(job) => {
                            if let Err(e) = job() {
                                let mut slot = worker_state.error.lock();
                                if slot.is_none() {
                                    *slot = Some(e.to_string());
                                }
                            }
                        }
                        FlushRequest::Barrier(done) => {
                            let mut slot = worker_state.error.lock();
                            let result = match slot.take() {
                                Some(e) => Err(io::Error::new(io::ErrorKind::Other, e)),
                                None => Ok(()),
                            };
                            let _ = done.send(result);
                        }
                    }
                }
            })
            .expect("gagal membuat flush worker");
        Self { tx }
    }

    pub fn schedule(&self, job: impl FnOnce() -> io::Result<()> + Send + 'static) -> io::Result<()> {
        self.tx
            .send(FlushRequest::Job(Box::new(job)))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "flush worker berhenti"))
    }

    pub fn barrier(&self) -> io::Result<()> {
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        self.tx
            .send(FlushRequest::Barrier(done_tx))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "flush worker berhenti"))?;
        done_rx
            .recv()
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "flush worker berhenti"))?
    }
}

impl Default for FlushManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend {
    pub(super) fn write_flush_snapshot(
        &self,
        cache: &Arc<SessionCache>,
        disk_id: u64,
        pages: &[(u64, Page, u64)],
    ) -> io::Result<()> {
        let keys: Vec<(u64, u64)> = pages.iter().map(|(idx, _, gen)| (*idx, *gen)).collect();
        let result = self.write_snapshot_runs(pages);
        if result.is_ok() {
            cache.flush_complete_snapshot(disk_id, &keys);
        } else {
            cache.flush_failed_snapshot(disk_id, &keys);
        }
        result
    }

    fn write_snapshot_runs(&self, pages: &[(u64, Page, u64)]) -> io::Result<()> {
        let bs = self.block_size;
        let mut i = 0usize;
        while i < pages.len() {
            let (page_idx, ref data, _) = pages[i];
            let page_start = page_idx * PAGE_SIZE as u64;
            if page_start >= self.total_size {
                i += 1;
                continue;
            }
            let first_len = (self.total_size - page_start).min(PAGE_SIZE as u64) as usize;
            let mut run_data = data[..first_len].to_vec();
            let mut next_page = page_idx + 1;
            let mut j = i + 1;
            while j < pages.len() && run_data.len() < 4 * 1024 * 1024 {
                let (idx, ref page, _) = pages[j];
                if idx != next_page {
                    break;
                }
                let start = idx * PAGE_SIZE as u64;
                if start >= self.total_size {
                    break;
                }
                let len = (self.total_size - start).min(PAGE_SIZE as u64) as usize;
                run_data.extend_from_slice(&page[..len]);
                next_page = idx + 1;
                j += 1;
            }
            let blocks = (run_data.len() as u64 / bs) as u32;
            if blocks > 0 {
                self.write_blocks_direct(page_start / bs, blocks, &run_data[..blocks as usize * bs as usize])?;
            }
            i = j;
        }
        Ok(())
    }

    fn enqueue_flush_snapshot(
        &self,
        attachment: &CacheAttachment,
        cache: &Arc<SessionCache>,
        snapshot: Vec<(u64, Page, u64)>,
    ) -> io::Result<()> {
        if snapshot.is_empty() {
            return Ok(());
        }
        let backend = self.clone();
        let cache_clone = Arc::clone(cache);
        let disk_id = attachment.disk_id;
        attachment.flusher.schedule(move || {
            backend.write_flush_snapshot(&cache_clone, disk_id, &snapshot)
        })
    }

    pub(super) fn schedule_flush(&self, cache: &Arc<SessionCache>, disk_id: u64) -> io::Result<()> {
        let Some(attachment) = self.cache_attachment() else { return Ok(()); };
        let snapshot = cache.take_flush_snapshot(disk_id);
        self.enqueue_flush_snapshot(&attachment, cache, snapshot)
    }

    pub fn flush_cache(&self) -> io::Result<()> {
        let Some(attachment) = self.cache_attachment() else { return Ok(()); };
        let snapshot = attachment.cache.take_flush_snapshot(attachment.disk_id);
        self.enqueue_flush_snapshot(&attachment, &attachment.cache, snapshot)?;
        attachment.flusher.barrier()
    }
}
