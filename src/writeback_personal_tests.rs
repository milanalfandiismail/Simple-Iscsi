use super::*;
use crate::config::{Config, WindowsConfig};
use std::path::Path;

fn windows(dir: &Path) -> WindowsConfig {
    WindowsConfig {
        target_iqn_prefix: "iqn.win:".into(), vhd_dir: dir.to_string_lossy().to_string(), block_size: 512,
        vendor_id: "NATIVE".into(), product_id: "NativeDisk".into(), product_revision: "1.00".into(),
        discovery: false, super_client_ip: "".into(), super_client_action: "".into(), client_cache_enabled: false,
    }
}

#[test]
fn overlay_baca_tulis_tidak_mengubah_child_dan_parent() {
    let dir = std::env::temp_dir().join(format!("pd_overlay_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let parent = dir.join("parent.vhd");
    let child = dir.join("child.vhd");
    let wb = dir.join("wb.vhd");
    VhdBackend::create_dynamic(parent.to_str().unwrap(), 4 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
    {
        let b = Backend::new_vhd(parent.to_str().unwrap(), 512, "N", "N", "1").unwrap();
        b.write_blocks(0, 1, &[0xAA; 512]).unwrap();
        b.sync().unwrap();
    }
    VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
    {
        let b = Backend::new_vhd_diff(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "N", "N", "1").unwrap();
        b.write_blocks(0, 1, &[0xBB; 512]).unwrap();
        b.sync().unwrap();
    }
    {
        let o = open_child_overlay(child.to_str().unwrap(), parent.to_str().unwrap(), wb.to_str().unwrap(), 512, "N", "N", "1").unwrap();
        let mut got = vec![0u8; 512];
        o.read_blocks(0, 1, &mut got).unwrap();
        assert_eq!(got[0], 0xBB);
        o.write_blocks(0, 1, &[0xCC; 512]).unwrap();
        o.sync().unwrap();
    }
    {
        let c = Arc::new(Backend::new_vhd_diff(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "N", "N", "1").unwrap());
        let o = Backend::new_vhd_overlay_with_base(wb.to_str().unwrap(), c, 512, "N", "N", "1").unwrap();
        let mut got = vec![0u8; 512];
        o.read_blocks(0, 1, &mut got).unwrap();
        assert_eq!(got[0], 0xCC);
    }
    let p = Backend::new_vhd(parent.to_str().unwrap(), 512, "N", "N", "1").unwrap();
    let mut got = vec![0u8; 512];
    p.read_blocks(0, 1, &mut got).unwrap();
    assert_eq!(got[0], 0xAA);
    drop(p);
    let c = Backend::new_vhd_diff(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "N", "N", "1").unwrap();
    c.read_blocks(0, 1, &mut got).unwrap();
    assert_eq!(got[0], 0xBB);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn init_menghapus_overlay_lama() {
    let dir = std::env::temp_dir().join(format!("pd_overlay_init_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let parent = dir.join("W11.vhd");
    let child = dir.join("W11_personal.vhd");
    VhdBackend::create_dynamic(parent.to_str().unwrap(), 4 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
    VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
    let wbdir = dir.join("wb");
    std::fs::create_dir_all(&wbdir).unwrap();
    let old = wbdir.join("10.0.0.2-w11.vhd");
    std::fs::write(&old, b"old").unwrap();
    let mut cfg = Config::default();
    cfg.windows = Some(windows(&dir));
    cfg.writeback.writeback_dirs = vec![wbdir.to_string_lossy().to_string()];
    let mut map = std::collections::HashMap::new();
    map.insert("w11".into(), parent.to_string_lossy().to_string());
    cfg.image_manager = Some(map);
    let res = init_personal_child_vhd(&cfg, "10.0.0.2", "w11", child.to_str().unwrap()).unwrap();
    assert_eq!(res.writeback_path.as_deref(), Some(old.to_string_lossy().as_ref()));
    assert!(std::fs::metadata(&old).unwrap().len() > 512);
    let _ = std::fs::remove_dir_all(&dir);
}
