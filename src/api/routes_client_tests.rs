use super::*;
use crate::config::Config;
use std::sync::Arc;

fn shared_with_personal_dir(dir: &std::path::Path) -> SharedConfig {
    let mut cfg = Config::default();
    cfg.personal_disk.dir = dir.to_string_lossy().into_owned();
    SharedConfig::new(cfg)
}

#[test]
fn test_reject_delete_online_client() {
    crate::config::test_support::with_clients_file(
        "[[client]]\nmac = \"00:0C:29:9B:72:2A\"\nip = \"192.168.180.250\"\nhostname = \"test-online\"\n",
        || {
            let stats = Arc::new(crate::stats::ServerStats::new());
            stats.record_session_start("192.168.180.250");
            let config = SharedConfig::new(Config::default());
            let body = r#"{"client": []}"#;
            let resp = post_clients_json(&stats, &config, body);
            stats.record_session_end("192.168.180.250");
            assert!(resp.contains("400 Bad Request"), "Respon harus 400 Bad Request saat menghapus klien online, didapat: {}", resp);
            assert!(resp.contains("sedang ONLINE"), "Respon harus memuat informasi klien sedang online");
        },
    );
}

#[test]
fn test_delete_client_menghapus_personal_disk_vhd() {
    let dir = std::env::temp_dir().join(format!("pd-route-delete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let vhd = dir.join("PC-HAPUS.vhd");
    std::fs::write(&vhd, b"vhd").unwrap();
    let config = shared_with_personal_dir(&dir);
    crate::config::test_support::with_clients_file(
        "[[client]]\nmac = \"00:0C:29:9B:72:2A\"\nip = \"192.168.180.251\"\nhostname = \"PC-HAPUS\"\n",
        || {
            let stats = Arc::new(crate::stats::ServerStats::new());
            let resp = post_clients_json(&stats, &config, r#"{"client": []}"#);
            assert!(resp.contains("200 OK"), "respon: {}", resp);
            assert!(!vhd.exists(), "Personal Disk VHD harus terhapus saat client dihapus");
        },
    );
    let _ = std::fs::remove_dir_all(&dir);
}
