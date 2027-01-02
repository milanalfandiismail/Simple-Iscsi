use super::*;

pub fn post_superclient_commit(
    config: &crate::config_manager::SharedConfig,
    stats: &std::sync::Arc<crate::stats::ServerStats>,
    body: &str,
) -> String {
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(body);
    match parsed {
        Ok(json_body) => {
            let hostname = json_body["hostname"].as_str().unwrap_or("").trim();
            let ip = json_body["ip"].as_str().unwrap_or("").trim();

            // VALIDASI ONLINE: Klien tidak boleh sedang online saat commit Super Client
            // — Commit saat klien masih konek ke iSCSI dapat menyebabkan partial merge dan korupsi VHD.
            if !ip.is_empty() {
                if let Some(client_s) = stats.client_stats.get(ip) {
                    if client_s.active_sessions.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                        let resp = serde_json::json!({
                            "status": "error",
                            "message": format!("Klien dengan IP {} sedang ONLINE! Matikan / shutdown PC klien terlebih dahulu sebelum melakukan Commit. Merge VHD saat klien aktif dapat menyebabkan korupsi data.", ip)
                        });
                        return crate::server_api::build_response(400, "Bad Request", "application/json", &resp.to_string());
                    }
                }
            }

            // 1. Resolve image_key dari client mapping
            let mut image_key = String::new();
            if let Ok(clients) = crate::config::load_clients("clients.toml") {
                let client = clients.values().find(|c| {
                    (!hostname.is_empty() && c.hostname.as_deref() == Some(hostname)) ||
                    (!ip.is_empty() && c.ip == ip) ||
                    (!hostname.is_empty() && c.ip == hostname)
                });
                if let Some(c) = client {
                    image_key = c.image_manager.clone().unwrap_or_default();
                }
            }

            // Fallback: Jika tidak terdaftar di clients.toml, gunakan image pertama dari image_manager config
            let config_ref = config.read();
            if image_key.is_empty() {
                if let Some(ref img_map) = config_ref.image_manager {
                    if let Some(first_key) = img_map.keys().next() {
                        image_key = first_key.clone();
                    }
                }
            }

            if image_key.is_empty() {
                let _ = crate::config_manager::clear_super_client_config("config.toml");
                config.clear_super_client();
                let resp = serde_json::json!({
                    "status": "ok",
                    "message": "Tidak ada image VHD aktif yang terpasang. Mode Super Client telah dinonaktifkan."
                });
                return crate::server_api::build_response(200, "OK", "application/json", &resp.to_string());
            }

            let base_path = crate::writeback_super::resolve_base_path(&config_ref, &image_key);
            let is_vmdk = crate::vmdk::format::detect_format(&base_path).is_vmdk();
            let super_path = if is_vmdk {
                crate::writeback_super::get_super_path_vmdk(&config_ref, &image_key)
            } else {
                crate::writeback_super::get_super_path(&config_ref, &image_key)
            };

            if crate::writeback_super::super_exists(&super_path) {
                let config_path = "config.toml".to_string();
                let cfg_clone = config.clone();
                let img_key_clone = image_key.clone();
                
                // Synchronously set IS_MERGING to true and init progress to 0 BEFORE responding!
                crate::vhd_merge::start_merge_job(&img_key_clone);

                tokio::spawn(async move {
                    // 1. Buat snapshot metadata di background sebelum merge
                    let _ = tokio::task::spawn_blocking({
                        let b = base_path.clone();
                        let s = super_path.clone();
                        move || crate::vhd_merge::backup_before_merge(&b, &s)
                    }).await;

                    // 2. Jalankan merge differencing VHD ke Base VHD
                    let merge_result = if is_vmdk {
                        crate::vmdk_merge::merge_vmdk(super_path.clone(), base_path).await
                    } else {
                        crate::vhd_merge::merge_vhd(super_path.clone(), base_path).await
                    };
                    match merge_result {
                        Ok(_) => {
                            crate::cache::image::global_image_cache().invalidate(&img_key_clone);
                            let _ = crate::writeback_super::delete_super(&super_path);
                            let _ = crate::config_manager::clear_super_client_config(&config_path);
                            cfg_clone.clear_super_client();
                            let cfg = cfg_clone.read().clone();
                            let key = img_key_clone.clone();
                            let clients = crate::config::load_clients("clients.toml").unwrap_or_default();
                            let mounter = crate::personal_disk::manager::global().mounter();
                            let rebuild = tokio::task::spawn_blocking(move || {
                                crate::personal_disk::triggers::rebuild_after_parent_change(&cfg, &key, &clients, mounter.as_ref())
                            }).await;
                            let mut err = None;
                            match rebuild {
                                Ok(results) => for r in results {
                                    if r.status == crate::personal_disk::child::ChildSyncStatus::Error {
                                        tracing::warn!("Rebuild Child Image {} gagal: {:?}", r.image_key, r.message);
                                        err = r.message;
                                    }
                                },
                                Err(e) => { tracing::error!("Gagal rebuild Child Image: {}", e); err = Some(e.to_string()); }
                            }
                            crate::vhd_merge::finish_merge_job(
                                true,
                                match &err { Some(e) => format!("Commit selesai, tetapi rebuild Child Image gagal: {}", e), None => "Commit Super Client selesai. Perubahan berhasil digabungkan.".to_string() },
                                err,
                            );
                            tracing::info!("Merge Super Client untuk image '{}' berhasil, konfigurasi super client dinonaktifkan.", img_key_clone);
                        }
                        Err(e) => {
                            crate::vhd_merge::finish_merge_job(
                                false,
                                format!("Merge gagal: {}", e),
                                Some(e.to_string()),
                            );
                            tracing::error!("Merge Super Client gagal untuk image '{}': {}", img_key_clone, e);
                        }
                    }
                });
                let resp = serde_json::json!({
                    "status": "ok",
                    "requires_merge": true,
                    "message": "Proses merge VHD Super Client sedang berjalan di background"
                });
                crate::server_api::build_response(200, "OK", "application/json", &resp.to_string())
            } else {
                // File differencing .super.vhd belum terbentuk (klien belum booting)
                let _ = crate::config_manager::clear_super_client_config("config.toml");
                config.clear_super_client();
                let resp = serde_json::json!({
                    "status": "ok",
                    "requires_merge": false,
                    "message": "Tidak ada file differencing VHD (klien belum melakukan perubahan). Mode Super Client berhasil dinonaktifkan."
                });
                crate::server_api::build_response(200, "OK", "application/json", &resp.to_string())
            }
        }
        Err(_) => crate::server_api::build_response(400, "Bad Request", "application/json", r#"{"status":"error","message":"Format JSON request tidak valid"}"#),
    }
}
