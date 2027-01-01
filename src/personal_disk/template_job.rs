use super::manager::PersonalDiskManager;
use super::template::ensure_template;
use super::template_vhd_path;
use crate::config::PersonalDiskConfig;
use std::sync::Arc;

struct FinishGuard {
    manager: Arc<PersonalDiskManager>,
    finished: bool,
}

impl Drop for FinishGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.manager.finish_template(Err("Pembuatan template terhenti".into()));
        }
    }
}

pub fn spawn_template(cfg: PersonalDiskConfig, recreate: bool, manager: Arc<PersonalDiskManager>) -> Result<(), String> {
    manager.begin_template()?;
    let mgr = Arc::clone(&manager);
    tokio::task::spawn_blocking(move || {
        let mut guard = FinishGuard { manager: Arc::clone(&mgr), finished: false };
        let result = (|| {
            let template = template_vhd_path(&cfg);
            if recreate && template.exists() {
                std::fs::remove_file(&template).map_err(|e| format!("gagal menghapus template lama: {}", e))?;
            }
            ensure_template(&cfg, mgr.mounter().as_ref())
        })();
        mgr.finish_template(result);
        guard.finished = true;
    });
    Ok(())
}
