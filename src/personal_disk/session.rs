use super::manager::PersonalDiskSessionGuard;
use crate::backend::Backend;
use crate::config::{ClientConfig, Config, PersonalDiskConfig};
use std::collections::HashMap;

pub fn client_by_ip<'a>(clients: &'a HashMap<String, ClientConfig>, ip: &str) -> Option<&'a ClientConfig> {
    clients.values().find(|c| c.ip == ip)
}

pub fn should_attach_personal_disk(config: &Config, client: Option<&ClientConfig>, is_super: bool) -> bool {
    config.personal_disk.enabled
        && !is_super
        && client.map(|c| c.personal_disk_enabled).unwrap_or(false)
}

pub fn attach_personal_disk(
    cfg: &PersonalDiskConfig,
    client_id: &str,
    vendor: &str,
) -> Result<(std::sync::Arc<Backend>, PersonalDiskSessionGuard), String> {
    let manager = super::manager::global();
    let guard = manager.begin_session(client_id)?;
    let path = super::ensure_client_vhd(cfg, client_id, manager.mounter().as_ref())?;
    let backend = Backend::new_vhd(&path.to_string_lossy(), 512, vendor, "PersonalDisk", "1.00")
        .map_err(|e| e.to_string())?;
    Ok((std::sync::Arc::new(backend), guard))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_hanya_untuk_client_on_bukan_super() {
        let mut cfg = Config::default();
        let client = ClientConfig {
            mac: "A".into(), ip: "10.0.0.2".into(), hostname: None, gateway: None, dns: None, pxe: None,
            bootfile_uefi: None, bootfile_legacy: None, bootfile_ipxe: None, next_server: None,
            image_manager: None, driver: Default::default(), cache_enabled: false,
            cache_size_mb: 0, rename_boot: false, personal_disk_enabled: true,
        };
        assert!(!should_attach_personal_disk(&cfg, Some(&client), false));
        cfg.personal_disk.enabled = true;
        assert!(should_attach_personal_disk(&cfg, Some(&client), false));
        assert!(!should_attach_personal_disk(&cfg, Some(&client), true));
        let mut off = client.clone();
        off.personal_disk_enabled = false;
        assert!(!should_attach_personal_disk(&cfg, Some(&off), false));
    }
}
