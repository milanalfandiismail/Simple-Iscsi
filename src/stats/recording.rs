use super::*;

impl ServerStats {
    pub fn new() -> Arc<Self> {
        Arc::new(ServerStats::default())
    }

    pub fn record_session_start(&self, ip: &str) {
        self.active_sessions.fetch_add(1, Ordering::Relaxed);
        let stats = self.client_stats.entry(ip.to_string()).or_default();
        stats.active_sessions.fetch_add(1, Ordering::Relaxed);
        *stats.session_start_time.lock() = Some(Instant::now());
    }

    pub fn record_session_end(&self, ip: &str) {
        if let Some(stats) = self.client_stats.get(ip) {
            self.active_sessions.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| Some(v.saturating_sub(1))).ok();
            let prev = stats.active_sessions.fetch_sub(1, Ordering::Relaxed);
            if prev <= 1 {
                let start = stats.session_start_time.lock().take();
                if let Some(start_time) = start {
                    let duration = start_time.elapsed();
                    *stats.last_session_duration.lock() = Some(duration);
                }
                
                // Reset stats when the client goes fully offline
                stats.bytes_read.store(0, Ordering::Relaxed);
                stats.bytes_written.store(0, Ordering::Relaxed);
                stats.gamedisk_bytes_read.store(0, Ordering::Relaxed);
                stats.gamedisk_bytes_written.store(0, Ordering::Relaxed);
                stats.imagedisk_bytes_read.store(0, Ordering::Relaxed);
                stats.imagedisk_bytes_written.store(0, Ordering::Relaxed);
                stats.last_bytes_read.store(0, Ordering::Relaxed);
                stats.last_bytes_written.store(0, Ordering::Relaxed);
            }
        }
    }

    pub fn client_handle(&self, ip: &str) -> Arc<ClientIOStats> {
        if let Some(v) = self.client_stats.get(ip) {
            return Arc::clone(v.value());
        }
        let entry = self.client_stats.entry(ip.to_string()).or_default();
        Arc::clone(entry.value())
    }

    pub fn record_read_for(&self, stats: &Arc<ClientIOStats>, is_imagedisk: bool, bytes: u64) {
        self.bytes_read.fetch_add(bytes, Ordering::Relaxed);
        stats.bytes_read.fetch_add(bytes, Ordering::Relaxed);
        if is_imagedisk {
            self.imagedisk_bytes_read.fetch_add(bytes, Ordering::Relaxed);
            stats.imagedisk_bytes_read.fetch_add(bytes, Ordering::Relaxed);
        } else {
            self.gamedisk_bytes_read.fetch_add(bytes, Ordering::Relaxed);
            stats.gamedisk_bytes_read.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    pub fn record_write_for(&self, stats: &Arc<ClientIOStats>, is_imagedisk: bool, bytes: u64) {
        self.bytes_written.fetch_add(bytes, Ordering::Relaxed);
        stats.bytes_written.fetch_add(bytes, Ordering::Relaxed);
        if is_imagedisk {
            self.imagedisk_bytes_written.fetch_add(bytes, Ordering::Relaxed);
            stats.imagedisk_bytes_written.fetch_add(bytes, Ordering::Relaxed);
        } else {
            self.gamedisk_bytes_written.fetch_add(bytes, Ordering::Relaxed);
            stats.gamedisk_bytes_written.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    pub fn record_read(&self, ip: &str, is_imagedisk: bool, bytes: u64) {
        let stats = self.client_handle(ip);
        self.record_read_for(&stats, is_imagedisk, bytes);
    }

    pub fn record_write(&self, ip: &str, is_imagedisk: bool, bytes: u64) {
        let stats = self.client_handle(ip);
        self.record_write_for(&stats, is_imagedisk, bytes);
    }

    pub fn set_writeback_paths(&self, ip: &str, is_imagedisk: bool, paths: Vec<String>) {
        let stats = self.client_stats.entry(ip.to_string()).or_default();
        if is_imagedisk {
            *stats.imagedisk_writeback_path.lock() = paths.first().cloned().unwrap_or_default();
        } else {
            *stats.gamedisk_writeback_paths.lock() = paths;
        }
    }

}
