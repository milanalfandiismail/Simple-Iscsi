use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use dashmap::DashMap;
use parking_lot::Mutex;

pub struct ClientIOStats {
    pub bytes_read: AtomicU64,
    pub bytes_written: AtomicU64,
    pub gamedisk_bytes_read: AtomicU64,
    pub gamedisk_bytes_written: AtomicU64,
    pub imagedisk_bytes_read: AtomicU64,
    pub imagedisk_bytes_written: AtomicU64,
    pub gamedisk_writeback_paths: Mutex<Vec<String>>,
    pub imagedisk_writeback_path: Mutex<String>,
    pub active_sessions: AtomicU64,
    pub last_bytes_read: AtomicU64,
    pub last_bytes_written: AtomicU64,
    pub session_start_time: Mutex<Option<Instant>>,
    pub last_session_duration: Mutex<Option<Duration>>,
}

impl Default for ClientIOStats {
    fn default() -> Self {
        Self {
            bytes_read: AtomicU64::new(0),
            bytes_written: AtomicU64::new(0),
            gamedisk_bytes_read: AtomicU64::new(0),
            gamedisk_bytes_written: AtomicU64::new(0),
            imagedisk_bytes_read: AtomicU64::new(0),
            imagedisk_bytes_written: AtomicU64::new(0),
            gamedisk_writeback_paths: Mutex::new(Vec::new()),
            imagedisk_writeback_path: Mutex::new(String::new()),
            active_sessions: AtomicU64::new(0),
            last_bytes_read: AtomicU64::new(0),
            last_bytes_written: AtomicU64::new(0),
            session_start_time: Mutex::new(None),
            last_session_duration: Mutex::new(None),
        }
    }
}

pub struct ServerStats {
    pub total_connections: AtomicU64,
    pub active_sessions: AtomicU64,
    pub cache_hits: AtomicU64,
    pub cache_misses: AtomicU64,
    pub read_hit_nanos: AtomicU64,
    pub read_miss_nanos: AtomicU64,
    pub bytes_read: AtomicU64,
    pub bytes_written: AtomicU64,
    pub imagedisk_bytes_read: AtomicU64,
    pub imagedisk_bytes_written: AtomicU64,
    pub gamedisk_bytes_read: AtomicU64,
    pub gamedisk_bytes_written: AtomicU64,
    pub client_stats: DashMap<String, Arc<ClientIOStats>>,
    pub dhcp_leases: DashMap<String, String>,
}

impl Default for ServerStats {
    fn default() -> Self {
        Self {
            total_connections: AtomicU64::new(0),
            active_sessions: AtomicU64::new(0),
            cache_hits: AtomicU64::new(0),
            cache_misses: AtomicU64::new(0),
            read_hit_nanos: AtomicU64::new(0),
            read_miss_nanos: AtomicU64::new(0),
            bytes_read: AtomicU64::new(0),
            bytes_written: AtomicU64::new(0),
            imagedisk_bytes_read: AtomicU64::new(0),
            imagedisk_bytes_written: AtomicU64::new(0),
            gamedisk_bytes_read: AtomicU64::new(0),
            gamedisk_bytes_written: AtomicU64::new(0),
            client_stats: DashMap::new(),
            dhcp_leases: DashMap::new(),
        }
    }
}


mod recording;
mod logging;
#[cfg(test)]
mod tests;
