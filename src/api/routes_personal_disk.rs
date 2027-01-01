use serde_json::json;
use crate::config::normalize_destination;
use crate::config::{ClientConfig, Config};
use crate::config_manager::SharedConfig;
use crate::server_api::build_response;
use crate::personal_disk::manager::{self, PersonalDiskSnapshot};
use crate::personal_disk::sync::{spawn_sync, SyncSnapshot};
use crate::personal_disk::template_job::spawn_template;
use crate::personal_disk::{client_config_id, client_vhd_path, template_vhd_path};
use std::collections::HashMap;

mod picker;

fn json_response(status_code: u16, status_text: &str, payload: &serde_json::Value) -> String {
    build_response(status_code, status_text, "application/json", &payload.to_string())
}

pub fn build_list_json(
    cfg: &Config,
    clients: &HashMap<String, ClientConfig>,
    snapshot: &PersonalDiskSnapshot,
    sync: &SyncSnapshot,
) -> String {
    let rules: Vec<serde_json::Value> = cfg.personal_disk.rules.iter().map(|r| {
        let folder = normalize_destination(&r.destination).unwrap_or_else(|_| r.destination.clone());
        json!({ "name": r.name, "source_path": r.source_path, "destination": r.destination, "folder": folder })
    }).collect();
    let mut items: Vec<(String, ClientConfig)> = clients.values().map(|c| (client_config_id(c), c.clone())).collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let client_rows: Vec<serde_json::Value> = items.into_iter().map(|(client_id, c)| {
        let vhd = client_vhd_path(&cfg.personal_disk, &client_id);
        let vhd_exists = vhd.exists();
        let vhd_size = if vhd_exists { std::fs::metadata(&vhd).ok().map(|m| m.len()) } else { None };
        let active = snapshot.active.get(&client_id).copied().unwrap_or(0) > 0;
        let last = sync.results.iter().rev().find(|r| r.client_id == client_id).map(|r| r.status);
        let last_status = if !c.personal_disk_enabled {
            Some("nonaktif".to_string())
        } else if active {
            Some("active".to_string())
        } else {
            last.and_then(|s| serde_json::to_value(s).ok())
                .and_then(|v| v.as_str().map(|x| x.to_string()))
                .or_else(|| Some("not_synced".to_string()))
        };
        json!({
            "client_id": client_id,
            "hostname": c.hostname,
            "ip": c.ip,
            "vhd_exists": vhd_exists,
            "vhd_size_bytes": vhd_size,
            "personal_disk_enabled": c.personal_disk_enabled,
            "active": active,
            "last_status": last_status,
        })
    }).collect();
    json!({
        "enabled": cfg.personal_disk.enabled,
        "dir": cfg.personal_disk.dir,
        "client_drive_letter": cfg.personal_disk.client_drive_letter,
        "template_exists": template_vhd_path(&cfg.personal_disk).exists(),
        "rules": rules,
        "clients": client_rows,
        "sync": { "running": sync.running, "results": sync.results },
        "template": { "running": snapshot.template_running, "error": snapshot.template_error },
    }).to_string()
}

