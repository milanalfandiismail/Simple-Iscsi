use super::*;

#[test]
fn personal_disk_default_aman_untuk_config_lama() {
    let c = PersonalDiskConfig::default();
    assert!(!c.enabled);
    assert_eq!(c.dir, "personal_disks");
    assert_eq!(c.size_gb, 20);
    assert_eq!(c.client_drive_letter, "S");
    assert_eq!(c.lun, 1);
    assert!(validate_personal_disk(&c).is_ok());
}

#[test]
fn config_lama_tanpa_personal_disk_tetap_valid() {
    let toml = r#"
        gamedisk = []
        [server]
        address = "0.0.0.0"
        port = 3260
        [gamedisk_target]
        target_iqn = "iqn.gamedisks"
        discovery = true
        [writeback]
        writeback_dirs = []
    "#;
    let cfg: Config = toml::from_str(toml).unwrap();
    assert!(!cfg.personal_disk.enabled);
    assert!(validate_personal_disk(&cfg.personal_disk).is_ok());
}

#[test]
fn personal_disk_menolak_rule_berbahaya_dan_duplikat() {
    let mut c = PersonalDiskConfig::default();
    c.enabled = true;
    c.rules.push(ShaderCacheRule {
        name: "AMD".into(),
        source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
        destination: "ShaderCache\\AMD\\DxCache".into(),
    });
    assert!(validate_personal_disk(&c).is_ok());
    c.rules.push(ShaderCacheRule {
        name: "Dup".into(),
        source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
        destination: "shadercache/amd/dxcache".into(),
    });
    assert!(validate_personal_disk(&c).is_err());
    c.rules.pop();
    c.rules[0].destination = "..\\Windows".into();
    assert!(validate_personal_disk(&c).is_err());
    c.rules[0].destination = "ShaderCache\\AMD".into();
    c.rules[0].source_path = "%UNKNOWN_VAR%\\x".into();
    assert!(validate_personal_disk(&c).is_err());
    c.rules[0].source_path = "%LOCALAPPDATA%\\x".into();
    c.client_drive_letter = "C".into();
    assert!(validate_personal_disk(&c).is_err());
    c.client_drive_letter = "S".into();
    c.lun = 0;
    assert!(validate_personal_disk(&c).is_err());
}

#[test]
fn personal_disk_huruf_d_z_valid_dan_invalid_ditolak() {
    let mut c = PersonalDiskConfig::default();
    for letter in ["D", "E", "F", "G", "H", "S", "Z"] {
        c.client_drive_letter = letter.into();
        assert!(validate_personal_disk(&c).is_ok(), "huruf {} harus valid", letter);
    }
    for letter in ["A", "B", "C", "s", "SS", ""] {
        c.client_drive_letter = letter.into();
        assert!(validate_personal_disk(&c).is_err(), "huruf {} harus ditolak", letter);
    }
}

#[test]
fn personal_disk_bentrok_huruf_gamedisk_ditolak_saat_enabled() {
    let mut cfg = Config::default();
    cfg.personal_disk.enabled = true;
    cfg.personal_disk.client_drive_letter = "D".into();
    cfg.gamedisk.push(GamediskConfig {
        physical_disk: "\\\\.\\PhysicalDrive99".into(),
        volume: None,
        block_size: 4096,
        vendor_id: "RUSTISCS".into(),
        product_id: "GameDisk".into(),
        product_revision: "1.00".into(),
        serial: None,
        client_drive_letter: Some("D".into()),
    });
    let path = std::env::temp_dir().join(format!("pd_collision_{}.toml", uuid::Uuid::new_v4()));
    std::fs::write(&path, toml::to_string(&cfg).unwrap()).unwrap();
    assert!(load_config(path.to_str().unwrap()).is_err());
    cfg.personal_disk.enabled = false;
    std::fs::write(&path, toml::to_string(&cfg).unwrap()).unwrap();
    assert!(load_config(path.to_str().unwrap()).is_ok());
    let _ = std::fs::remove_file(path);
}


#[test]
fn personal_disk_enabled_default_false_dan_terbaca_dari_json() {
    let tanpa: ClientConfig = serde_json::from_str(r#"{"mac":"AA","ip":"10.0.0.2"}"#).unwrap();
    assert!(!tanpa.personal_disk_enabled);
    let dengan: ClientConfig = serde_json::from_str(r#"{"mac":"AA","ip":"10.0.0.2","personal_disk_enabled":true}"#).unwrap();
    assert!(dengan.personal_disk_enabled);
}
