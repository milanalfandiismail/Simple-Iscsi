use super::*;

pub fn start_config_watcher(
    shared_config: SharedConfig,
    gamedisk_backends: Arc<std::sync::RwLock<std::collections::HashMap<u8, Arc<crate::backend::Backend>>>>,
    config_path: String,
    clients_path: String,
    service_manager: Arc<crate::service_manager::ServiceManager>,
) {
    use std::time::SystemTime;
    use tracing::{info, error};

    tokio::spawn(async move {
        let mut last_config_mtime = std::fs::metadata(&config_path)
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let mut last_clients_mtime = std::fs::metadata(&clients_path)
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);

        let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
        loop {
            interval.tick().await;
            let current_config_mtime = std::fs::metadata(&config_path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let current_clients_mtime = std::fs::metadata(&clients_path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);

            if current_config_mtime != last_config_mtime || current_clients_mtime != last_clients_mtime {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                let recheck_config = std::fs::metadata(&config_path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                let recheck_clients = std::fs::metadata(&clients_path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if recheck_config != current_config_mtime || recheck_clients != current_clients_mtime {
                    continue;
                }
                info!("Mendeteksi perubahan pada file konfigurasi...");
                match apply_config_file(
                    &config_path,
                    &clients_path,
                    &shared_config,
                    &gamedisk_backends,
                    &service_manager,
                ).await {
                    Ok(_) => info!("✅ Konfigurasi berhasil di-reload!"),
                    Err(e) => error!("❌ Gagal me-reload konfigurasi: {}", e),
                }
                last_config_mtime = current_config_mtime;
                last_clients_mtime = current_clients_mtime;
            }
        }
    });
}
