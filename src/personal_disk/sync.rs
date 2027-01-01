use super::manager::PersonalDiskManager;
use super::rules::client_config_id;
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

struct SyncFinishGuard {
    manager: Arc<PersonalDiskManager>,
    finished: bool,
}

impl Drop for SyncFinishGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.manager.finish_sync(vec![SyncResult {
                client_id: "sync".into(),
                status: SyncClientStatus::Error,
                message: Some("Sync terhenti tidak terduga".into()),
            }]);
        }
    }
}

pub fn spawn_sync(
    cfg: PersonalDiskConfig,
    clients: HashMap<String, ClientConfig>,
    manager: Arc<PersonalDiskManager>,
) -> Result<(), String> {
    manager.begin_sync()?;
    let mgr = Arc::clone(&manager);
    tokio::task::spawn_blocking(move || {
        let mut guard = SyncFinishGuard { manager: Arc::clone(&mgr), finished: false };
        let results = match super::refresh::refresh_template(&cfg, mgr.mounter().as_ref()) {
            Ok(()) => sync_all(&cfg, &clients, &mgr),
            Err(e) => error_results(&cfg, &clients, &e),
        };
        mgr.finish_sync(results);
        guard.finished = true;
    });
    Ok(())
}

fn enabled_items(
    cfg: &PersonalDiskConfig,
    clients: &HashMap<String, ClientConfig>,
) -> Vec<(String, ClientConfig)> {
    if !cfg.enabled {
        return Vec::new();
    }
    let mut items: Vec<(String, ClientConfig)> = clients.values()
        .filter(|c| c.personal_disk_enabled)
        .map(|c| (client_config_id(c), c.clone())).collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

fn error_results(
    cfg: &PersonalDiskConfig,
    clients: &HashMap<String, ClientConfig>,
    message: &str,
) -> Vec<SyncResult> {
    enabled_items(cfg, clients).into_iter().map(|(client_id, _)| SyncResult {
        client_id,
        status: SyncClientStatus::Error,
        message: Some(message.to_string()),
    }).collect()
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
            return error_results(cfg, clients, &e);
        }
    }
    let mut results = Vec::new();
    for (client_id, _) in enabled_items(cfg, clients) {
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
        let build = super::refresh::write_to_mount(cfg, &mount);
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
#[path = "sync_tests.rs"]
mod tests;
