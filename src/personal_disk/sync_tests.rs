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

struct FailAttachMounter;

impl VhdMounter for FailAttachMounter {
    fn attach(&self, _vhd: &Path, _mount: &Path) -> Result<(), String> {
        Err("mount gagal".into())
    }
    fn detach(&self, _vhd: &Path) -> Result<(), String> {
        Ok(())
    }
    fn create_and_format(&self, _vhd: &Path, _size: u64, _mount: &Path) -> Result<(), String> {
        Err("mount gagal".into())
    }
}

fn client(ip: &str, hostname: Option<&str>) -> ClientConfig {
    ClientConfig {
        mac: "AA".into(), ip: ip.into(), hostname: hostname.map(|s| s.to_string()),
        gateway: None, dns: None, pxe: None, bootfile_uefi: None, bootfile_legacy: None,
        bootfile_ipxe: None, next_server: None, image_manager: None, driver: Default::default(),
        cache_enabled: false, cache_size_mb: 0, rename_boot: false,
        personal_disk_enabled: false,
    }
}

fn temp_config() -> PersonalDiskConfig {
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
    cfg
}

#[test]
fn sync_membuat_folder_rule_dan_skip_client_online() {
    let cfg = temp_config();
    let mut clients = HashMap::new();
    let mut c1 = client("10.10.10.24", Some("PC1"));
    c1.mac = "A".into();
    c1.personal_disk_enabled = true;
    clients.insert("A".into(), c1);
    let mut c2 = client("10.10.10.25", Some("PC2"));
    c2.mac = "B".into();
    c2.personal_disk_enabled = true;
    clients.insert("B".into(), c2);
    let mut c3 = client("10.10.10.26", Some("PC3"));
    c3.mac = "C".into();
    clients.insert("C".into(), c3);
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
    assert!(std::path::Path::new(&cfg.dir).join("PC2.vhd").exists());
    assert!(!std::path::Path::new(&cfg.dir).join("PC3.vhd").exists());
    assert!(results.iter().all(|r| r.client_id != "PC3"));
    let _ = std::fs::remove_dir_all(&cfg.dir);
}

#[tokio::test]
async fn spawn_sync_menyelesaikan_dan_menghentikan_state() {
    let cfg = temp_config();
    let mut clients = HashMap::new();
    let mut c1 = client("10.10.10.24", Some("PC1"));
    c1.mac = "A".into();
    c1.personal_disk_enabled = true;
    clients.insert("A".into(), c1);
    let manager = PersonalDiskManager::with_mounter(Arc::new(RecordingMounter::default()));
    spawn_sync(cfg.clone(), clients.clone(), Arc::clone(&manager)).unwrap();
    for _ in 0..100 {
        if !manager.sync_snapshot().running {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let snap = manager.sync_snapshot();
    assert!(!snap.running);
    assert_eq!(snap.results.len(), 1);
    assert_eq!(snap.results[0].status, SyncClientStatus::Synced);

    let manager_err = PersonalDiskManager::with_mounter(Arc::new(FailAttachMounter));
    spawn_sync(cfg.clone(), clients, Arc::clone(&manager_err)).unwrap();
    for _ in 0..100 {
        if !manager_err.sync_snapshot().running {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let snap_err = manager_err.sync_snapshot();
    assert!(!snap_err.running);
    assert_eq!(snap_err.results[0].status, SyncClientStatus::Error);
    let _ = std::fs::remove_dir_all(&cfg.dir);
}
