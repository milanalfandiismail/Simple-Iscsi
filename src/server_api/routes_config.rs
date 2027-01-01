use super::*;

pub(super) fn parse_config_json(body: &str) -> Result<crate::config::Config, String> {
    serde_json::from_str::<crate::config::Config>(body).map_err(|e| e.to_string())
}

fn json_response(status_code: u16, status_text: &str, payload: &serde_json::Value) -> String {
    build_response(status_code, status_text, "application/json", &payload.to_string())
}

pub(super) async fn handle(
    method: &str,
    path: &str,
    query_params: &HashMap<&str, &str>,
    body: &str,
    config: &SharedConfig,
    service_manager: &Arc<crate::service_manager::ServiceManager>,
) -> Option<String> {
    let resp = match (method, path) {
        ("GET", "/api/config") => match fs::read_to_string("config.toml") {
            Ok(content) => build_response(200, "OK", "text/plain", &content),
            Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
        },

        ("POST", "/api/config") => {
            if let Err(e) = fs::write("config.toml", &body) {
                build_response(500, "Internal Server Error", "text/plain", &e.to_string())
            } else {
                match crate::config_manager::apply_config_file(
                    "config.toml",
                    "clients.toml",
                    config,
                    &service_manager.get_backends(),
                    service_manager,
                ).await {
                    Ok(_) => build_response(200, "OK", "text/plain", "Config saved successfully"),
                    Err(e) => build_response(500, "Internal Server Error", "text/plain", &e),
                }
            }
        }

        ("GET", "/api/config/json") => match crate::config::load_config("config.toml") {
            Ok(cfg) => match serde_json::to_string(&cfg) {
                Ok(json_str) => build_response(200, "OK", "application/json", &json_str),
                Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
            },
            Err(e) => build_response(500, "Internal Server Error", "text/plain", &e.to_string()),
        },

        ("POST", "/api/config/json") => {
            debug!("Menerima request config ({} bytes)", body.len());
            let cfg = match parse_config_json(&body) {
                Ok(cfg) => cfg,
                Err(e) => {
                    error!("Gagal parsing JSON body: {}", e);
                    return Some(json_response(
                        400,
                        "Bad Request",
                        &json!({"status":"error","message":format!("Invalid JSON: {}", e)}),
                    ));
                }
            };
            debug!(
                "Config valid: {} gamedisk, {} writeback dir, dhcp={}",
                cfg.gamedisk.len(),
                cfg.writeback.writeback_dirs.len(),
                cfg.dhcp.as_ref().map(|d| d.enabled).unwrap_or(false)
            );
            let mut cfg = cfg;
            if let Err(e) = crate::config::validate_config(&mut cfg) {
                return Some(json_response(400, "Bad Request", &json!({"status":"error","message":e.to_string()})));
            }
            let toml_str = match toml::to_string(&cfg) {
                Ok(s) => s,
                Err(e) => {
                    error!("Gagal serialisasi TOML: {}", e);
                    return Some(json_response(
                        500,
                        "Internal Server Error",
                        &json!({"status":"error","message":e.to_string()}),
                    ));
                }
            };
            if let Err(e) = fs::write("config.toml", &toml_str) {
                error!("Gagal menulis file config.toml: {}", e);
                return Some(json_response(
                    500,
                    "Internal Server Error",
                    &json!({"status":"error","message":e.to_string()}),
                ));
            }
            match crate::config_manager::apply_config_file(
                "config.toml",
                "clients.toml",
                config,
                &service_manager.get_backends(),
                service_manager,
            ).await {
                Ok(_) => json_response(
                    200,
                    "OK",
                    &json!({
                        "status":"ok",
                        "message":"Konfigurasi tersimpan",
                        "services": service_manager.get_status()
                    }),
                ),
                Err(e) => {
                    error!("Gagal menerapkan konfigurasi: {}", e);
                    json_response(
                        500,
                        "Internal Server Error",
                        &json!({"status":"error","message":e}),
                    )
                }
            }
        }

        _ => return None,
    };
    Some(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_config_json_rejects_invalid() {
        assert!(parse_config_json("{not json").is_err());
    }
}
