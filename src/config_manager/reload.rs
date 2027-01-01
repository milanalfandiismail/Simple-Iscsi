use std::collections::HashMap;
use std::sync::Arc;

use super::{plan_config_reload, ReloadPlan, SharedConfig};
use crate::backend::Backend;
use crate::service_manager::ServiceManager;

pub async fn apply_config_file(
    config_path: &str,
    clients_path: &str,
    shared_config: &SharedConfig,
    gamedisk_backends: &Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
    service_manager: &Arc<ServiceManager>,
) -> Result<ReloadPlan, String> {
    let _guard = shared_config.reload_lock.lock().await;
    if let Some(ref dhcp_cfg) = shared_config.read().dhcp {
        let dhcp_end = dhcp_cfg.end_ip.clone().unwrap_or_else(|| {
            let start_parts: Vec<&str> = dhcp_cfg.start_ip.split('.').collect();
            if start_parts.len() >= 3 {
                format!("{}.{}.{}.{}", start_parts[0], start_parts[1], start_parts[2], 200)
            } else {
                dhcp_cfg.start_ip.clone()
            }
        });
        let _ = crate::config::auto_fix_duplicate_ips(clients_path, &dhcp_cfg.start_ip, &dhcp_end);
    }

    let old_config = shared_config.read();
    let new_config = crate::config::load_config(config_path)
        .map_err(|e| format!("Gagal memuat config: {}", e))?;
    crate::cache::image::global_image_cache()
        .apply_config(&new_config.image_cache, new_config.image_manager.as_ref())
        .map_err(|e| format!("Gagal menerapkan image read cache: {}", e))?;
    let plan = plan_config_reload(&old_config, &new_config);
    let old_pd = old_config.personal_disk.clone();

    {
        let mut backends_map = gamedisk_backends.write().unwrap();
        let mut new_map = HashMap::new();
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
                    && crate::ccboot_cmd::effective_serial(old_gd_cfg, old_i)
                        == crate::ccboot_cmd::effective_serial(gd_cfg, i)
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
                tracing::info!("Memuat ulang / menambahkan Gamedisk LUN {}: {}", lun_id, gd_path);
                match crate::backend::Backend::new_raw(
                    &gd_path,
                    gd_cfg.block_size,
                    &gd_cfg.vendor_id,
                    &gd_cfg.product_id,
                    &gd_cfg.product_revision,
                ) {
                    Ok(b) => {
                        let b = b.with_serial(Some(crate::ccboot_cmd::effective_serial(gd_cfg, i)));
                        new_map.insert(lun_id, Arc::new(b));
                        tracing::info!("Berhasil memuat Gamedisk LUN {}", lun_id);
                    }
                    Err(e) => {
                        tracing::error!("Gagal menginisialisasi storage gamedisk ({}): {}", gd_path, e);
                    }
                }
            }
        }
        *backends_map = new_map;
    }

    shared_config.update(new_config.clone());
    for dir in &new_config.writeback.writeback_dirs {
        if let Err(e) = std::fs::create_dir_all(dir) {
            tracing::error!("Gagal membuat direktori writeback {:?}: {}", dir, e);
        }
    }
    service_manager.apply_reload_plan(&plan).await;
    if crate::personal_disk::triggers::personal_disk_affects_children(&old_pd, &new_config.personal_disk) {
        let cfg = new_config.clone();
        let clients = crate::config::load_clients(clients_path).unwrap_or_default();
        let mounter = crate::personal_disk::manager::global().mounter();
        let old_pd = old_pd.clone();
        let result = tokio::task::spawn_blocking(move || {
            crate::personal_disk::triggers::sync_after_config_change(&old_pd, &cfg, &clients, mounter.as_ref())
        }).await;
        match result {
            Ok(results) => for r in results {
                if let Some(msg) = r.message { tracing::warn!("Child Image {}: {:?} {}", r.image_key, r.status, msg); }
            },
            Err(e) => tracing::error!("Gagal sync Child Image: {}", e),
        }
    }
    Ok(plan)
}
