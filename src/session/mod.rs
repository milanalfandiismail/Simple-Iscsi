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

pub struct PendingWrite {
    pub lun_id: u8,
    pub lun: u64,
    pub lba: u64,
    pub num_blocks: u32,
    pub expected_len: usize,
    pub buffer: Vec<u8>,
    pub data_sn_count: u32,
    pub fua: bool,
    pub r2tsn: u32,
    pub requested_until: usize,
}

pub struct WriteJob {
    pub lun_id: u8,
    pub lba: u64,
    pub num_blocks: u32,
    pub buffer: Vec<u8>,
}

pub enum DiskWriteJob {
    Write {
        itt: u32,
        lun_id: u8,
        lba: u64,
        num_blocks: u32,
        buffer: Vec<u8>,
        expected_len: usize,
        fua: bool,
        exp_data_sn: u32,
    },
    Sync {
        itt: u32,
        lun_id: u8,
        lun: u64,
    },
    Flush {
        done: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
    Shutdown {
        done: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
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
        r2tsn: u32,
        ttt: u32,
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

struct WritebackSessionGuard {
    lifecycle: Arc<WritebackLifecycle>,
    handle: Option<SessionHandle>,
    paths: Vec<String>,
}

impl WritebackSessionGuard {
    fn new(lifecycle: Arc<WritebackLifecycle>, handle: SessionHandle) -> Self {
        Self { lifecycle, handle: Some(handle), paths: Vec::new() }
    }

    fn push_path(&mut self, path: &str) {
        if !path.is_empty() && !self.paths.iter().any(|p| p == path) {
            self.paths.push(path.to_string());
        }
    }

    fn set_paths(&mut self, paths: Vec<String>) {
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
    /// Menjalankan state machine sesi.
    pub async fn run(mut self) -> Result<(), std::io::Error> {
        let peer_addr = self.peer_addr;
        info!("Sesi baru dimulai dari client: {}", peer_addr);

        self.handle_login_phase().await?;
        let is_super = writeback_cleanup::is_super_client(
            self.config.read().windows.as_ref(),
            &self.client_ip,
        );
        self.is_super = is_super;

        let target_name: String;
        let mut wb_guard: Option<WritebackSessionGuard> = None;

        if self.is_discovery {
            target_name = "discovery".to_string();
            info!("Sesi adalah Discovery Session. Melewati inisialisasi backend.");
        } else if self.target_iqn == self.config.read().gamedisk_target.target_iqn {
            target_name = "gamedisk".to_string();
            let handle = self.lifecycle.begin_session(&self.client_ip, &self.target_iqn);
            let mut guard = WritebackSessionGuard::new(Arc::clone(&self.lifecycle), handle);
            let gamedisks = self.gamedisk_backends.read().unwrap();
            let cfg = self.config.read();
            let dirs = cfg.writeback.writeback_dirs.clone();
            let max_gb = cfg.writeback.max_writeback_per_client_gb;
            let max_speed = cfg.writeback.max_write_speed_mbps;
            for (lun_id, backend) in gamedisks.iter() {
                let name = format!("gamedisk_lun{}", lun_id);
                let wb = GameDiskWriteback::new(&dirs, &self.client_ip, &name, Arc::clone(backend), max_gb, self.is_super, max_speed)?;
                let path = wb.file_path().to_string_lossy().to_string();
                guard.push_path(&path);
                self.writeback_paths.push(path);
                self.backends.insert(*lun_id, wb.backend());
            }
            wb_guard = Some(guard);
        } else if self.config.read().windows.as_ref().map_or(false, |win| self.target_iqn.starts_with(&win.target_iqn_prefix)) {
            let config_guard = self.config.read();
            let win = config_guard.windows.as_ref().unwrap();
            self.is_imagedisk = true;
            let raw_suffix = &self.target_iqn[win.target_iqn_prefix.len()..];
            let suffix = strip_ccboot_suffix(raw_suffix).to_string();
            target_name = suffix.clone();
            let handle = self.lifecycle.begin_session(&self.client_ip, &self.target_iqn);
            let mut guard = WritebackSessionGuard::new(Arc::clone(&self.lifecycle), handle);

            match writeback_imagedisk::init_child_vhd(
                &config_guard,
                &self.client_ip,
                &suffix,
                self.is_super,
            ) {
                Ok(result) => {
                    self.backends.insert(0, result.backend);
                    if let Some(path) = result.writeback_path {
                        guard.push_path(&path);
                        self.image_writeback_path = Some(path);
                    }
                }
                Err(e) => {
                    error!("Gagal init VHD: {}", e);
                    return Ok(());
                }
            }
            wb_guard = Some(guard);
        } else {
            error!("Target IQN tidak valid atau tidak dikenali: {}", self.target_iqn);
            return Ok(());
        }

        // 2. Statistik path writeback
        if !self.is_discovery {
            if self.is_imagedisk {
                let mut paths = Vec::new();
                if let Some(p) = &self.image_writeback_path { paths.push(p.clone()); }
                if paths.is_empty() && self.is_super { paths.push("super.vhd".to_string()); }
                self.stats.set_writeback_paths(&self.client_ip, true, paths);
            } else if !self.writeback_paths.is_empty() {
                self.stats.set_writeback_paths(&self.client_ip, false, self.writeback_paths.clone());
            }
        }

        let cleanup_paths = writeback_cleanup::collect_cleanup_paths(
            self.is_super,
            self.is_imagedisk,
            self.image_writeback_path.as_deref(),
            &self.writeback_paths,
        );
        if let Some(guard) = wb_guard.as_mut() {
            guard.set_paths(cleanup_paths);
        }

        // Destructure self to allow moving out non-copy fields cleanly
        let Session {
            stream,
            peer_addr,
            local_addr,
            client_ip,
            backends,
            is_imagedisk,
            is_super,
            max_recv_data_segment_len,
            max_burst_length,
            first_burst_length,
            max_outstanding_r2t,
            pending_writes,
            exp_cmd_sn,
            max_cmd_sn,
            stats,
            config,
            throttle_window_start,
            throttle_bytes_this_window,
            is_discovery,
            stat_sn,
            ..
        } = self;

        // 3. Split TCP Stream dan Setup Channel
        let (mut read_half, mut write_half) = stream.into_split();
        let (tx, mut rx) = mpsc::channel::<WriterMessage>(1024);
        let (write_tx, mut write_rx) = mpsc::channel::<DiskWriteJob>(256);

        let cache = Arc::new(SessionCache::new());
        crate::backend_cache::attach_session_cache(&backends, &cache, is_super);

        let client_io = stats.client_handle(&client_ip);
        let context = Arc::new(SessionContext {
            client_ip,
            peer_addr,
            local_addr,
            backends,
            is_imagedisk,
            is_super,
            is_discovery,
            max_recv_data_segment_len,
            max_burst_length,
            first_burst_length,
            max_outstanding_r2t,
            pending_writes: Mutex::new(pending_writes),
            exp_cmd_sn: AtomicU32::new(exp_cmd_sn),
            max_cmd_sn: AtomicU32::new(max_cmd_sn),
            stats: Arc::clone(&stats),
            client_io,
            config,
            throttle_window_start,
            throttle_bytes_this_window,
            cache,
            tx,
            write_tx,
            r2t_ttt_counter: AtomicU32::new(1),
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

        let write_context = Arc::clone(&context);
        let write_task = tokio::spawn(async move {
            while let Some(job) = write_rx.recv().await {
                match job {
                    DiskWriteJob::Write { itt, lun_id, lba, num_blocks, buffer, expected_len, fua, exp_data_sn } => {
                        let Some(backend) = write_context.backends.get(&lun_id).cloned() else {
                            let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x05, asc: 0x25, ascq: 0x00 }).await;
                            continue;
                        };
                        let res = tokio::task::spawn_blocking(move || {
                            backend.write_blocks(lba, num_blocks, &buffer)?;
                            if fua { backend.sync()?; }
                            Ok::<(), std::io::Error>(())
                        }).await;
                        match res {
                            Ok(Ok(())) => {
                                let _ = write_context.tx.send(WriterMessage::ScsiResponse {
                                    itt,
                                    status: 0x00,
                                    exp_data_sn,
                                    expected_len: 0,
                                    actual_len: 0,
                                }).await;
                                write_context.stats.record_write_for(&write_context.client_io, write_context.is_imagedisk, expected_len as u64);
                            }
                            Ok(Err(e)) => {
                                error!("Gagal menulis data ke disk LUN {} LBA {}: {}", lun_id, lba, e);
                                let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x03, asc: 0x0C, ascq: 0x00 }).await;
                            }
                            Err(e) => error!("Disk write task panicked: {}", e),
                        }
                    }
                    DiskWriteJob::Sync { itt, lun_id, lun } => {
                        let Some(backend) = write_context.backends.get(&lun_id).cloned() else {
                            let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x05, asc: 0x25, ascq: 0x00 }).await;
                            continue;
                        };
                        let res = tokio::task::spawn_blocking(move || backend.sync()).await;
                        match res {
                            Ok(Ok(())) => {
                                let _ = write_context.tx.send(WriterMessage::ScsiResponse { itt, status: 0x00, exp_data_sn: 0, expected_len: 0, actual_len: 0 }).await;
                            }
                            Ok(Err(e)) => {
                                error!("Gagal sinkronisasi cache LUN {}: {}", lun, e);
                                let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x03, asc: 0x0C, ascq: 0x00 }).await;
                            }
                            Err(e) => error!("Sync task panicked: {}", e),
                        }
                    }
                    DiskWriteJob::Flush { done } => {
                        let backends = write_context.backends.clone();
                        let res = tokio::task::spawn_blocking(move || crate::backend_cache::flush_backends(&backends)).await;
                        let msg = match res {
                            Ok(Ok(())) => Ok(()),
                            Ok(Err(e)) => Err(e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = done.send(msg);
                    }
                    DiskWriteJob::Shutdown { done } => {
                        let backends = write_context.backends.clone();
                        let res = tokio::task::spawn_blocking(move || crate::backend_cache::flush_backends(&backends)).await;
                        let msg = match res {
                            Ok(Ok(())) => Ok(()),
                            Ok(Err(e)) => Err(e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = done.send(msg);
                        break;
                    }
                }
            }
        });

        let idle_context = Arc::downgrade(&context);
        let idle_handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                ticker.tick().await;
                let Some(ctx) = idle_context.upgrade() else { break; };
                if !ctx.cache.should_idle_flush() {
                    continue;
                }
                let (done_tx, done_rx) = tokio::sync::oneshot::channel();
                if ctx.write_tx.send(DiskWriteJob::Flush { done: done_tx }).await.is_err() {
                    break;
                }
                if let Ok(Err(e)) = done_rx.await {
                    error!("Idle flush cache gagal: {}", e);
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
                        } else if scsi_opcode == 0x28 || scsi_opcode == 0x88 {
                            match context_reader.try_handle_read_hit(&req).await {
                                Ok(true) => {}
                                Ok(false) => {
                                    context_reader.stats.cache_misses.fetch_add(1, Ordering::Relaxed);
                                    let started = std::time::Instant::now();
                                    let ctx = Arc::clone(&context_reader);
                                    tokio::spawn(async move {
                                        if let Err(e) = ctx.handle_scsi_cmd(req).await {
                                            error!("Gagal memproses SCSI-Cmd: {}", e);
                                        }
                                        ctx.stats.read_miss_nanos.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
                                    });
                                }
                                Err(e) => error!("Gagal memproses SCSI-Cmd READ: {}", e),
                            }
                        } else {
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

        drop(context_reader);

        if let Err(e) = loop_result {
            info!("Session error atau terputus: {}", e);
        }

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
