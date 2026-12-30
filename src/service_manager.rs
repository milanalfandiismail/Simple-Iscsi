use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{error, info};
use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::config_manager::SharedConfig;
use crate::stats::ServerStats;
use crate::writeback_lifecycle::WritebackLifecycle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceState {
    Running,
    Stopped,
    Restarting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatusReport {
    pub iscsi: ServiceState,
    pub dhcp: ServiceState,
    pub tftp: ServiceState,
    pub ccboot_cmd: ServiceState,
}

pub struct ServiceManager {
    config: SharedConfig,
    stats: Arc<ServerStats>,
    backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
    clients_path: String,
    lifecycle: Arc<WritebackLifecycle>,
    
    // Task Handles & Sinyal Kontrol
    dhcp_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    dhcp_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,

    pxe_http_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    pxe_http_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,
    
    tftp_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    tftp_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,
    
    iscsi_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    iscsi_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,

    ccboot_cmd_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    ccboot_cmd_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,
    
    status_lock: Arc<std::sync::RwLock<ServiceStatusReport>>,
}

impl ServiceManager {
    pub fn new(
        config: SharedConfig,
        stats: Arc<ServerStats>,
        backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
        clients_path: String,
    ) -> Arc<Self> {
        let initial_dhcp_state = if config.read().dhcp.as_ref().map(|d| d.enabled).unwrap_or(false) {
            ServiceState::Stopped
        } else {
            ServiceState::Stopped
        };

        let grace = std::time::Duration::from_secs(config.read().writeback.cleanup_grace_seconds);
        let lifecycle = WritebackLifecycle::new(grace);
        Arc::new(ServiceManager {
            config,
            stats,
            backends,
            clients_path,
            lifecycle,
            dhcp_task: Mutex::new(None),
            dhcp_shutdown_tx: Mutex::new(None),
            pxe_http_task: Mutex::new(None),
            pxe_http_shutdown_tx: Mutex::new(None),
            tftp_task: Mutex::new(None),
            tftp_shutdown_tx: Mutex::new(None),
            iscsi_task: Mutex::new(None),
            iscsi_shutdown_tx: Mutex::new(None),
            ccboot_cmd_task: Mutex::new(None),
            ccboot_cmd_shutdown_tx: Mutex::new(None),
            status_lock: Arc::new(std::sync::RwLock::new(ServiceStatusReport {
                iscsi: ServiceState::Stopped,
                dhcp: initial_dhcp_state,
                tftp: initial_dhcp_state,
                ccboot_cmd: ServiceState::Stopped,
            })),
        })
    }

    pub fn get_status(&self) -> ServiceStatusReport {
        self.status_lock.read().unwrap().clone()
    }

    pub fn get_backends(&self) -> Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>> {
        Arc::clone(&self.backends)
    }

    fn set_dhcp_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.dhcp = state;
    }

    fn set_tftp_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.tftp = state;
    }

    fn set_iscsi_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.iscsi = state;
    }

    fn set_ccboot_cmd_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.ccboot_cmd = state;
    }

    // ──────────────────────────────────────────────────────────────────────────
    // DHCP Service Management
    // ──────────────────────────────────────────────────────────────────────────

    pub async fn start_dhcp(&self) {
        if self.config.read().dhcp.is_none() {
            error!("❌ Gagal memulai DHCP Server: Konfigurasi [dhcp] tidak ditemukan di config.toml.");
            self.set_dhcp_status(ServiceState::Error);
            return;
        }

        // Aktifkan flag enabled pada runtime config saat user menyalakan DHCP
        self.config.set_dhcp_enabled(true);

        // Hentikan instance DHCP lama jika sedang berjalan
        self.stop_dhcp_internal().await;

        self.set_dhcp_status(ServiceState::Restarting);

        let (shutdown_tx, shutdown_rx) = tokio::sync::broadcast::channel::<()>(1);
        
        let mut attempts = 0u32;
        let dhcp_result = loop {
            match crate::netboot::dhcp::DhcpServer::new(self.config.clone(), self.stats.clone(), shutdown_tx.subscribe()).await {
                Ok(server) => break Ok(server),
                Err(e) if attempts < 10 && e.kind() == std::io::ErrorKind::AddrInUse => {
                    attempts += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                Err(e) => break Err(e),
            }
        };
        match dhcp_result {
            Ok(dhcp_server) => {
                let handle = tokio::spawn(async move {
                    dhcp_server.run(shutdown_rx).await;
                });

                let mut task_guard = self.dhcp_task.lock().await;
                let mut tx_guard = self.dhcp_shutdown_tx.lock().await;
                *task_guard = Some(handle);
                *tx_guard = Some(shutdown_tx);
                self.set_dhcp_status(ServiceState::Running);
                info!("✅ DHCP Server berhasil dijalankan di 0.0.0.0:67.");
                self.start_pxe_http_internal().await;
            }
            Err(e) => {
                error!("❌ Gagal memulai DHCP Server: {}", e);
                self.set_dhcp_status(ServiceState::Error);
            }
        }
    }

    pub async fn stop_dhcp(&self) {
        self.set_dhcp_status(ServiceState::Restarting);

        // Tandai disabled pada runtime config saat user mematikan DHCP
        self.config.set_dhcp_enabled(false);

        self.stop_dhcp_internal().await;

        self.set_dhcp_status(ServiceState::Stopped);
        info!("🛑 DHCP Server telah dihentikan.");
    }

    async fn stop_dhcp_internal(&self) {
        self.stop_pxe_http_internal().await;
        // Kirim sinyal shutdown
        {
            let mut tx_guard = self.dhcp_shutdown_tx.lock().await;
            if let Some(tx) = tx_guard.take() {
                let _ = tx.send(());
            }
        }

        // Abort dan tunggu task keluar
        {
            let mut task_guard = self.dhcp_task.lock().await;
            if let Some(mut handle) = task_guard.take() {
                if tokio::time::timeout(std::time::Duration::from_secs(2), &mut handle).await.is_err() {
                    handle.abort();
                    let _ = handle.await;
                }
            }
        }
    }

    async fn start_pxe_http_internal(&self) {
        let (shutdown_tx, shutdown_rx) = tokio::sync::broadcast::channel::<()>(1);
        let handle = crate::netboot::pxe_http::start_pxe_http(
            self.config.clone(),
            self.clients_path.clone(),
            self.lifecycle.clone(),
            shutdown_tx.clone(),
            shutdown_rx,
        ).await;
        if let Some(handle) = handle {
            *self.pxe_http_task.lock().await = Some(handle);
            *self.pxe_http_shutdown_tx.lock().await = Some(shutdown_tx);
        }
    }

    async fn stop_pxe_http_internal(&self) {
        if let Some(tx) = self.pxe_http_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.pxe_http_task.lock().await.take() {
            handle.abort();
            let _ = handle.await;
        }
    }

    pub async fn restart_dhcp(&self) {
        info!("🔄 Merestart DHCP Server secara instan...");
        self.stop_dhcp_internal().await;
        // Jeda mikro 15ms untuk memastikan OS socket cleanup
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        self.start_dhcp().await;
    }

    // ──────────────────────────────────────────────────────────────────────────
    // TFTP Service Management
    // ──────────────────────────────────────────────────────────────────────────

    pub async fn start_tftp(&self) {
        if self.config.read().dhcp.is_none() {
            error!("❌ Gagal memulai TFTP Server: Konfigurasi netboot/TFTP tidak ditemukan di config.toml.");
            self.set_tftp_status(ServiceState::Error);
            return;
        }

        // Hentikan instance TFTP lama jika sedang berjalan
        self.stop_tftp_internal().await;

        self.set_tftp_status(ServiceState::Restarting);

        let (shutdown_tx, shutdown_rx) = tokio::sync::broadcast::channel::<()>(1);

        let mut attempts = 0u32;
        let tftp_result = loop {
            match crate::netboot::tftp::TftpServer::new(self.config.clone(), self.lifecycle.clone()).await {
                Ok(server) => break Ok(server),
                Err(e) if attempts < 10 && e.kind() == std::io::ErrorKind::AddrInUse => {
                    attempts += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                Err(e) => break Err(e),
            }
        };
        match tftp_result {
            Ok(tftp_server) => {
                let handle = tokio::spawn(async move {
                    tftp_server.run(shutdown_rx).await;
                });

                let mut task_guard = self.tftp_task.lock().await;
                let mut tx_guard = self.tftp_shutdown_tx.lock().await;
                *task_guard = Some(handle);
                *tx_guard = Some(shutdown_tx);
                self.set_tftp_status(ServiceState::Running);
                info!("✅ TFTP Server berhasil dijalankan di 0.0.0.0:69.");
            }
            Err(e) => {
                error!("❌ Gagal memulai TFTP Server: {}", e);
                self.set_tftp_status(ServiceState::Error);
            }
        }
    }

    pub async fn stop_tftp(&self) {
        self.set_tftp_status(ServiceState::Restarting);
        self.stop_tftp_internal().await;
        self.set_tftp_status(ServiceState::Stopped);
        info!("🛑 TFTP Server telah dihentikan.");
    }

    async fn stop_tftp_internal(&self) {
        {
            let mut tx_guard = self.tftp_shutdown_tx.lock().await;
            if let Some(tx) = tx_guard.take() {
                let _ = tx.send(());
            }
        }

        {
            let mut task_guard = self.tftp_task.lock().await;
            if let Some(mut handle) = task_guard.take() {
                if tokio::time::timeout(std::time::Duration::from_secs(2), &mut handle).await.is_err() {
                    handle.abort();
                    let _ = handle.await;
                }
            }
        }
    }

    pub async fn restart_tftp(&self) {
        info!("🔄 Merestart TFTP Server secara instan...");
        self.stop_tftp_internal().await;
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        self.start_tftp().await;
    }

    // ──────────────────────────────────────────────────────────────────────────
    // iSCSI Server Management
    // ──────────────────────────────────────────────────────────────────────────

    pub async fn start_iscsi(&self) {
        self.stop_iscsi_internal().await;

        self.set_iscsi_status(ServiceState::Restarting);

        let (shutdown_tx, shutdown_rx) = tokio::sync::broadcast::channel::<()>(1);

        let config_clone = self.config.clone();
        let backends_clone = Arc::clone(&self.backends);
        let stats_clone = Arc::clone(&self.stats);
        let lifecycle_clone = Arc::clone(&self.lifecycle);

        let handle = tokio::spawn(async move {
            if let Err(e) = crate::server::start_server(
                config_clone,
                backends_clone,
                stats_clone,
                lifecycle_clone,
                shutdown_rx,
            ).await {
                error!("iSCSI listener terhenti dengan error: {}", e);
            }
        });

        let mut task_guard = self.iscsi_task.lock().await;
        let mut tx_guard = self.iscsi_shutdown_tx.lock().await;
        *task_guard = Some(handle);
        *tx_guard = Some(shutdown_tx);
        self.set_iscsi_status(ServiceState::Running);
        info!("✅ iSCSI Daemon listener aktif.");
    }

    pub async fn stop_iscsi(&self) {
        self.set_iscsi_status(ServiceState::Restarting);
        self.stop_iscsi_internal().await;
        self.set_iscsi_status(ServiceState::Stopped);
        info!("🛑 iSCSI Daemon listener telah dihentikan.");
    }

    async fn stop_iscsi_internal(&self) {
        {
            let mut tx_guard = self.iscsi_shutdown_tx.lock().await;
            if let Some(tx) = tx_guard.take() {
                let _ = tx.send(());
            }
        }

        {
            let mut task_guard = self.iscsi_task.lock().await;
            if let Some(handle) = task_guard.take() {
                handle.abort();
                let _ = handle.await;
            }
        }
    }

    pub async fn restart_iscsi(&self) {
        info!("🔄 Merestart iSCSI Daemon listener...");
        self.stop_iscsi_internal().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        self.start_iscsi().await;
    }

    // ──────────────────────────────────────────────────────────────────────────
    // CCBoot Command Service Management
    // ──────────────────────────────────────────────────────────────────────────

    pub async fn start_ccboot_cmd(&self) {
        let cfg = self.config.read().ccboot_cmd.clone();
        if !cfg.enabled {
            self.set_ccboot_cmd_status(ServiceState::Stopped);
            return;
        }
        self.stop_ccboot_cmd_internal().await;
        self.set_ccboot_cmd_status(ServiceState::Restarting);
        let addr = format!("0.0.0.0:{}", cfg.port);
        let mut attempts = 0u32;
        let listener = loop {
            match tokio::net::TcpListener::bind(&addr).await {
                Ok(l) => break l,
                Err(e) if attempts < 10 && e.kind() == std::io::ErrorKind::AddrInUse => {
                    attempts += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                Err(e) => {
                    error!("Gagal bind CCBoot command service {}: {}", addr, e);
                    self.set_ccboot_cmd_status(ServiceState::Error);
                    return;
                }
            }
        };
        let (shutdown_tx, shutdown_rx) = tokio::sync::broadcast::channel::<()>(1);
        let config = self.config.clone();
        let clients_path = self.clients_path.clone();
        let handle = tokio::spawn(async move {
            crate::ccboot_cmd::service::run(listener, config, clients_path, shutdown_rx).await;
        });
        *self.ccboot_cmd_task.lock().await = Some(handle);
        *self.ccboot_cmd_shutdown_tx.lock().await = Some(shutdown_tx);
        self.set_ccboot_cmd_status(ServiceState::Running);
        info!("✅ CCBoot command service aktif di TCP {}", cfg.port);
    }

    pub async fn stop_ccboot_cmd(&self) {
        self.set_ccboot_cmd_status(ServiceState::Restarting);
        self.stop_ccboot_cmd_internal().await;
        self.set_ccboot_cmd_status(ServiceState::Stopped);
        info!("🛑 CCBoot command service dihentikan.");
    }

    async fn stop_ccboot_cmd_internal(&self) {
        if let Some(tx) = self.ccboot_cmd_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.ccboot_cmd_task.lock().await.take() {
            handle.abort();
            let _ = handle.await;
        }
    }

    pub async fn restart_ccboot_cmd(&self) {
        self.stop_ccboot_cmd_internal().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        self.start_ccboot_cmd().await;
    }

    // ──────────────────────────────────────────────────────────────────────────
    // Global Multi-Service Operations
    // ──────────────────────────────────────────────────────────────────────────

    pub async fn start_configured(&self) {
        info!("🚀 Memulai layanan Simple-Iscsi sesuai konfigurasi awal...");
        self.start_iscsi().await;

        let dhcp_enabled = self.config.read().dhcp.as_ref().map(|d| d.enabled).unwrap_or(false);
        if dhcp_enabled {
            self.start_dhcp().await;
            self.start_tftp().await;
        } else {
            info!("ℹ️ DHCP & TFTP Server dinonaktifkan di config.toml (dapat diaktifkan lewat Tray/Dashboard).");
        }
        if self.config.read().ccboot_cmd.enabled {
            self.start_ccboot_cmd().await;
        }
    }

    pub async fn start_all(&self) {
        info!("🚀 Memulai seluruh layanan Simple-Iscsi (iSCSI, DHCP, TFTP)...");
        self.start_iscsi().await;
        self.start_dhcp().await;
        self.start_tftp().await;
        self.start_ccboot_cmd().await;
    }

    pub async fn stop_all(&self) {
        info!("🛑 Menghentikan seluruh layanan Simple-Iscsi...");
        self.stop_ccboot_cmd().await;
        self.stop_dhcp().await;
        self.stop_tftp().await;
        self.stop_iscsi().await;
    }

    pub async fn restart_all(&self) {
        info!("🔄 Merestart seluruh layanan Simple-Iscsi (Instant Hot-Reload)...");
        self.restart_dhcp().await;
        self.restart_tftp().await;
        self.restart_ccboot_cmd().await;
        self.restart_iscsi().await;
    }
}
