use super::rules::{client_config_id, template_vhd_path};
use super::VhdMounter;
use crate::config::{ClientConfig, Config};
use crate::vhd::VhdBackend;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use super::child_meta::{child_meta_path, child_vhd_path, child_valid, desired_meta};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChildSyncStatus {
    Created,
    Rebuilt,
    Removed,
    Unchanged,
    SkippedActive,
    Error,
}

#[derive(Clone, Debug, Serialize)]
pub struct ChildSyncResult {
    pub image_key: String,
    pub status: ChildSyncStatus,
    pub child_path: Option<String>,
    pub message: Option<String>,
}

pub fn effective_image_key(config: &Config, client: &ClientConfig) -> Option<String> {
    if let Some(key) = client.image_manager.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        return Some(key.to_string());
    }
    let map = config.image_manager.as_ref()?;
    if map.len() == 1 {
        map.keys().next().cloned()
    } else {
        None
    }
}

pub fn enabled_clients_by_image(
    config: &Config,
    clients: &HashMap<String, ClientConfig>,
) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if !config.personal_disk.enabled {
        return out;
    }
    let mut items: Vec<(String, &ClientConfig)> = clients.values().map(|c| (client_config_id(c), c)).collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (id, client) in items {
        if !client.personal_disk_enabled {
            continue;
        }
        match effective_image_key(config, client) {
            Some(key) => out.entry(key).or_default().push(id),
            None => tracing::warn!("Personal Disk client {} tanpa image_manager yang jelas", id),
        }
    }
    out
}

pub fn should_use_personal_disk(enabled: bool, is_super: bool, client_enabled: bool) -> bool {
    enabled && !is_super && client_enabled
}

fn temp_mount(config: &Config, image_key: &str) -> PathBuf {
    let dir = &config.personal_disk.dir;
    let safe: String = image_key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    Path::new(dir).join(format!(".mount-{}-child-{}", safe, uuid::Uuid::new_v4()))
}

fn prepare_child(config: &Config, image_key: &str, child: &str, parent: &str, mounter: &dyn VhdMounter) -> Result<(), String> {
    if let Some(p) = Path::new(child).parent() { std::fs::create_dir_all(p).map_err(|e| e.to_string())?; }
    let _ = std::fs::remove_file(child);
    let _ = std::fs::remove_file(child_meta_path(child));
    VhdBackend::create_differencing_mountable(parent, child).map_err(|e| format!("gagal membuat Child Image {}: {}", child, e))?;
    let mount = temp_mount(config, image_key);
    let attach = mounter.attach(Path::new(child), &mount);
    if let Err(e) = attach {
        let _ = std::fs::remove_file(child);
        return Err(e);
    }
    let inject = super::inject::inject_junctions(&mount, &config.personal_disk);
    let detach = mounter.detach(Path::new(child));
    let _ = std::fs::remove_dir_all(&mount);
    if let Err(e) = inject.and(detach) {
        let _ = std::fs::remove_file(child);
        return Err(e);
    }
    let meta = desired_meta(config, image_key)?;
    let raw = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    std::fs::write(child_meta_path(child), raw).map_err(|e| e.to_string())?;
    Ok(())
}

fn sync_child_inner(config: &Config, image_key: &str, enabled_clients: &[String], mounter: &dyn VhdMounter, active_others: usize, force: bool) -> Result<ChildSyncResult, String> {
    let child = child_vhd_path(config, image_key);
    let child_path = Some(child.clone());
    let parent = crate::writeback_super::resolve_base_path(config, image_key);
    super::child_manager::with_mutation_lock(|| {
        if enabled_clients.is_empty() {
            if active_others > 0 && !force && Path::new(&child).exists() {
                return Ok(ChildSyncResult { image_key: image_key.into(), status: ChildSyncStatus::SkippedActive, child_path, message: Some("Child sedang aktif".into()) });
            }
            let existed = Path::new(&child).exists() || Path::new(&child_meta_path(&child)).exists();
            let _ = std::fs::remove_file(&child);
            let _ = std::fs::remove_file(child_meta_path(&child));
            return Ok(ChildSyncResult { image_key: image_key.into(), status: if existed { ChildSyncStatus::Removed } else { ChildSyncStatus::Unchanged }, child_path: if existed { child_path } else { None }, message: None });
        }
        if !force && child_valid(config, image_key, &child) {
            return Ok(ChildSyncResult { image_key: image_key.into(), status: ChildSyncStatus::Unchanged, child_path, message: None });
        }
        if active_others > 0 && !force {
            if Path::new(&child).exists() {
                return Ok(ChildSyncResult { image_key: image_key.into(), status: ChildSyncStatus::SkippedActive, child_path, message: Some("Child sedang aktif".into()) });
            }
            return Err("Child Image tidak ada saat sesi lain aktif".into());
        }
        if !Path::new(&parent).exists() {
            return Err(format!("Parent image tidak ditemukan: {}", parent));
        }
        let existed = Path::new(&child).exists();
        prepare_child(config, image_key, &child, &parent, mounter)?;
        Ok(ChildSyncResult {
            image_key: image_key.into(),
            status: if existed { ChildSyncStatus::Rebuilt } else { ChildSyncStatus::Created },
            child_path,
            message: None,
        })
    })
}

pub fn sync_child(config: &Config, image_key: &str, enabled_clients: &[String], mounter: &dyn VhdMounter, active_others: usize) -> Result<ChildSyncResult, String> {
    sync_child_inner(config, image_key, enabled_clients, mounter, active_others, false)
}

pub fn rebuild_child(config: &Config, image_key: &str, enabled_clients: &[String], mounter: &dyn VhdMounter) -> Result<ChildSyncResult, String> {
    sync_child_inner(config, image_key, enabled_clients, mounter, 0, true)
}

pub fn sync_children(config: &Config, clients: &HashMap<String, ClientConfig>, mounter: &dyn VhdMounter) -> Vec<ChildSyncResult> {
    let enabled = enabled_clients_by_image(config, clients);
    let mut keys: std::collections::BTreeSet<String> = enabled.keys().cloned().collect();
    if let Some(map) = &config.image_manager {
        for key in map.keys() {
            if Path::new(&child_vhd_path(config, key)).exists() {
                keys.insert(key.clone());
            }
        }
    }
    let mut out = Vec::new();
    for key in keys {
        let ids = enabled.get(&key).cloned().unwrap_or_default();
        let active = super::child_manager::active_count(&key);
        match sync_child(config, &key, &ids, mounter, active) {
            Ok(r) => out.push(r),
            Err(e) => out.push(ChildSyncResult { image_key: key, status: ChildSyncStatus::Error, child_path: None, message: Some(e) }),
        }
    }
    out
}

pub fn sync_child_for_boot(config: &Config, image_key: &str, clients: &HashMap<String, ClientConfig>, mounter: &dyn VhdMounter, active_others: usize) -> Result<String, String> {
    let enabled = enabled_clients_by_image(config, clients);
    let ids = enabled.get(image_key).cloned().unwrap_or_default();
    let res = sync_child(config, image_key, &ids, mounter, active_others)?;
    match res.status {
        ChildSyncStatus::Created | ChildSyncStatus::Rebuilt | ChildSyncStatus::Unchanged | ChildSyncStatus::SkippedActive => {
            res.child_path.filter(|p| Path::new(p).exists()).ok_or_else(|| "Child Image tidak tersedia".into())
        }
        ChildSyncStatus::Removed => Err("Personal Disk tidak aktif untuk image ini".into()),
        ChildSyncStatus::Error => Err("Gagal menyiapkan Child Image".into()),
    }
}
