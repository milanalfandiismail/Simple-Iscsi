use super::manager::PersonalDiskManager;
use super::rules::{client_config_id, folder_rel_path};
use super::template::{ensure_client_vhd, ensure_template};
use super::VhdMounter;
use crate::config::{ClientConfig, PersonalDiskConfig};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncClientStatus {
    Synced,
    SkippedOnline,
    Error,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncResult {
    pub client_id: String,
    pub status: SyncClientStatus,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SyncSnapshot {
    pub running: bool,
    pub results: Vec<SyncResult>,
}

pub fn spawn_sync(
    cfg: PersonalDiskConfig,
    clients: HashMap<String, ClientConfig>,
    manager: Arc<PersonalDiskManager>,
) -> Result<(), String> {
    manager.begin_sync()?;
    tokio::task::spawn_blocking(move || {
        let results = sync_all(&cfg, &clients, &manager);
        manager.finish_sync(results);
    });
    Ok(())
}

pub fn sync_all(
    cfg: &PersonalDiskConfig,
    clients: &HashMap<String, ClientConfig>,
    manager: &Arc<PersonalDiskManager>,
) -> Vec<SyncResult> {
    if !cfg.enabled {
        return Vec::new();
    }
    let mounter = manager.mounter();
    if !super::template_vhd_path(cfg).exists() {
        if let Err(e) = ensure_template(cfg, mounter.as_ref()) {
            let mut items: Vec<(String, ClientConfig)> = clients.values()
                .map(|c| (client_config_id(c), c.clone())).collect();
            items.sort_by(|a, b| a.0.cmp(&b.0));
            return items.into_iter().map(|(id, _)| SyncResult {
                client_id: id,
                status: SyncClientStatus::Error,
                message: Some(e.clone()),
            }).collect();
        }
    }
    let mut items: Vec<(String, ClientConfig)> = clients.values()
        .map(|c| (client_config_id(c), c.clone())).collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let mut results = Vec::new();
    for (client_id, _) in items {
        if manager.is_active(&client_id) {
            results.push(SyncResult {
                client_id,
                status: SyncClientStatus::SkippedOnline,
                message: Some("Client sedang aktif".into()),
            });
            continue;
        }
        results.push(sync_one(cfg, &client_id, manager, mounter.as_ref()));
    }
    results
}

fn sync_one(
    cfg: &PersonalDiskConfig,
    client_id: &str,
    manager: &Arc<PersonalDiskManager>,
    mounter: &dyn VhdMounter,
) -> SyncResult {
    let guard = match manager.mark_mounted(client_id) {
        Ok(g) => g,
        Err(e) => return SyncResult { client_id: client_id.into(), status: SyncClientStatus::Error, message: Some(e) },
    };
    let mut mount = std::env::temp_dir();
    mount.push(format!("pd_sync_mount_{}", uuid::Uuid::new_v4()));
    let result = (|| -> Result<(), String> {
        let path = ensure_client_vhd(cfg, client_id, mounter)?;
        mounter.attach(&path, &mount)?;
        let mut build = Ok(());
        for rule in &cfg.rules {
            match folder_rel_path(rule) {
                Ok(rel) => {
                    if let Err(e) = std::fs::create_dir_all(mount.join(rel)) {
                        build = Err(format!("gagal membuat folder {}: {}", rule.name, e));
                        break;
                    }
                }
                Err(e) => { build = Err(e); break; }
            }
        }
        let detach = mounter.detach(&path);
        let _ = std::fs::remove_dir_all(&mount);
        build.and(detach)
    })();
    drop(guard);
    match result {
        Ok(()) => SyncResult { client_id: client_id.into(), status: SyncClientStatus::Synced, message: None },
        Err(e) => SyncResult { client_id: client_id.into(), status: SyncClientStatus::Error, message: Some(e) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShaderCacheRule;
    use std::path::Path;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingMounter {
        attached: Mutex<Vec<PathBuf>>,
        detached: Mutex<Vec<PathBuf>>,
    }

    impl VhdMounter for RecordingMounter {
        fn attach(&self, vhd: &Path, mount: &Path) -> Result<(), String> {
            std::fs::create_dir_all(mount).map_err(|e| e.to_string())?;
            self.attached.lock().unwrap().push(vhd.to_path_buf());
            Ok(())
        }
        fn detach(&self, vhd: &Path) -> Result<(), String> {
            self.detached.lock().unwrap().push(vhd.to_path_buf());
            Ok(())
        }
        fn create_and_format(&self, vhd: &Path, _size: u64, mount: &Path) -> Result<(), String> {
            std::fs::write(vhd, b"tpl").map_err(|e| e.to_string())?;
            self.attach(vhd, mount)
        }
    }

    fn client(ip: &str, hostname: Option<&str>) -> ClientConfig {
        ClientConfig {
            mac: "AA".into(), ip: ip.into(), hostname: hostname.map(|s| s.to_string()),
            gateway: None, dns: None, pxe: None, bootfile_uefi: None, bootfile_legacy: None,
            bootfile_ipxe: None, next_server: None, image_manager: None, driver: Default::default(),
            cache_enabled: false, cache_size_mb: 0, rename_boot: false,
        }
    }

    #[test]
    fn sync_membuat_folder_rule_dan_skip_client_online() {
        let dir = std::env::temp_dir().join(format!("pd_sync_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("_template.vhd"), b"tpl").unwrap();
        let mut cfg = PersonalDiskConfig::default();
        cfg.enabled = true;
        cfg.dir = dir.to_string_lossy().to_string();
        cfg.rules = vec![ShaderCacheRule {
            name: "DX".into(),
            source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
            destination: "ShaderCache\\AMD\\DxCache".into(),
        }];
        let mut clients = HashMap::new();
        let mut c1 = client("10.10.10.24", Some("PC1"));
        c1.mac = "A".into();
        clients.insert("A".into(), c1);
        let mut c2 = client("10.10.10.25", Some("PC2"));
        c2.mac = "B".into();
        clients.insert("B".into(), c2);
        let fake = Arc::new(RecordingMounter::default());
        let manager = PersonalDiskManager::with_mounter(fake.clone());
        let _active = manager.begin_session("PC1").unwrap();
        let results = sync_all(&cfg, &clients, &manager);
        assert_eq!(results.len(), 2);
        assert!(results.iter().any(|r| r.client_id == "PC1" && r.status == SyncClientStatus::SkippedOnline));
        let synced = results.iter().find(|r| r.client_id == "PC2").unwrap();
        assert_eq!(synced.status, SyncClientStatus::Synced);
        assert_eq!(fake.attached.lock().unwrap().len(), 1);
        assert_eq!(fake.detached.lock().unwrap().len(), 1);
        assert!(dir.join("PC2.vhd").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
