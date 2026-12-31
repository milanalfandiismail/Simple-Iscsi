use super::*;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ReloadServices {
    None,
    Start,
    Stop,
    Restart { dhcp: bool, tftp: bool },
}

pub(super) fn plan_reload_services(
    old_enabled: bool,
    new_enabled: bool,
    dhcp_changed: bool,
    tftp_changed: bool,
) -> ReloadServices {
    match (old_enabled, new_enabled) {
        (false, true) => ReloadServices::Start,
        (true, false) => ReloadServices::Stop,
        (true, true) if dhcp_changed || tftp_changed => {
            ReloadServices::Restart { dhcp: dhcp_changed, tftp: tftp_changed }
        }
        _ => ReloadServices::None,
    }
}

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
        let mut last_config_mtime = std::fs::metadata(&config_path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        let mut last_clients_mtime = std::fs::metadata(&clients_path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
        loop {
            interval.tick().await;
            
            let current_config_mtime = std::fs::metadata(&config_path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            let current_clients_mtime = std::fs::metadata(&clients_path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            
            let config_changed = current_config_mtime != last_config_mtime;
            let clients_changed = current_clients_mtime != last_clients_mtime;
            
            if config_changed || clients_changed {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                let recheck_config = std::fs::metadata(&config_path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
                let recheck_clients = std::fs::metadata(&clients_path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
                if recheck_config != current_config_mtime || recheck_clients != current_clients_mtime {
                    continue;
                }
                info!("Mendeteksi perubahan pada file konfigurasi...");
                if let Some(ref dhcp_cfg) = shared_config.read().dhcp {
                    let dhcp_end = dhcp_cfg.end_ip.clone().unwrap_or_else(|| {
                        let start_parts: Vec<&str> = dhcp_cfg.start_ip.split('.').collect();
                        format!("{}.{}.{}.{}", start_parts[0], start_parts[1], start_parts[2], 200)
                    });
                    let _ = crate::config::auto_fix_duplicate_ips(&clients_path, &dhcp_cfg.start_ip, &dhcp_end);
                }

                let reload_actions = match crate::config::load_config(&config_path) {
                    Ok(new_config) => {
                        match crate::cache::image::global_image_cache().apply_config(&new_config.image_cache, new_config.image_manager.as_ref()) {
                            Ok(()) => {
                                let mb = crate::cache::image::global_image_cache().total_capacity_bytes() / (1024 * 1024);
                                info!("Image read cache diterapkan: {} MB", mb);
                            }
                            Err(e) => {
                                error!("Gagal menerapkan image read cache: {}", e);
                                last_config_mtime = current_config_mtime;
                                last_clients_mtime = current_clients_mtime;
                                continue;
                            }
                        }
                        let old_config = shared_config.read();
                        let mut backends_map = gamedisk_backends.write().unwrap();
                        let mut new_map = std::collections::HashMap::new();
                        for (i, gd_cfg) in new_config.gamedisk.iter().enumerate() {
                            let lun_id = i as u8;
                            let mut reused = false;
                            for (old_i, old_gd_cfg) in old_config.gamedisk.iter().enumerate() {
                                if old_i as u8 == lun_id
                                    && crate::config::gamedisk_path(old_gd_cfg) == crate::config::gamedisk_path(gd_cfg)
                                    && old_gd_cfg.physical_disk == gd_cfg.physical_disk
                                    && old_gd_cfg.vendor_id == gd_cfg.vendor_id
                                    && old_gd_cfg.product_id == gd_cfg.product_id
                                    && old_gd_cfg.product_revision == gd_cfg.product_revision
                                    && crate::ccboot_cmd::effective_serial(old_gd_cfg, old_i) == crate::ccboot_cmd::effective_serial(gd_cfg, i)
                                {
                                    if let Some(b) = backends_map.get(&lun_id) {
                                        new_map.insert(lun_id, Arc::clone(b));
                                        reused = true;
                                        break;
                                    }
                                }
                            }
                            if !reused {
                                let gd_path = crate::config::gamedisk_path(gd_cfg);
                                info!("Memuat ulang / menambahkan Gamedisk LUN {}: {}", lun_id, gd_path);
                                match crate::backend::Backend::new_raw(&gd_path, gd_cfg.block_size, &gd_cfg.vendor_id, &gd_cfg.product_id, &gd_cfg.product_revision) {
                                    Ok(b) => { let b = b.with_serial(Some(crate::ccboot_cmd::effective_serial(gd_cfg, i))); new_map.insert(lun_id, Arc::new(b)); info!("Berhasil memuat Gamedisk LUN {}", lun_id); }
                                    Err(e) => error!("Gagal menginisialisasi storage gamedisk ({}): {}", gd_path, e),
                                }
                            }
                        }
                        *backends_map = new_map;
                        let mut old_dhcp = serde_json::to_value(&old_config.dhcp).ok();
                        let mut new_dhcp = serde_json::to_value(&new_config.dhcp).ok();
                        if let Some(obj) = old_dhcp.as_mut().and_then(|v| v.as_object_mut()) { obj.remove("tftp_dir"); }
                        if let Some(obj) = new_dhcp.as_mut().and_then(|v| v.as_object_mut()) { obj.remove("tftp_dir"); }
                        let old_tftp = old_config.dhcp.as_ref().map(|d| d.tftp_dir.clone());
                        let new_tftp = new_config.dhcp.as_ref().map(|d| d.tftp_dir.clone());
                        let old_addr = serde_json::to_string(&old_config.server.address).ok();
                        let new_addr = serde_json::to_string(&new_config.server.address).ok();
                        let dhcp_changed = old_dhcp != new_dhcp;
                        let tftp_changed = old_tftp != new_tftp || old_addr != new_addr;
                        let old_dirs = old_config.writeback.writeback_dirs.clone();
                        let new_dirs = new_config.writeback.writeback_dirs.clone();
                        let old_enabled = old_config.dhcp.as_ref().map(|d| d.enabled).unwrap_or(false);
                        let new_enabled = new_config.dhcp.as_ref().map(|d| d.enabled).unwrap_or(false);
                        let old_cc = old_config.ccboot_cmd.clone();
                        let new_cc = new_config.ccboot_cmd.clone();
                        shared_config.update(new_config);
                        Some((dhcp_changed, tftp_changed, old_enabled, new_enabled, old_dirs, new_dirs, old_cc, new_cc))
                    }
                    Err(e) => {
                        error!("❌ Gagal me-reload konfigurasi: {}", e);
                        last_config_mtime = current_config_mtime;
                        last_clients_mtime = current_clients_mtime;
                        None
                    }
                };
                if let Some((dhcp_changed, tftp_changed, old_enabled, new_enabled, old_dirs, new_dirs, old_cc, new_cc)) = reload_actions {
                    if old_dirs != new_dirs {
                        for dir in &new_dirs {
                            if let Err(e) = std::fs::create_dir_all(dir) {
                                error!("Gagal membuat direktori writeback {:?}: {}", dir, e);
                            } else {
                                info!("Writeback dir siap di: {}", dir);
                            }
                        }
                    }
                    match plan_reload_services(old_enabled, new_enabled, dhcp_changed, tftp_changed) {
                        ReloadServices::Start => {
                            service_manager.start_dhcp().await;
                            service_manager.start_tftp().await;
                        }
                        ReloadServices::Stop => {
                            service_manager.stop_dhcp().await;
                            service_manager.stop_tftp().await;
                        }
                        ReloadServices::Restart { dhcp, tftp } => {
                            if dhcp { service_manager.restart_dhcp().await; }
                            if tftp { service_manager.restart_tftp().await; }
                        }
                        ReloadServices::None => {}
                    }
                    if new_cc.enabled && (!old_cc.enabled || old_cc.port != new_cc.port) {
                        service_manager.restart_ccboot_cmd().await;
                    } else if !new_cc.enabled && old_cc.enabled {
                        service_manager.stop_ccboot_cmd().await;
                    }
                    info!("✅ Konfigurasi berhasil di-reload!");
                    last_config_mtime = current_config_mtime;
                    last_clients_mtime = current_clients_mtime;
                }
            }
        }
    });
}

