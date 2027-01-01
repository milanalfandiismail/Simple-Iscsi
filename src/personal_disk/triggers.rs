use super::child::{self, ChildSyncResult, ChildSyncStatus};
use super::mount::VhdMounter;
use super::client_config_id;
use crate::config::{ClientConfig, Config, PersonalDiskConfig};
use std::collections::HashMap;

pub fn personal_disk_affects_children(old: &PersonalDiskConfig, new: &PersonalDiskConfig) -> bool {
    old.enabled != new.enabled
        || old.dir != new.dir
        || old.client_drive_letter != new.client_drive_letter
        || old.rules != new.rules
}

pub fn sync_after_clients_save(
    config: &Config,
    clients: &[ClientConfig],
    mounter: &dyn VhdMounter,
) -> Result<Vec<ChildSyncResult>, String> {
    let map: HashMap<String, ClientConfig> = clients.iter()
        .map(|c| (client_config_id(c), c.clone()))
        .collect();
    let results = child::sync_children(config, &map, mounter);
    if results.iter().any(|r| matches!(r.status, ChildSyncStatus::Error)) {
        let msg = results.iter()
            .filter_map(|r| if matches!(r.status, ChildSyncStatus::Error) { r.message.clone() } else { None })
            .collect::<Vec<_>>().join("; ");
        return Err(msg);
    }
    Ok(results)
}

pub fn sync_after_config_change(
    old: &PersonalDiskConfig,
    config: &Config,
    clients: &HashMap<String, ClientConfig>,
    mounter: &dyn VhdMounter,
) -> Vec<ChildSyncResult> {
    if !personal_disk_affects_children(old, &config.personal_disk) {
        return Vec::new();
    }
    child::sync_children(config, clients, mounter)
}

#[cfg(test)]
#[path = "triggers_tests.rs"]
mod tests;

pub fn active_child_sessions(image_key: &str) -> usize {
    super::child_manager::active_count(image_key)
}

pub fn rebuild_after_parent_change(
    config: &Config,
    image_key: &str,
    clients: &HashMap<String, ClientConfig>,
    mounter: &dyn VhdMounter,
) -> Vec<ChildSyncResult> {
    let enabled = child::enabled_clients_by_image(config, clients)
        .remove(image_key)
        .unwrap_or_default();
    match child::rebuild_child(config, image_key, &enabled, mounter) {
        Ok(result) => vec![result],
        Err(e) => vec![ChildSyncResult {
            image_key: image_key.into(),
            status: ChildSyncStatus::Error,
            child_path: None,
            message: Some(e),
        }],
    }
}

fn normalize_path(path: &str) -> String {
    path.trim().replace('/', "\\").to_ascii_lowercase()
}

pub fn image_key_for_base_path(config: &Config, base_path: &str) -> Option<String> {
    let target = normalize_path(base_path);
    let map = config.image_manager.as_ref()?;
    map.iter().find_map(|(key, raw)| {
        let resolved = crate::writeback_super::resolve_base_path(config, key);
        if normalize_path(raw) == target || normalize_path(&resolved) == target {
            Some(key.clone())
        } else {
            None
        }
    })
}
