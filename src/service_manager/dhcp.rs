use super::*;

impl ServiceManager {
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
                let summary = crate::netboot::bind_plan::dhcp_bind_summary(&self.config.read());
                self.set_dhcp_bind(Some(summary.clone()));
                info!("✅ DHCP siap: {}", summary);
                self.start_pxe_http_internal().await;
            }
            Err(e) => {
                error!("❌ Gagal memulai DHCP Server: {}", e);
                self.set_dhcp_bind(None);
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
        self.set_dhcp_bind(None);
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
}
