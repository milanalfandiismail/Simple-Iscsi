use super::*;

impl ServiceManager {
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
