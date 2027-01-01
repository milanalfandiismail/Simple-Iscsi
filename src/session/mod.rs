use crate::backend::Backend;
use crate::cache::SessionCache;
use crate::writeback_gamedisk::GameDiskWriteback;
use crate::writeback_cleanup;
use crate::writeback_lifecycle::{SessionHandle, WritebackLifecycle};
use crate::writeback_imagedisk;
use crate::stats::{ClientIOStats, ServerStats};
use crate::pdu::{
    self, Pdu, OP_SCSI_CMD, OP_TMF_REQ,
    OP_NOP_OUT, OP_NOP_IN, OP_LOGOUT_REQ, OP_TEXT_REQ, OP_DATA_OUT,
};
use std::net::IpAddr;
use std::sync::Arc;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use parking_lot::Mutex;

use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc;
use tracing::{info, warn, error, debug};

pub mod scsi_handler;
pub mod scsi_handler_gamedisk;
pub mod scsi_handler_imagedisk;
pub mod pdu_io;
pub mod data_in;
pub mod login;

/// Buang suffix CCBoot ":0XX" di akhir nama target (divalidasi CCBootPNPX.sys).
fn strip_ccboot_suffix(name: &str) -> &str {
    let b = name.as_bytes();
    if b.len() >= 4 && b[b.len() - 4] == b':' && b[b.len() - 3] == b'0' {
        &name[..b.len() - 4]
    } else {
        name
    }
}
mod types;
mod context;
mod setup;
mod tasks;
mod reader;

pub use types::*;
pub use context::*;
use context::WritebackSessionGuard;
use tasks::SessionTasks;
use setup::PreparedSession;

pub struct Session {
    stream: TcpStream,
    peer_addr: std::net::SocketAddr,
    local_addr: std::net::SocketAddr,
    client_ip: String,
    gamedisk_backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
    backends: HashMap<u8, Arc<Backend>>,
    config: crate::config_manager::SharedConfig,
    is_imagedisk: bool,
    image_writeback_path: Option<String>,
    writeback_paths: Vec<String>,
    is_super: bool,
    stats: Arc<ServerStats>,
    lifecycle: Arc<WritebackLifecycle>,
    personal_disk_guard: Option<crate::personal_disk::manager::PersonalDiskSessionGuard>,
    personal_disk_child_guard: Option<crate::personal_disk::child_manager::ChildSessionGuard>,

    target_iqn: String,
    initiator_iqn: String,
    is_discovery: bool,
    stat_sn: u32,
    exp_cmd_sn: u32,
    max_cmd_sn: u32,
    max_recv_data_segment_len: usize,
    max_burst_length: u32,
    first_burst_length: u32,
    max_outstanding_r2t: u32,
    pub pending_writes: HashMap<u32, PendingWrite>,
    throttle_window_start: AtomicU64,
    throttle_bytes_this_window: AtomicU64,
}


impl Session {
    pub fn new(
        stream: TcpStream,
        client_ip: IpAddr,
        gamedisk_backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
        config: crate::config_manager::SharedConfig,
        stats: Arc<ServerStats>,
        lifecycle: Arc<WritebackLifecycle>,
    ) -> Self {
        // Konfigurasi TCP: disable Nagle
        let _ = stream.set_nodelay(true);

        let peer_addr = stream.peer_addr().unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());
        let local_addr = stream.local_addr().unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());

        Session {
            stream,
            peer_addr,
            local_addr,
            client_ip: client_ip.to_string(),
            gamedisk_backends,
            backends: HashMap::new(),
            config,
            is_imagedisk: false,
            image_writeback_path: None,
            writeback_paths: Vec::new(),
            is_super: false,
            stats,
            lifecycle,
            personal_disk_guard: None,
            personal_disk_child_guard: None,
            target_iqn: String::new(),
            initiator_iqn: String::new(),
            is_discovery: false,
            stat_sn: 1,
            exp_cmd_sn: 0,
            max_cmd_sn: 256,
            max_recv_data_segment_len: 4194304, // 4MB
            max_burst_length: 262144,
            first_burst_length: 65536,
            max_outstanding_r2t: 1,
            pending_writes: HashMap::new(),
            throttle_window_start: AtomicU64::new(0),
            throttle_bytes_this_window: AtomicU64::new(0),
        }
    }
}

impl Session {
    pub async fn run(mut self) -> Result<(), std::io::Error> {
        let peer_addr = self.peer_addr;
        info!("Sesi baru dimulai dari client: {}", peer_addr);
        let wb_guard = match self.prepare().await? {
            PreparedSession::Ready(g) => g,
            PreparedSession::Aborted => return Ok(()),
        };
        let SessionTasks {
            context,
            writer_handle,
            write_task,
            idle_handle,
            read_half,
            sess_read0,
            sess_write0,
            sess_t0,
        } = self.start_tasks().await;
        reader::reader_loop(Arc::clone(&context), read_half).await?;
        idle_handle.abort();
        let _ = idle_handle.await;
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        if context.write_tx.send(DiskWriteJob::Shutdown { done: done_tx }).await.is_ok() {
            if let Ok(Err(e)) = done_rx.await {
                error!("Gagal flush cache sesi: {}", e);
            }
        }
        let _ = write_task.await;
        let sess_read = context.stats.bytes_read.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(sess_read0);
        let sess_write = context.stats.bytes_written.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(sess_write0);
        let sess_secs = sess_t0.elapsed().as_secs();
        drop(context);
        let _ = writer_handle.await;
        drop(wb_guard);
        info!("Sesi selesai: durasi={}s read={:.1}MB write={:.2}MB",
              sess_secs, sess_read as f64 / 1048576.0, sess_write as f64 / 1048576.0);
        info!("Koneksi dengan client {} selesai.", peer_addr);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ccboot_suffix() {
        assert_eq!(strip_ccboot_suffix("w11:0A3"), "w11");
        assert_eq!(strip_ccboot_suffix("w11:001"), "w11");
        assert_eq!(strip_ccboot_suffix("iqn.2026-01.com.example:win-w11:0AB"), "iqn.2026-01.com.example:win-w11");
    }

    #[test]
    fn keeps_name_without_suffix() {
        assert_eq!(strip_ccboot_suffix("w11"), "w11");
        assert_eq!(strip_ccboot_suffix("iqn:x:0"), "iqn:x:0");
    }
}
