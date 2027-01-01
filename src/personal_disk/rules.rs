use crate::config::{normalize_destination, ClientConfig, PersonalDiskConfig, ShaderCacheRule};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn folder_rel_path(rule: &ShaderCacheRule) -> Result<PathBuf, String> {
    let normalized = normalize_destination(&rule.destination)?;
    let mut path = PathBuf::new();
    for segment in normalized.split('\\') {
        path.push(segment);
    }
    Ok(path)
}

pub fn sanitize_client_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches(|c| c == '_' || c == '.');
    if trimmed.is_empty() {
        "client".into()
    } else {
        trimmed.to_string()
    }
}

pub fn client_config_id(client: &ClientConfig) -> String {
    if let Some(hostname) = client.hostname.as_deref() {
        let trimmed = hostname.trim();
        if !trimmed.is_empty() {
            return sanitize_client_id(trimmed);
        }
    }
    sanitize_client_id(&client.mac)
}

pub fn resolve_client_id(clients: &HashMap<String, ClientConfig>, ip: &str) -> Option<String> {
    let client = clients.values().find(|c| c.ip == ip)?;
    Some(client_config_id(client))
}

pub fn template_vhd_path(cfg: &PersonalDiskConfig) -> PathBuf {
    Path::new(&cfg.dir).join("_template.vhd")
}

pub fn client_vhd_path(cfg: &PersonalDiskConfig, client_id: &str) -> PathBuf {
    Path::new(&cfg.dir).join(format!("{}.vhd", sanitize_client_id(client_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(ip: &str, hostname: Option<&str>) -> ClientConfig {
        ClientConfig {
            mac: "AA".into(),
            ip: ip.into(),
            hostname: hostname.map(|s| s.to_string()),
            gateway: None,
            dns: None,
            pxe: None,
            bootfile_uefi: None,
            bootfile_legacy: None,
            bootfile_ipxe: None,
            next_server: None,
            image_manager: None,
            driver: Default::default(),
            cache_enabled: false,
            cache_size_mb: 0,
            rename_boot: false,
            personal_disk_enabled: false,
        }
    }

    #[test]
    fn destination_dinormalisasi_dan_ditolak_di_luar_root() {
        assert_eq!(normalize_destination(" shadercache/amd/dxcache ").unwrap(), "shadercache\\amd\\dxcache");
        assert!(normalize_destination("..\\Windows").is_err());
        assert!(normalize_destination("C:\\Temp").is_err());
        assert!(normalize_destination("ShaderCache\\\\AMD").is_err());
        assert!(folder_rel_path(&ShaderCacheRule { name: "A".into(), source_path: "%LOCALAPPDATA%\\A".into(), destination: "ShaderCache\\A".into() }).unwrap().ends_with("ShaderCache/A"));
    }

    #[test]
    fn client_id_dari_hostname_fallback_mac() {
        let mut map = HashMap::new();
        map.insert("AA".into(), client("10.10.10.24", Some("PC Lab 1")));
        assert_eq!(resolve_client_id(&map, "10.10.10.24").as_deref(), Some("PC_Lab_1"));
        assert_eq!(resolve_client_id(&map, "10.10.10.25"), None);
        let mut map2 = HashMap::new();
        let mut c2 = client("10.10.10.26", None);
        c2.mac = "AA:BB".into();
        map2.insert("AA:BB".into(), c2);
        assert_eq!(resolve_client_id(&map2, "10.10.10.26").as_deref(), Some("AA_BB"));
        let mut c = PersonalDiskConfig::default();
        c.dir = "D:/pd".into();
        assert_eq!(client_vhd_path(&c, "PC_Lab_1").to_string_lossy().replace('\\', "/"), "D:/pd/PC_Lab_1.vhd");
        assert_eq!(template_vhd_path(&c).to_string_lossy().replace('\\', "/"), "D:/pd/_template.vhd");
    }
}
