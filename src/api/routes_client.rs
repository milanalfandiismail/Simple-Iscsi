use std::fs;
use crate::config::{normalize_client_cache, ClientsConfig};

pub fn get_clients_json() -> String {
    match fs::read_to_string("clients.toml") {
        Ok(content) => {
            match toml::from_str::<ClientsConfig>(&content) {
                Ok(clients_cfg) => {
                    match serde_json::to_string(&clients_cfg) {
                        Ok(json_str) => crate::server_api::build_response(200, "OK", "application/json", &json_str),
                        Err(e) => crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
                    }
                }
                Err(e) => crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
            }
        }
        Err(e) => crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
    }
}

pub fn post_clients_json(stats: &std::sync::Arc<crate::stats::ServerStats>, body: &str) -> String {
    match serde_json::from_str::<ClientsConfig>(body) {
        Ok(mut clients_cfg) => {
            // Validasi: Klien yang sedang ONLINE tidak boleh dihapus
            if let Ok(current_clients) = crate::config::load_clients("clients.toml") {
                for (_, curr_c) in current_clients {
                    let still_exists = clients_cfg.clients.iter().any(|new_c| {
                        new_c.ip == curr_c.ip || new_c.mac.eq_ignore_ascii_case(&curr_c.mac)
                    });
                    if !still_exists {
                        if let Some(client_stat) = stats.client_stats.get(&curr_c.ip) {
                            if client_stat.active_sessions.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                                let hostname = curr_c.hostname.as_deref().unwrap_or(&curr_c.ip);
                                let err_json = serde_json::json!({
                                    "status": "error",
                                    "message": format!("Gagal menghapus: Klien '{}' ({}) sedang ONLINE. Matikan PC terlebih dahulu sebelum menghapus.", hostname, curr_c.ip)
                                });
                                return crate::server_api::build_response(400, "Bad Request", "application/json", &err_json.to_string());
                            }
                        }
                    }
                }
            }

            for client in &mut clients_cfg.clients {
                if let Err(e) = normalize_client_cache(client) {
                    return crate::server_api::build_response(400, "Bad Request", "text/plain", &e);
                }
            }
            if clients_cfg.clients.is_empty() {
                // If there are no clients, write a template instead of `client = []`
                // because `client = []` followed by manual `[[client]]` causes a TOML syntax error.
                let default_clients = r#"# clients.toml - DHCP Clients configuration
# Make sure to indent client properties with 2 spaces for a clean structure.

# Example client entry:
# [[client]]
#   hostname        = "PC-01"
#   mac             = "00:0C:29:A4:BC:F2"
#   ip              = "192.168.137.100"
#   gateway         = "192.168.137.1"
#   dns             = "8.8.8.8"
#   pxe             = "sb-custom"
#   next_server     = "192.168.137.1"
#   image_manager   = "windows_11"
#   driver          = "native"   # "native" | "ccboot"
#   cache_enabled   = false      # true hanya untuk driver ccboot
#   cache_size_mb   = 0          # 0 = auto 20% RAM; 32-8192; kelipatan 16
"#;
                if let Err(e) = fs::write("clients.toml", default_clients) {
                    crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string())
                } else {
                    crate::server_api::build_response(200, "OK", "text/plain", "Clients saved successfully (empty)")
                }
            } else {
                match toml::to_string(&clients_cfg) {
                    Ok(toml_str) => {
                        if let Err(e) = fs::write("clients.toml", &toml_str) {
                            crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string())
                        } else {
                            crate::server_api::build_response(200, "OK", "text/plain", "Clients saved successfully")
                        }
                    }
                    Err(e) => crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
                }
            }
        }
        Err(e) => crate::server_api::build_response(400, "Bad Request", "text/plain", &format!("Invalid JSON: {}", e)),
    }
}

pub fn get_clients() -> String {
    match fs::read_to_string("clients.toml") {
        Ok(content) => crate::server_api::build_response(200, "OK", "text/plain", &content),
        Err(e) => crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
    }
}

pub fn post_clients(body: &str) -> String {
    if let Err(e) = fs::write("clients.toml", body) {
        crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string())
    } else {
        crate::server_api::build_response(200, "OK", "text/plain", "Clients saved successfully")
    }
}

pub fn post_clients_autofix(config: &crate::config_manager::SharedConfig) -> String {
    let config_guard = config.read();
    if let Some(ref dhcp_cfg) = config_guard.dhcp {
        let dhcp_end = dhcp_cfg.end_ip.clone().unwrap_or_else(|| {
            let start_parts: Vec<&str> = dhcp_cfg.start_ip.split('.').collect();
            format!("{}.{}.{}.{}", start_parts[0], start_parts[1], start_parts[2], 200)
        });
        match crate::config::auto_fix_duplicate_ips("clients.toml", &dhcp_cfg.start_ip, &dhcp_end) {
            Ok(_) => crate::server_api::build_response(200, "OK", "text/plain", "Duplicate client IPs auto-fixed"),
            Err(e) => crate::server_api::build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
        }
    } else {
        crate::server_api::build_response(400, "Bad Request", "text/plain", "DHCP is not configured")
    }
}

pub use superclient_set::{post_superclient_set, post_superclient_discard};
pub use superclient_commit::post_superclient_commit;

mod superclient_set;
mod superclient_commit;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use crate::stats::ServerStats;

    #[test]
    fn test_reject_delete_online_client() {
        crate::config::test_support::with_clients_file(
            "[[client]]\nmac = \"00:0C:29:9B:72:2A\"\nip = \"192.168.180.250\"\nhostname = \"test-online\"\n",
            || {
                let stats = Arc::new(ServerStats::new());
                // Simulasikan klien 192.168.180.250 sedang online
                stats.record_session_start("192.168.180.250");

                // Kirim request JSON tanpa menyertakan klien 192.168.180.250 (upaya menghapus)
                let body = r#"{"client": []}"#;
                let resp = post_clients_json(&stats, body);

                // Bersihkan sesi aktif mock
                stats.record_session_end("192.168.180.250");

                // Verifikasi bahwa response adalah HTTP 400 Bad Request dan memuat pesan error online
                assert!(resp.contains("400 Bad Request"), "Respon harus 400 Bad Request saat menghapus klien online, didapat: {}", resp);
                assert!(resp.contains("sedang ONLINE"), "Respon harus memuat informasi klien sedang online");
            },
        );
    }
}
