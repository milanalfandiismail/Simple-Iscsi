use super::*;
use crate::config::{PersonalDiskConfig, ShaderCacheRule};
use std::path::{Path, PathBuf};

fn temp_dir(prefix: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("{}_{}", prefix, uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn expand_dan_profil_user() {
    let mount = temp_dir("pd_expand");
    for u in ["Alice", "Bob", "Public", "Default"] {
        std::fs::create_dir_all(mount.join("Users").join(u)).unwrap();
    }
    assert_eq!(list_user_profiles(&mount), vec!["Alice".to_string(), "Bob".to_string()]);
    let p = expand_source_path(&mount, "%LOCALAPPDATA%\\AMD\\DxCache", Some("Alice")).unwrap();
    assert!(p.ends_with(Path::new("Users").join("Alice").join("AppData").join("Local").join("AMD").join("DxCache")));
    assert!(expand_source_path(&mount, "%LOCALAPPDATA%\\x", None).is_err());
    assert!(expand_source_path(&mount, "%LOCALAPPDATA%\\..\\..\\x", Some("Alice")).is_err());
    assert!(is_user_scoped_source("%LOCALAPPDATA%\\x"));
    assert!(!is_user_scoped_source("%PROGRAMDATA%\\x"));
    assert_eq!(junction_target("s", "ShaderCache/AMD/DxCache").unwrap(), "S:\\ShaderCache\\AMD\\DxCache");
    assert_eq!(junction_target("E", "ShaderCache/AMD/DxCache").unwrap(), "E:\\ShaderCache\\AMD\\DxCache");
    assert!(junction_target("C", "ShaderCache/AMD/DxCache").is_err());
    assert!(junction_target("A", "ShaderCache/AMD/DxCache").is_err());
    let _ = std::fs::remove_dir_all(&mount);
}

#[test]
fn inject_membuat_junction_dan_remove_aman() {
    let mount = temp_dir("pd_inject");
    for u in ["Alice", "Bob"] {
        std::fs::create_dir_all(mount.join("Users").join(u)).unwrap();
    }
    let mut cfg = PersonalDiskConfig::default();
    cfg.client_drive_letter = "E".into();
    cfg.rules = vec![
        ShaderCacheRule { name: "DX".into(), source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(), destination: "ShaderCache\\AMD\\DxCache".into() },
        ShaderCacheRule { name: "PD".into(), source_path: "%PROGRAMDATA%\\Vendor\\Cache".into(), destination: "ShaderCache\\Vendor".into() },
    ];
    let report = inject_junctions(&mount, &cfg).unwrap();
    assert_eq!(report.junctions, 3);
    let link = expand_source_path(&mount, "%LOCALAPPDATA%\\AMD\\DxCache", Some("Alice")).unwrap();
    let target = std::fs::read_link(&link).unwrap().to_string_lossy().to_string();
    assert!(target.contains("ShaderCache"), "target: {}", target);
    assert!(target.to_uppercase().starts_with("E:"), "target: {}", target);
    assert!(std::fs::symlink_metadata(mount.join("ProgramData").join("Vendor").join("Cache")).is_ok());

    let saved = temp_dir("pd_saved");
    let marker = saved.join("keep.txt");
    std::fs::write(&marker, b"keep").unwrap();
    let manual = mount.join("manual_link");
    crate::personal_disk::junction::create_junction(&manual, &saved.to_string_lossy()).unwrap();
    remove_path_no_follow(&manual).unwrap();
    assert!(marker.exists());
    remove_path_no_follow(&link).unwrap();
    let _ = std::fs::remove_dir_all(&mount);
    let _ = std::fs::remove_dir_all(&saved);
}
