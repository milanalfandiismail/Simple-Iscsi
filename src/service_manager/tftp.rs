use super::*;

impl ServiceManager {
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
                let bound = tftp_server.bound_ips();
                let handle = tokio::spawn(async move {
                    tftp_server.run(shutdown_rx).await;
                });

                let mut task_guard = self.tftp_task.lock().await;
                let mut tx_guard = self.tftp_shutdown_tx.lock().await;
                *task_guard = Some(handle);
                *tx_guard = Some(shutdown_tx);
                self.set_tftp_status(ServiceState::Running);
                self.set_tftp_bind(bound.iter().map(|ip| format!("{}:69", ip)).collect());
                info!("✅ TFTP siap: udp://{}:69", bound.join(", "));
            }
            Err(e) => {
                error!("❌ Gagal memulai TFTP Server: {}", e);
                self.set_tftp_bind(Vec::new());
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
        self.set_tftp_bind(Vec::new());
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
}
