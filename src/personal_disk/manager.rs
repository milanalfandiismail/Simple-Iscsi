use super::mount::{NativeMounter, VhdMounter};
use super::sync::{SyncResult, SyncSnapshot};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use parking_lot::Mutex;

pub struct PersonalDiskManager {
    mounter: Arc<dyn VhdMounter>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    active: HashMap<String, u32>,
    mounted: HashSet<String>,
    sync_running: bool,
    template_running: bool,
    template_error: Option<String>,
    sync_results: Vec<SyncResult>,
}

#[derive(Clone, Default)]
pub struct PersonalDiskSnapshot {
    pub active: HashMap<String, u32>,
    pub mounted: HashSet<String>,
    pub sync_running: bool,
    pub template_running: bool,
    pub template_error: Option<String>,
}

pub struct PersonalDiskSessionGuard {
    manager: Arc<PersonalDiskManager>,
    client_id: String,
}

pub struct PersonalDiskMountGuard {
    manager: Arc<PersonalDiskManager>,
    client_id: String,
}

impl std::fmt::Debug for PersonalDiskSessionGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersonalDiskSessionGuard").field("client_id", &self.client_id).finish()
    }
}

impl std::fmt::Debug for PersonalDiskMountGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersonalDiskMountGuard").field("client_id", &self.client_id).finish()
    }
}

impl Drop for PersonalDiskSessionGuard {
    fn drop(&mut self) {
        let mut st = self.manager.state.lock();
        if let Some(count) = st.active.get_mut(&self.client_id) {
            if *count > 1 {
                *count -= 1;
            } else {
                st.active.remove(&self.client_id);
            }
        }
    }
}

impl Drop for PersonalDiskMountGuard {
    fn drop(&mut self) {
        self.manager.state.lock().mounted.remove(&self.client_id);
    }
}

impl PersonalDiskManager {
    pub fn with_mounter(mounter: Arc<dyn VhdMounter>) -> Arc<Self> {
        Arc::new(Self { mounter, state: Mutex::new(State::default()) })
    }

    pub fn mounter(&self) -> Arc<dyn VhdMounter> {
        Arc::clone(&self.mounter)
    }

    pub fn begin_session(self: &Arc<Self>, client_id: &str) -> Result<PersonalDiskSessionGuard, String> {
        let mut st = self.state.lock();
        if st.mounted.contains(client_id) {
            return Err("Personal Disk client sedang disinkronkan".into());
        }
        if st.active.get(client_id).copied().unwrap_or(0) > 0 {
            return Err("Personal Disk client sedang aktif".into());
        }
        *st.active.entry(client_id.to_string()).or_insert(0) += 1;
        drop(st);
        Ok(PersonalDiskSessionGuard { manager: Arc::clone(self), client_id: client_id.to_string() })
    }

    pub fn mark_mounted(self: &Arc<Self>, client_id: &str) -> Result<PersonalDiskMountGuard, String> {
        let mut st = self.state.lock();
        if st.mounted.contains(client_id) {
            return Err("Personal Disk client sudah dimount".into());
        }
        st.mounted.insert(client_id.to_string());
        drop(st);
        Ok(PersonalDiskMountGuard { manager: Arc::clone(self), client_id: client_id.to_string() })
    }

    pub(crate) fn is_active(&self, client_id: &str) -> bool {
        self.state.lock().active.get(client_id).copied().unwrap_or(0) > 0
    }

    pub fn snapshot(&self) -> PersonalDiskSnapshot {
        let st = self.state.lock();
        PersonalDiskSnapshot { active: st.active.clone(), mounted: st.mounted.clone(), sync_running: st.sync_running, template_running: st.template_running, template_error: st.template_error.clone() }
    }

    pub fn sync_snapshot(&self) -> SyncSnapshot {
        let st = self.state.lock();
        SyncSnapshot { running: st.sync_running, results: st.sync_results.clone() }
    }

    pub fn begin_template(&self) -> Result<(), String> {
        let mut st = self.state.lock();
        if st.template_running {
            return Err("Template Personal Disk sedang dibuat".into());
        }
        if st.sync_running {
            return Err("Sync Personal Disk sedang berjalan".into());
        }
        st.template_running = true;
        st.template_error = None;
        Ok(())
    }

    pub fn finish_template(&self, result: Result<bool, String>) {
        let mut st = self.state.lock();
        st.template_running = false;
        st.template_error = result.err();
    }

    pub fn template_running(&self) -> bool {
        self.state.lock().template_running
    }

    pub fn begin_sync(&self) -> Result<(), String> {
        let mut st = self.state.lock();
        if st.sync_running || st.template_running {
            return Err("Personal Disk sedang sibuk".into());
        }
        st.sync_running = true;
        Ok(())
    }

    pub fn finish_sync(&self, results: Vec<SyncResult>) {
        let mut st = self.state.lock();
        st.sync_running = false;
        st.sync_results = results;
    }
}

pub fn global() -> Arc<PersonalDiskManager> {
    static GLOBAL: OnceLock<Arc<PersonalDiskManager>> = OnceLock::new();
    Arc::clone(GLOBAL.get_or_init(|| PersonalDiskManager::with_mounter(Arc::new(NativeMounter::new()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    struct DummyMounter;
    impl VhdMounter for DummyMounter {
        fn attach(&self, _vhd: &Path, _mount: &Path) -> Result<(), String> { unimplemented!() }
        fn detach(&self, _vhd: &Path) -> Result<(), String> { unimplemented!() }
        fn create_and_format(&self, _vhd: &Path, _size: u64, _mount: &Path) -> Result<(), String> { unimplemented!() }
    }

    #[test]
    fn session_diblokir_saat_disk_sedang_dimount_dan_guard_drop_melepas() {
        let m = PersonalDiskManager::with_mounter(Arc::new(DummyMounter));
        let g = m.begin_session("pc1").unwrap();
        assert!(m.begin_session("pc1").unwrap_err().contains("sedang"));
        {
            let _m = m.mark_mounted("pc1").unwrap();
            assert!(m.begin_session("pc1").is_err());
        }
        drop(g);
        assert!(m.mark_mounted("pc1").is_ok());
    }
    #[test]
    fn template_state_dan_error() {
        let m = PersonalDiskManager::with_mounter(Arc::new(DummyMounter));
        assert!(m.begin_template().is_ok());
        assert!(m.template_running());
        assert!(m.begin_template().is_err());
        assert!(m.begin_sync().is_err());
        m.finish_template(Ok(true));
        assert!(!m.template_running());
        assert!(m.snapshot().template_error.is_none());
        assert!(m.begin_template().is_ok());
        m.finish_template(Err("gagal".into()));
        assert_eq!(m.snapshot().template_error.as_deref(), Some("gagal"));
    }
}
