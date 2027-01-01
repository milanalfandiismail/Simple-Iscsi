use super::*;

pub(super) async fn handle(
    method: &str,
    path: &str,
    query_params: &HashMap<&str, &str>,
    body: &str,
    config: &SharedConfig,
    stats: &Arc<ServerStats>,
    service_manager: &Arc<crate::service_manager::ServiceManager>,
) -> Option<String> {
    let resp = match (method, path) {
        ("GET", "/api/stats") => {
            let payload = crate::api::routes_stats::get_stats_payload(config, stats);
            build_response(200, "OK", "application/json", &payload.to_string())
        }

        ("GET", "/api/logs") => crate::api::routes_logs::get_logs(&query_params),

        ("GET", "/api/services/status") => {
            let status = service_manager.get_status();
            match serde_json::to_string(&status) {
                Ok(json_str) => build_response(200, "OK", "application/json", &json_str),
                Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
            }
        }

        ("GET", "/api/services/bind") => {
            build_response(200, "OK", "application/json", &json!(service_manager.get_bind_report()).to_string())
        }

        ("POST", "/api/services/restart") => {
            let service = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("service").and_then(|s| s.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| "all".to_string());
            
            let sm = service_manager.clone();
            let service_name = service.clone();
            match service.as_str() {
                "dhcp" => sm.restart_dhcp().await,
                "tftp" => sm.restart_tftp().await,
                "ccboot_cmd" => sm.restart_ccboot_cmd().await,
                "iscsi" => sm.restart_iscsi().await,
                _ => sm.restart_all().await,
            }
            let payload = json!({"status":"ok","service":service_name,"services":sm.get_status()});
            build_response(200, "OK", "application/json", &payload.to_string())
        }

        ("POST", "/api/services/stop") => {
            let service = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("service").and_then(|s| s.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| "all".to_string());
            
            let sm = service_manager.clone();
            let service_name = service.clone();
            match service.as_str() {
                "dhcp" => sm.stop_dhcp().await,
                "tftp" => sm.stop_tftp().await,
                "ccboot_cmd" => sm.stop_ccboot_cmd().await,
                "iscsi" => sm.stop_iscsi().await,
                _ => sm.stop_all().await,
            }
            let payload = json!({"status":"ok","service":service_name,"services":sm.get_status()});
            build_response(200, "OK", "application/json", &payload.to_string())
        }

        ("POST", "/api/services/start") => {
            let service = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("service").and_then(|s| s.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| "all".to_string());
            
            let sm = service_manager.clone();
            let service_name = service.clone();
            match service.as_str() {
                "dhcp" => sm.start_dhcp().await,
                "tftp" => sm.start_tftp().await,
                "ccboot_cmd" => sm.start_ccboot_cmd().await,
                "iscsi" => sm.start_iscsi().await,
                _ => sm.start_all().await,
            }
            let payload = json!({"status":"ok","service":service_name,"services":sm.get_status()});
            build_response(200, "OK", "application/json", &payload.to_string())
        }

        ("GET", "/api/dhcp/leases") => {
            let mut list = Vec::new();
            for entry in stats.dhcp_leases.iter() {
                list.push(json!({
                    "mac": entry.key(),
                    "ip": entry.value(),
                }));
            }
            build_response(200, "OK", "application/json", &json!(list).to_string())
        }
        _ => return None,
    };
    Some(resp)
}
