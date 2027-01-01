use super::child::*;
use super::child_meta::{child_meta_path, child_vhd_path};
use super::VhdMounter;
use crate::config::{ClientConfig, Config, ShaderCacheRule};
use crate::vhd::VhdBackend;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

struct FakeMounter;
impl VhdMounter for FakeMounter {
    fn attach(&self, _vhd: &Path, mount: &Path) -> Result<(), String> {
        std::fs::create_dir_all(mount.join("Users").join("Alice").join("AppData").join("Local")).map_err(|e| e.to_string())
    }
    fn detach(&self, _vhd: &Path) -> Result<(), String> { Ok(()) }
    fn create_and_format(&self, _vhd: &Path, _size: u64, _mount: &Path) -> Result<(), String> { Ok(()) }
}

fn setup() -> (Config, HashMap<String, ClientConfig>, String, String) {
    let dir = std::env::temp_dir().join(format!("pd_child_{}", uuid::Uuid::new_v4()));
    let img = dir.join("img");
    let pd = dir.join("pd");
    std::fs::create_dir_all(&img).unwrap();
    std::fs::create_dir_all(&pd).unwrap();
    let parent = img.join("W11.vhd");
    VhdBackend::create_dynamic(parent.to_str().unwrap(), 4 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
    let mut cfg = Config::default();
    cfg.personal_disk.enabled = true;
    cfg.personal_disk.dir = pd.to_string_lossy().to_string();
    cfg.personal_disk.rules = vec![ShaderCacheRule {
        name: "DX".into(), source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(), destination: "ShaderCache\\AMD\\DxCache".into(),
    }];
    let mut map = HashMap::new();
    map.insert("w11".to_string(), parent.to_string_lossy().to_string());
    cfg.image_manager = Some(map);
    let client = ClientConfig {
        mac: "AA".into(), ip: "10.0.0.2".into(), hostname: None, gateway: None, dns: None, pxe: None,
        bootfile_uefi: None, bootfile_legacy: None, bootfile_ipxe: None, next_server: None,
        image_manager: Some("w11".into()), driver: Default::default(), cache_enabled: false,
        cache_size_mb: 0, rename_boot: false, personal_disk_enabled: true,
    };
    let mut clients = HashMap::new();
    clients.insert("PC1".to_string(), client);
    (cfg, clients, dir.to_string_lossy().to_string(), parent.to_string_lossy().to_string())
}

#[test]
fn sync_child_membuat_unchanged_dan_remove() {
    let (cfg, clients, dir, _) = setup();
    let m = FakeMounter;
    let res = sync_children(&cfg, &clients, &m);
    assert_eq!(res[0].status, ChildSyncStatus::Created);
    let child = child_vhd_path(&cfg, "w11");
    assert!(Path::new(&child).exists());
    assert!(Path::new(&child_meta_path(&child)).exists());
    let again = sync_child(&cfg, "w11", &["PC1".into()], &m, 0).unwrap();
    assert_eq!(again.status, ChildSyncStatus::Unchanged);
    let removed = sync_child(&cfg, "w11", &[], &m, 0).unwrap();
    assert_eq!(removed.status, ChildSyncStatus::Removed);
    assert!(!Path::new(&child).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn active_others_menunda_rebuild_dan_force_tetap_rebuild() {
    let (mut cfg, _clients, dir, _) = setup();
    let m = FakeMounter;
    sync_child(&cfg, "w11", &["PC1".into()], &m, 0).unwrap();
    cfg.personal_disk.rules[0].destination = "ShaderCache\\AMD\\New".into();
    let skipped = sync_child(&cfg, "w11", &["PC1".into()], &m, 1).unwrap();
    assert_eq!(skipped.status, ChildSyncStatus::SkippedActive);
    let forced = rebuild_child(&cfg, "w11", &["PC1".into()], &m).unwrap();
    assert_eq!(forced.status, ChildSyncStatus::Rebuilt);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn effective_key_dan_flag_personal_disk() {
    let (cfg, clients, dir, _) = setup();
    let client = clients.get("PC1").unwrap();
    assert_eq!(effective_image_key(&cfg, client).as_deref(), Some("w11"));
    assert!(should_use_personal_disk(true, false, true));
    assert!(!should_use_personal_disk(true, true, true));
    assert!(!should_use_personal_disk(true, false, false));
    let mut c = client.clone();
    c.image_manager = Some("x".into());
    assert_eq!(effective_image_key(&cfg, &c).as_deref(), Some("x"));
    let _ = std::fs::remove_dir_all(&dir);
}
