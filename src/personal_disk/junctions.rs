use crate::config::{normalize_destination, PersonalDiskConfig};
use serde_json::json;
use std::path::Path;

pub const RULES_FILE: &str = "_shadercache_rules.json";

pub fn rules_json(cfg: &PersonalDiskConfig) -> String {
    let rules: Vec<serde_json::Value> = cfg
        .rules
        .iter()
        .filter(|rule| !rule.source_path.trim().is_empty())
        .filter_map(|rule| {
            let folder = normalize_destination(&rule.destination).ok()?;
            Some(json!({
                "name": rule.name,
                "source_path": rule.source_path,
                "folder": folder,
            }))
        })
        .collect();
    serde_json::to_string_pretty(&json!({ "version": 1, "rules": rules }))
        .unwrap_or_else(|_| "{\"version\":1,\"rules\":[]}".to_string())
}

pub fn write_rules_file(cfg: &PersonalDiskConfig, mount: &Path) -> Result<(), String> {
    let path = mount.join(RULES_FILE);
    std::fs::write(&path, rules_json(cfg))
        .map_err(|e| format!("gagal menulis {}: {}", RULES_FILE, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShaderCacheRule;

    #[test]
    fn rules_json_memuat_folder_normal_dan_menolak_dest_berbahaya() {
        let mut cfg = PersonalDiskConfig::default();
        cfg.rules = vec![
            ShaderCacheRule {
                name: "AMD".into(),
                source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
                destination: "ShaderCache/AMD/DxCache".into(),
            },
            ShaderCacheRule {
                name: "Bad".into(),
                source_path: "%LOCALAPPDATA%\\Bad".into(),
                destination: "..\\Windows".into(),
            },
        ];
        let value: serde_json::Value = serde_json::from_str(&rules_json(&cfg)).unwrap();
        assert_eq!(value["rules"].as_array().unwrap().len(), 1);
        assert_eq!(value["rules"][0]["folder"], "ShaderCache\\AMD\\DxCache");
        let dir = std::env::temp_dir().join(format!("pd_rules_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        write_rules_file(&cfg, &dir).unwrap();
        assert!(dir.join(RULES_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
