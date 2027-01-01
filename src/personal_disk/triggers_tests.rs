use super::*;
use crate::config::ShaderCacheRule;
use crate::vhd::VhdBackend;
use std::path::Path;

struct FakeMounter;
impl VhdMounter for FakeMounter {
    fn attach(&self, _vhd: &Path, mount: &Path) -> Result<(), String> {
        std::fs::create_dir_all(mount.join("Users").join("Alice").join("AppData").join("Local")).map_err(|e| e.to_string())
    }
    fn detach(&self, _vhd: &Path) -> Result<(), String> { Ok(()) }
    fn create_and_format(&self, _vhd: &Path, _size: u64, _mount: &Path) -> Result<(), String> { Ok(()) }
}

fn rule(name: &str) -> ShaderCacheRule {
    ShaderCacheRule { name: name.into(), source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(), destination: "ShaderCache\\AMD\\DxCache".into() }
}

fn client(key: &str, enabled: bool) -> ClientConfig {
    ClientConfig {
        mac: "AA".into(), ip: "10.0.0.2".into(), hostname: None, gateway: None, dns: None,
        pxe: None, bootfile_uefi: None, bootfile_legacy: None, bootfile_ipxe: None,
        next_server: None, image_manager: Some(key.into()), driver: Default::default(),
        cache_enabled: false, cache_size_mb: 0, rename_boot: false, personal_disk_enabled: enabled,
    }
}

fn setup(key: &str, tag: &str) -> (Config, HashMap<String, ClientConfig>) {
    let dir = std::env::temp_dir().join(format!("pd_trigger_{}_{}", tag, uuid::Uuid::new_v4()));
    let img = dir.join("img");
    std::fs::create_dir_all(&img).unwrap();
    let parent = img.join("W11.vhd");
    VhdBackend::create_dynamic(parent.to_str().unwrap(), 4 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
    let mut cfg = Config::default();
    cfg.personal_disk.enabled = true;
    cfg.personal_disk.dir = dir.join("pd").to_string_lossy().to_string();
    cfg.personal_disk.rules = vec![rule("A")];
    cfg.image_manager = Some(HashMap::from([(key.into(), parent.to_string_lossy().to_string())]));
    (cfg, HashMap::from([("PC1".to_string(), client(key, true))]))
}

#[test]
fn perubahan_yang_mempengaruhi_child() {
    let base = PersonalDiskConfig { enabled: true, rules: vec![rule("A")], ..Default::default() };
    assert!(!personal_disk_affects_children(&base, &base.clone()));
    let mut other = base.clone();
    other.size_gb += 1;
    other.lun += 1;
    assert!(!personal_disk_affects_children(&base, &other));
    other = base.clone(); other.rules.push(rule("B"));
    assert!(personal_disk_affects_children(&base, &other));
    other = base.clone(); other.client_drive_letter = "T".into();
    assert!(personal_disk_affects_children(&base, &other));
    other = base.clone(); other.enabled = false;
    assert!(personal_disk_affects_children(&base, &other));
}

#[test]
fn image_key_for_base_path_case_dan_slash() {
    let mut cfg = Config::default();
    cfg.image_manager = Some(HashMap::from([("W11".to_string(), "C:/Images/W11.vhd".to_string())]));
    assert_eq!(image_key_for_base_path(&cfg, "c:\\images\\w11.vhd"), Some("W11".to_string()));
    assert_eq!(image_key_for_base_path(&cfg, "C:/other.vhd"), None);
}

#[test]
fn rebuild_saat_child_aktif_tetap_mengganti_file() {
    let (cfg, clients) = setup("w11act", "active");
    let kept: Vec<ClientConfig> = clients.values().cloned().collect();
    sync_after_clients_save(&cfg, &kept, &FakeMounter).unwrap();
    let guard = crate::personal_disk::child_manager::begin_child_session("w11act");
    assert_eq!(active_child_sessions("w11act"), 1);
    let results = rebuild_after_parent_change(&cfg, "w11act", &clients, &FakeMounter);
    assert_eq!(results.len(), 1);
    assert!(matches!(results[0].status, ChildSyncStatus::Rebuilt));
    drop(guard);
    let base = Path::new(&cfg.personal_disk.dir).parent().unwrap();
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn sync_config_change_membuat_ulang_child_saat_rule_berubah() {
    let (cfg, clients) = setup("w11cfg", "cfg");
    let mut c = clients.get("PC1").cloned().unwrap();
    sync_after_clients_save(&cfg, &[c.clone()], &FakeMounter).unwrap();
    let old = cfg.personal_disk.clone();
    let mut changed = cfg.clone();
    changed.personal_disk.rules = vec![rule("B")];
    let second = sync_after_config_change(&old, &changed, &clients, &FakeMounter);
    assert_eq!(second.len(), 1);
    assert!(matches!(second[0].status, ChildSyncStatus::Rebuilt | ChildSyncStatus::Created));
    c.personal_disk_enabled = false;
    let res = sync_after_clients_save(&changed, &[c], &FakeMounter).unwrap();
    assert!(res.iter().all(|r| r.status == ChildSyncStatus::Removed));
    let base = Path::new(&changed.personal_disk.dir).parent().unwrap();
    let _ = std::fs::remove_dir_all(base);
}
