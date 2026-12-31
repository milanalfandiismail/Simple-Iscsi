use super::*;

pub(super) fn handle(
    method: &str,
    path: &str,
    query_params: &HashMap<&str, &str>,
    body: &str,
    config: &SharedConfig,
    stats: &Arc<ServerStats>,
) -> Option<String> {
    let resp = match (method, path) {
        ("GET", "/api/config") => {
            match fs::read_to_string("config.toml") {
                Ok(content) => build_response(200, "OK", "text/plain", &content),
                Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
            }
        }

        ("POST", "/api/config") => {
            if let Err(e) = fs::write("config.toml", &body) {
                build_response(500, "Internal Server Error", "text/plain", &e.to_string())
            } else {
                build_response(200, "OK", "text/plain", "Config saved successfully")
            }
        }

        ("GET", "/api/clients") => {
            crate::api::routes_client::get_clients()
        }

        ("POST", "/api/clients") => {
            crate::api::routes_client::post_clients(&body)
        }

        ("GET", "/api/config/json") => {
            match crate::config::load_config("config.toml") {
                Ok(cfg) => {
                    match serde_json::to_string(&cfg) {
                        Ok(json_str) => build_response(200, "OK", "application/json", &json_str),
                        Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
                    }
                }
                Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
            }
        }

        ("POST", "/api/config/json") => {
            debug!("Menerima request config ({} bytes)", body.len());
            match serde_json::from_str::<crate::config::Config>(&body) {
                Ok(cfg) => {
                    debug!(
                        "Config valid: {} gamedisk, {} writeback dir, dhcp={}",
                        cfg.gamedisk.len(),
                        cfg.writeback.writeback_dirs.len(),
                        cfg.dhcp.as_ref().map(|d| d.enabled).unwrap_or(false)
                    );
                    match toml::to_string(&cfg) {
                        Ok(toml_str) => {
                            debug!("Config TOML serialized ({} bytes)", toml_str.len());
                            if let Err(e) = fs::write("config.toml", &toml_str) {
                                error!("Gagal menulis file config.toml: {}", e);
                                build_response(500, "Internal Server Error", "text/plain", &e.to_string())
                            } else {
                                // Watcher yang menerapkan reload agar perubahan DHCP/TFTP terdeteksi
                                // (jika shared_config diperbarui di sini, watcher melihat old==new).
                                info!("Config.toml diperbarui. Watcher akan menerapkan reload otomatis tanpa restart iSCSI.");
                                build_response(200, "OK", "text/plain", "Config saved. Reload otomatis diterapkan tanpa restart aplikasi/iSCSI.")
                            }
                        }
                        Err(e) => {
                            error!("Gagal serialisasi TOML: {}", e);
                            build_response(500, "Internal Server Error", "text/plain", &e.to_string())
                        }
                    }
                }
                Err(e) => {
                    error!("Gagal parsing JSON body: {}", e);
                    build_response(400, "Bad Request", "text/plain", &format!("Invalid JSON: {}", e))
                }
            }
        }

        ("GET", "/api/clients/json") => {
            crate::api::routes_client::get_clients_json()
        }

        ("POST", "/api/clients/json") => {
            crate::api::routes_client::post_clients_json(stats, &body)
        }

        ("POST", "/api/clients/autofix") => {
            crate::api::routes_client::post_clients_autofix(config)
        }

        ("GET", "/api/system/drives") => {
            crate::api::routes_disk::get_system_drives()
        }

        ("GET", "/api/system/logical_drives_detail") => {
            crate::api::routes_disk::get_logical_drives_detail()
        }

        ("GET", "/api/system/network_interfaces") => {
            crate::api::routes_disk::get_network_interfaces()
        }

        ("GET", "/api/system/tftp_folders") => {
            crate::api::routes_tftp::get_tftp_folders(config)
        }

        ("GET", "/api/system/tftp_root") => {
            crate::api::routes_tftp::get_tftp_root(config)
        }

        ("POST", "/api/system/tftp_folders/pick") => {
            crate::api::routes_tftp::post_tftp_pick_folder(config)
        }

        ("POST", "/api/system/tftp_folders/create") => {
            crate::api::routes_tftp::post_tftp_folders_create(config, &body)
        }

        ("POST", "/api/system/tftp_folders/delete") => {
            crate::api::routes_tftp::post_tftp_folders_delete(config, &body)
        }

        ("GET", "/api/system/vhds") => {
            crate::api::routes_vhd::get_system_vhds(config)
        }

        ("POST", "/api/system/select_vhd") => {
            crate::api::routes_vhd::post_system_select_vhd()
        }

        ("GET", "/api/vhd") => {
            crate::api::routes_vhd::get_vhd(config)
        }

        ("GET", "/api/vhd/backups") => {
            crate::api::routes_vhd::get_vhd_backups(config, &query_params)
        }

        ("POST", "/api/vhd/restore") => {
            crate::api::routes_vhd::post_vhd_restore(config, &body)
        }

        ("POST", "/api/vhd/merge") => {
            crate::api::routes_vhd::post_vhd_merge(&body)
        }

        ("GET", "/api/vhd/merge_status") | ("GET", "/api/superclient/status") => {
            crate::api::routes_vhd::get_merge_status(config)
        }

        ("POST", "/api/superclient/set") => {
            crate::api::routes_client::post_superclient_set(config, stats, &body)
        }

        ("POST", "/api/superclient/commit") => {
            crate::api::routes_client::post_superclient_commit(config, stats, &body)
        }

        ("POST", "/api/superclient/discard") => {
            crate::api::routes_client::post_superclient_discard(config, stats, &body)
        }


        ("GET", "/api/tftp/files") => {
            crate::api::routes_tftp::get_tftp_files(config)
        }

        ("GET", "/api/tftp/read") => {
            crate::api::routes_tftp::get_tftp_read(config, &query_params)
        }

        ("POST", "/api/tftp/write") => {
            crate::api::routes_tftp::post_tftp_write(config, &body)
        }

        ("GET", "/api/writeback/files") => {
            crate::api::routes_disk::get_writeback_files(config)
        }

        ("POST", "/api/writeback/clear") => {
            crate::api::routes_disk::post_writeback_clear(config, &body)
        }
        _ => return None,
    };
    Some(resp)
}
