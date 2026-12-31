use super::*;

impl ServiceManager {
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
}