pub fn handle(method: &str, path: &str, body: &str, config: &SharedConfig) -> Option<String> {
    match (method, path) {
        ("GET", "/api/personal-disks") => {
            let cfg = config.read().clone();
            let clients = crate::config::load_clients("clients.toml").unwrap_or_default();
            let mgr = manager::global();
            let body = build_list_json(&cfg, &clients, &mgr.snapshot(), &mgr.sync_snapshot());
            Some(build_response(200, "OK", "application/json", &body))
        }
        ("POST", "/api/personal-disks/template") => {
            let pd = config.read().personal_disk.clone();
            if !pd.enabled {
                return Some(json_response(400, "Bad Request", &json!({"status":"error","message":"Personal Disk nonaktif"})));
            }
            let mgr = manager::global();
            let recreate = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v.get("recreate").and_then(|x| x.as_bool())).unwrap_or(false);
            let template = template_vhd_path(&pd);
            if mgr.snapshot().sync_running || mgr.template_running() {
                return Some(json_response(409, "Conflict", &json!({"status":"error","message":"Personal Disk sedang sibuk"})));
            }
            if template.exists() && !recreate {
                return Some(json_response(200, "OK", &json!({"status":"ok","created":false,"recreated":false})));
            }
            match spawn_template(pd, recreate, mgr) {
                Ok(()) => Some(json_response(202, "Accepted", &json!({"status":"ok","message":"Template sedang dibuat"}))),
                Err(e) => Some(json_response(409, "Conflict", &json!({"status":"error","message":e}))),
            }
        }
        ("POST", "/api/personal-disks/pick-dir") => Some(picker::handle_pick_dir(config)),
        ("POST", "/api/personal-disks/sync") => {
            let pd = config.read().personal_disk.clone();
            if !pd.enabled {
                return Some(json_response(400, "Bad Request", &json!({"status":"error","message":"Personal Disk nonaktif"})));
            }
            let clients = crate::config::load_clients("clients.toml").unwrap_or_default();
            match spawn_sync(pd, clients, manager::global()) {
                Ok(()) => Some(json_response(202, "Accepted", &json!({"status":"ok","message":"Sync dimulai"}))),
                Err(e) => Some(json_response(409, "Conflict", &json!({"status":"error","message":e}))),
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShaderCacheRule;

    fn client(ip: &str, hostname: Option<&str>) -> ClientConfig {
        ClientConfig {
            mac: "AA".into(), ip: ip.into(), hostname: hostname.map(|s| s.to_string()),
            gateway: None, dns: None, pxe: None, bootfile_uefi: None, bootfile_legacy: None,
            bootfile_ipxe: None, next_server: None, image_manager: None, driver: Default::default(),
            cache_enabled: false, cache_size_mb: 0, rename_boot: false,
            personal_disk_enabled: false,
        }
    }

    #[test]
    fn daftar_personal_disk_memuat_rule_dan_status() {
        let mut cfg = Config::default();
        cfg.personal_disk.enabled = true;
        cfg.personal_disk.dir = std::env::temp_dir().join(format!("pd_list_{}", uuid::Uuid::new_v4())).to_string_lossy().to_string();
        cfg.personal_disk.rules = vec![ShaderCacheRule {
            name: "DX".into(), source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
            destination: "ShaderCache\\AMD\\DxCache".into(),
        }];
        std::fs::create_dir_all(&cfg.personal_disk.dir).unwrap();
        let mut clients = HashMap::new();
        clients.insert("A".into(), client("10.10.10.24", Some("PC1")));
        let snapshot = PersonalDiskSnapshot::default();
        let sync = SyncSnapshot::default();
        let v: serde_json::Value = serde_json::from_str(&build_list_json(&cfg, &clients, &snapshot, &sync)).unwrap();
        assert_eq!(v["rules"][0]["destination"], "ShaderCache\\AMD\\DxCache");
        assert_eq!(v["clients"][0]["client_id"], "PC1");
        assert_eq!(v["clients"][0]["personal_disk_enabled"], false);
        assert_eq!(v["clients"][0]["last_status"], "nonaktif");
        let mut enabled = client("10.10.10.25", Some("PC2"));
        enabled.personal_disk_enabled = true;
        clients.insert("B".into(), enabled);
        let v: serde_json::Value = serde_json::from_str(&build_list_json(&cfg, &clients, &snapshot, &sync)).unwrap();
        let pc2 = v["clients"].as_array().unwrap().iter().find(|c| c["client_id"] == "PC2").unwrap();
        assert_eq!(pc2["last_status"], "not_synced");
        assert_eq!(v["template_exists"], false);
        assert_eq!(v["template"]["running"], false);
        let _ = std::fs::remove_dir_all(&cfg.personal_disk.dir);
    }
}
