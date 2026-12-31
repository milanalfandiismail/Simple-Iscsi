use super::*;

pub struct SessionContext {
    pub client_ip: String,
    pub peer_addr: std::net::SocketAddr,
    pub local_addr: std::net::SocketAddr,
    pub backends: HashMap<u8, Arc<Backend>>,
    pub is_imagedisk: bool,
    pub is_super: bool,
    pub is_discovery: bool,
    pub max_recv_data_segment_len: usize,
    pub max_burst_length: u32,
    pub first_burst_length: u32,
    pub max_outstanding_r2t: u32,
    pub pending_writes: Mutex<HashMap<u32, PendingWrite>>,
    pub exp_cmd_sn: AtomicU32,
    pub max_cmd_sn: AtomicU32,
    pub stats: Arc<ServerStats>,
    pub client_io: Arc<ClientIOStats>,
    pub config: crate::config_manager::SharedConfig,
    pub throttle_window_start: AtomicU64,
    pub throttle_bytes_this_window: AtomicU64,
    pub cache: Arc<SessionCache>,
    pub tx: mpsc::Sender<WriterMessage>,
    pub write_tx: mpsc::Sender<DiskWriteJob>,
    pub r2t_ttt_counter: AtomicU32,
}

impl Drop for SessionContext {
    fn drop(&mut self) {
        self.stats.record_session_end(&self.client_ip);
    }
}

impl SessionContext {
    pub(super) fn next_r2t_ttt(&self) -> u32 {
        let mut value = self.r2t_ttt_counter.fetch_add(1, Ordering::Relaxed);
        if value == 0xFFFFFFFF {
            value = self.r2t_ttt_counter.fetch_add(1, Ordering::Relaxed);
        }
        if value == 0 {
            1
        } else {
            value
        }
    }

    pub async fn throttle_write(&self, bytes_to_write: usize) {
        let max_speed_mbps = self.config.read().writeback.max_write_speed_mbps;
        if max_speed_mbps == 0 {
            return;
        }

        let max_write_bytes_per_sec = max_speed_mbps * 1024 * 1024;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let window_start = self.throttle_window_start.load(Ordering::Relaxed);
        let elapsed = now_ms.saturating_sub(window_start);

        if elapsed >= 100 {
            self.throttle_window_start.store(now_ms, Ordering::Relaxed);
            self.throttle_bytes_this_window.store(0, Ordering::Relaxed);
        }

        let max_per_window = max_write_bytes_per_sec / 10;
        let written = self.throttle_bytes_this_window.fetch_add(bytes_to_write as u64, Ordering::Relaxed);

        if written + bytes_to_write as u64 > max_per_window {
            let sleep_ms = 100u64.saturating_sub(elapsed);
            if sleep_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(sleep_ms)).await;
            }
        }
    }
}

pub(super) struct WritebackSessionGuard {
    lifecycle: Arc<WritebackLifecycle>,
    handle: Option<SessionHandle>,
    paths: Vec<String>,
}

impl WritebackSessionGuard {
    pub(super) fn new(lifecycle: Arc<WritebackLifecycle>, handle: SessionHandle) -> Self {
        Self { lifecycle, handle: Some(handle), paths: Vec::new() }
    }

    pub(super) fn push_path(&mut self, path: &str) {
        if !path.is_empty() && !self.paths.iter().any(|p| p == path) {
            self.paths.push(path.to_string());
        }
    }

    pub(super) fn set_paths(&mut self, paths: Vec<String>) {
        self.paths = paths;
    }
}

impl Drop for WritebackSessionGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            self.lifecycle.end_session(handle, std::mem::take(&mut self.paths));
        }
    }
}
