use crate::backend::Backend;
use crate::writeback_gamedisk::ClientCache;
use crate::writeback_imagedisk;
use crate::stats::ServerStats;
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

pub struct PendingWrite {
    pub lun_id: u8,
    pub lba: u64,
    pub num_blocks: u32,
    pub expected_len: usize,
    pub buffer: Vec<u8>,
    pub data_sn_count: u32,
    pub fua: bool,
}

pub struct WriteJob {
    pub lun_id: u8,
    pub lba: u64,
    pub num_blocks: u32,
    pub buffer: Vec<u8>,
}

// Messages sent from worker tasks to the dedicated Writer Task
pub enum WriterMessage {
    Pdu(Pdu),
    DataIn {
        itt: u32,
        data: Vec<u8>,
        status: u8,
        expected_len: u32,
    },
    R2T {
        itt: u32,
        lun: u64,
        buffer_offset: u32,
        desired_len: u32,
    },
    ScsiResponse {
        itt: u32,
        status: u8,
        exp_data_sn: u32,
        expected_len: u32,
        actual_len: u32,
    },
    CheckCondition {
        itt: u32,
        key: u8,
        asc: u8,
        ascq: u8,
    },
}

pub struct SessionContext {
    pub client_ip: String,
    pub peer_addr: std::net::SocketAddr,
    pub local_addr: std::net::SocketAddr,
    pub backends: HashMap<u8, Arc<Backend>>,
    pub client_caches: HashMap<u8, Arc<ClientCache>>,
    pub is_imagedisk: bool,
    pub is_super: bool,
    pub is_discovery: bool,
    pub max_recv_data_segment_len: usize,
    pub pending_writes: Mutex<HashMap<u32, PendingWrite>>,
    pub exp_cmd_sn: AtomicU32,
    pub max_cmd_sn: AtomicU32,
    pub stats: Arc<ServerStats>,
    pub config: crate::config_manager::SharedConfig,
    pub throttle_window_start: AtomicU64,
    pub throttle_bytes_this_window: AtomicU64,
    pub write_lock: Arc<tokio::sync::Mutex<()>>,
    pub tx: mpsc::Sender<WriterMessage>,
}

impl Drop for SessionContext {
    fn drop(&mut self) {
        self.stats.record_session_end(&self.client_ip);
    }
}

impl SessionContext {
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

pub struct Session {
    stream: TcpStream,
    peer_addr: std::net::SocketAddr,
    local_addr: std::net::SocketAddr,
    client_ip: String,
    gamedisk_backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
    backends: HashMap<u8, Arc<Backend>>,
    config: crate::config_manager::SharedConfig,
    client_caches: HashMap<u8, Arc<ClientCache>>,
    is_imagedisk: bool,
    child_vhd_path: Option<String>,
    is_super: bool,
    stats: Arc<ServerStats>,

    target_iqn: String,
    initiator_iqn: String,
    is_discovery: bool,
    stat_sn: u32,
    exp_cmd_sn: u32,
    max_cmd_sn: u32,
    max_recv_data_segment_len: usize,
    pub pending_writes: HashMap<u32, PendingWrite>,
    throttle_window_start: AtomicU64,
    throttle_bytes_this_window: AtomicU64,
    chosen_writeback_dir: String,
}

impl Session {
    pub fn new(
        stream: TcpStream,
        client_ip: IpAddr,
        gamedisk_backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
        config: crate::config_manager::SharedConfig,
        stats: Arc<ServerStats>,
    ) -> Self {
        // Konfigurasi TCP: disable Nagle
        let _ = stream.set_nodelay(true);

        let peer_addr = stream.peer_addr().unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());
        let local_addr = stream.local_addr().unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());

        let writeback_dirs = &config.read().writeback.writeback_dirs;
        let chosen_dir = if !writeback_dirs.is_empty() {
            let client_ip_str = client_ip.to_string();
            let idx = if let Some(last_octet_str) = client_ip_str.split('.').last() {
                if let Ok(octet) = last_octet_str.parse::<usize>() {
                    octet % writeback_dirs.len()
                } else {
                    0
                }
            } else {
                0
            };
            writeback_dirs[idx].clone()
        } else {
            String::new()
        };

        Session {
            stream,
            peer_addr,
            local_addr,
            client_ip: client_ip.to_string(),
            gamedisk_backends,
            backends: HashMap::new(),
            config,
            client_caches: HashMap::new(),
            is_imagedisk: false,
            child_vhd_path: None,
            is_super: false,
            stats,
            target_iqn: String::new(),
            initiator_iqn: String::new(),
            is_discovery: false,
            stat_sn: 1,
            exp_cmd_sn: 0,
            max_cmd_sn: 256,
            max_recv_data_segment_len: 4194304, // 4MB
            pending_writes: HashMap::new(),
            throttle_window_start: AtomicU64::new(0),
            throttle_bytes_this_window: AtomicU64::new(0),
            chosen_writeback_dir: chosen_dir,
        }
    }
}

impl Session {
    /// Menjalankan state machine sesi.
    pub async fn run(mut self) -> Result<(), std::io::Error> {
        let peer_addr = self.peer_addr;
        info!("Sesi baru dimulai dari client: {}", peer_addr);

        self.handle_login_phase().await?;

        let target_name: String;

        if self.is_discovery {
            target_name = "discovery".to_string();
            info!("Sesi adalah Discovery Session. Melewati inisialisasi backend.");
        } else if self.target_iqn == self.config.read().gamedisk_target.target_iqn {
            target_name = "gamedisk".to_string();
            let gamedisks = self.gamedisk_backends.read().unwrap();
            for (lun_id, backend) in gamedisks.iter() {
                self.backends.insert(*lun_id, Arc::clone(backend));
            }
        } else if self.config.read().windows.as_ref().map_or(false, |win| self.target_iqn.starts_with(&win.target_iqn_prefix)) {
            let config_guard = self.config.read();
            let win = config_guard.windows.as_ref().unwrap();
            self.is_imagedisk = true;
            let raw_suffix = &self.target_iqn[win.target_iqn_prefix.len()..];
            let suffix = strip_ccboot_suffix(raw_suffix).to_string();
            target_name = suffix.clone();

            self.is_super = self.client_ip == win.super_client_ip;
            match writeback_imagedisk::init_child_vhd(
                &config_guard,
                &self.client_ip,
                &suffix,
                self.is_super,
            ) {
                Ok(result) => {
                    self.backends.insert(0, result.backend);
                    self.child_vhd_path = result.child_path;
                }
                Err(e) => {
                    error!("Gagal init VHD: {}", e);
                    return Ok(());
                }
            }
        } else {
            error!("Target IQN tidak valid atau tidak dikenali: {}", self.target_iqn);
            return Ok(());
        }

        // 2. Inisialisasi writeback
        if !self.is_discovery {
            if !self.is_imagedisk || !self.is_super {
                let mut gamedisk_paths: Vec<String> = Vec::new();
                let mut imagedisk_path: Option<String> = None;
                for (lun_id, backend) in self.backends.iter() {
                    let cache_name = format!("{}_lun{}", target_name, lun_id);
                    debug!("Membuat writeback .bin untuk LUN {} ({})", lun_id, cache_name);
                    let dirs = if !self.chosen_writeback_dir.is_empty() {
                        vec![self.chosen_writeback_dir.clone()]
                    } else if self.is_imagedisk {
                        let vhd_dir = self
                            .config
                            .read()
                            .windows
                            .as_ref()
                            .map(|w| w.vhd_dir.clone())
                            .unwrap_or_default();
                        if vhd_dir.trim().is_empty() {
                            vec![std::env::temp_dir().to_string_lossy().to_string()]
                        } else {
                            vec![vhd_dir]
                        }
                    } else {
                        vec![]
                    };

                    let cache = ClientCache::new(
                        &dirs,
                        &self.client_ip,
                        &cache_name,
                        Arc::clone(backend),
                        self.config.read().writeback.max_writeback_per_client_gb,
                        false,
                        self.config.read().writeback.max_write_speed_mbps,
                    )?;
                    let cache_dir = cache.dir();
                    if self.is_imagedisk {
                        imagedisk_path = Some(cache_dir);
                    } else if !gamedisk_paths.contains(&cache_dir) {
                        gamedisk_paths.push(cache_dir);
                    }
                    if self.is_imagedisk {
                        let spec = self
                            .config
                            .read()
                            .windows
                            .as_ref()
                            .map(|w| w.esp_overlay.clone())
                            .unwrap_or_default();
                        if !spec.trim().is_empty() {
                            match crate::esp_overlay::load(backend.as_ref(), &spec) {
                                Ok(Some(ov)) => match ov.seed_into(backend.as_ref(), &cache) {
                                    Ok(n) => info!("ESP patch ditulis ke .bin: {} byte", n),
                                    Err(e) => tracing::warn!("ESP patch gagal ditulis ke .bin: {}", e),
                                },
                                Ok(None) => {}
                                Err(e) => tracing::warn!("ESP overlay dilewati: {}", e),
                            }
                        }
                    }
                    self.client_caches.insert(*lun_id, Arc::new(cache));
                }

                if self.is_imagedisk {
                    if let Some(dir) = imagedisk_path {
                        self.stats.set_writeback_paths(&self.client_ip, true, vec![dir]);
                    }
                } else if !gamedisk_paths.is_empty() {
                    self.stats.set_writeback_paths(&self.client_ip, false, gamedisk_paths);
                }
            } else {
                info!("Super Client ImageDisk memakai super.vhd, tanpa ClientCache");
                self.stats.set_writeback_paths(
                    &self.client_ip,
                    true,
                    vec!["super.vhd".to_string()],
                );
            }
        }

        // Destructure self to allow moving out non-copy fields cleanly
        let Session {
            stream,
            peer_addr,
            local_addr,
            client_ip,
            backends,
            client_caches,
            is_imagedisk,
            is_super,
            max_recv_data_segment_len,
            pending_writes,
            exp_cmd_sn,
            max_cmd_sn,
            stats,
            config,
            throttle_window_start,
            throttle_bytes_this_window,
            is_discovery,
            stat_sn,
            child_vhd_path,
            ..
        } = self;

        // 3. Split TCP Stream dan Setup Channel
        let (mut read_half, mut write_half) = stream.into_split();
        let (tx, mut rx) = mpsc::channel::<WriterMessage>(1024);

        let context = Arc::new(SessionContext {
            client_ip,
            peer_addr,
            local_addr,
            backends,
            client_caches: client_caches.clone(),
            is_imagedisk,
            is_super,
            is_discovery,
            max_recv_data_segment_len,
            pending_writes: Mutex::new(pending_writes),
            exp_cmd_sn: AtomicU32::new(exp_cmd_sn),
            max_cmd_sn: AtomicU32::new(max_cmd_sn),
            stats: Arc::clone(&stats),
            config,
            throttle_window_start,
            throttle_bytes_this_window,
            write_lock: Arc::new(tokio::sync::Mutex::new(())),
            tx,
        });
        context.stats.record_session_start(&context.client_ip);

        // Snapshot untuk log per sesi (read/write MB)
        let sess_read0 = context.stats.bytes_read.load(std::sync::atomic::Ordering::Relaxed);
        let sess_write0 = context.stats.bytes_written.load(std::sync::atomic::Ordering::Relaxed);
        let sess_t0 = std::time::Instant::now();

        // 4. Spawn Writer Task
        let context_writer = Arc::downgrade(&context);
        let writer_handle = tokio::spawn(async move {
            let mut local_stat_sn = stat_sn;
            while let Some(msg) = rx.recv().await {
                if let Some(ctx) = context_writer.upgrade() {
                    if let Err(e) = pdu_io::write_message(&mut write_half, &ctx, msg, &mut local_stat_sn).await {
                        info!("Writer task exited: {}", e);
                        break;
                    }
                } else {
                    break;
                }
            }
        });

        // 5. Run Reader Loop (FFP Message Loop)
        let context_reader = Arc::clone(&context);
        let loop_result: Result<(), std::io::Error> = async {
            let mut unreplied_pings: u32 = 0;
            let mut ping_seq: u32 = 1;
            loop {
                let read_timeout = std::time::Duration::from_secs(10);
                let req = match tokio::time::timeout(read_timeout, pdu::parser::read_pdu(&mut read_half)).await {
                    Ok(Ok(p)) => {
                        unreplied_pings = 0;
                        p
                    }
                    Ok(Err(e)) => {
                        info!("TCP connection closed or errored: {}", e);
                        break;
                    }
                    Err(_) => {
                        // 10 detik tanpa paket masuk dari client
                        if unreplied_pings >= 6 {
                            warn!("Client {} tidak merespons iSCSI heartbeat (NOP-In) dalam 60 detik — mengakhiri sesi yang menggantung.", context_reader.client_ip);
                            break;
                        }
                        unreplied_pings += 1;
                        let mut ping = Pdu::default();
                        ping.opcode = OP_NOP_IN;
                        ping.flags = 0x80;
                        ping.initiator_task_tag = 0xFFFFFFFF;
                        ping.expected_data_len = ping_seq; // Digunakan sebagai Target Transfer Tag di builder.rs
                        ping_seq = ping_seq.wrapping_add(1);
                        if let Err(e) = context_reader.tx.send(WriterMessage::Pdu(ping)).await {
                            info!("Gagal mengirim NOP-In heartbeat ke {}: {}", context_reader.client_ip, e);
                            break;
                        }
                        continue;
                    }
                };

                let is_cmd = req.opcode == OP_SCSI_CMD 
                    || req.opcode == OP_NOP_OUT 
                    || req.opcode == OP_TEXT_REQ 
                    || req.opcode == OP_LOGOUT_REQ 
                    || req.opcode == OP_TMF_REQ;

                if is_cmd && !req.is_immediate && req.cmd_sn != 0xFFFFFFFF {
                    let next_exp = req.cmd_sn.wrapping_add(1);
                    context_reader.exp_cmd_sn.store(next_exp, Ordering::Relaxed);
                    context_reader.max_cmd_sn.store(next_exp.wrapping_add(128), Ordering::Relaxed);
                }

                match req.opcode {
                    OP_NOP_OUT => {
                        let ctx = Arc::clone(&context_reader);
                        tokio::spawn(async move {
                            if let Err(e) = ctx.handle_nop_out(req).await {
                                error!("Gagal memproses NOP-Out: {}", e);
                            }
                        });
                    }
                    OP_LOGOUT_REQ => {
                        let _ = context_reader.handle_logout(req).await;
                        break;
                    }
                    OP_TEXT_REQ => {
                        let ctx = Arc::clone(&context_reader);
                        tokio::spawn(async move {
                            if let Err(e) = ctx.handle_text_req(req).await {
                                error!("Gagal memproses Text-Req: {}", e);
                            }
                        });
                    }
                    OP_TMF_REQ => {
                        let ctx = Arc::clone(&context_reader);
                        tokio::spawn(async move {
                            if let Err(e) = ctx.handle_tmf_req(req).await {
                                error!("Gagal memproses TMF-Req: {}", e);
                            }
                        });
                    }
                    OP_SCSI_CMD => {
                        let scsi_opcode = req.custom_bhs[0];
                        let is_write = scsi_opcode == 0x2A || scsi_opcode == 0x8A;
                        
                        if is_write {
                            // Jalankan secara synchronous untuk WRITE agar terhindar dari race condition dengan OP_DATA_OUT
                            if let Err(e) = context_reader.handle_scsi_cmd(req).await {
                                error!("Gagal memproses SCSI-Cmd WRITE secara synchronous: {}", e);
                            }
                        } else {
                            // READ dan command lain tetap asynchronous untuk performa pipelining
                            let ctx = Arc::clone(&context_reader);
                            tokio::spawn(async move {
                                if let Err(e) = ctx.handle_scsi_cmd(req).await {
                                    error!("Gagal memproses SCSI-Cmd: {}", e);
                                }
                            });
                        }
                    }
                    OP_DATA_OUT => {
                        // Jalankan secara synchronous agar data yang masuk berurutan masuk ke buffer yang tepat
                        if let Err(e) = context_reader.handle_data_out(req).await {
                            error!("Gagal memproses Data-Out secara synchronous: {}", e);
                        }
                    }
                    _ => {
                        warn!("Menerima opcode PDU tidak didukung di FFP: 0x{:02X}", req.opcode);
                    }
                }
            }
            Ok(())
        }.await;

        drop(context_reader); // Lepaskan referensi reader agar SessionContext bisa di-drop dan cache unwrap berhasil

        if let Err(e) = loop_result {
            info!("Session error atau terputus: {}", e);
        }

        // Wait for writer task to finish processing any pending packets
        let sess_read = context.stats.bytes_read.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(sess_read0);
        let sess_write = context.stats.bytes_written.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(sess_write0);
        let sess_secs = sess_t0.elapsed().as_secs();

        let client_ip_cleanup = context.client_ip.clone();
        let config_cleanup = context.config.clone();
        drop(context); // Drop the last sender in this thread to notify the receiver
        let _ = writer_handle.await;

        // Cleanup VHD via writeback_imagedisk
        if is_imagedisk {
            writeback_imagedisk::cleanup_child_vhd(
                child_vhd_path.as_deref(),
                &client_ip_cleanup,
                &config_cleanup.read(),
            );
        }

        // Cleanup writeback gamedisk caches
        debug!("Sesi berakhir (logout/disconnect) — membersihkan gamedisk cache.");
        drop(client_caches);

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
