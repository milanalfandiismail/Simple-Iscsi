    use super::*;
    use crate::config::BootDriver;

    fn client(mac: &str, ip: &str, name: &str, rename: bool) -> ClientConfig {
        ClientConfig {
            mac: mac.to_string(),
            ip: ip.to_string(),
            hostname: Some(name.to_string()),
            gateway: None,
            dns: None,
            pxe: None,
            bootfile_uefi: None,
            bootfile_legacy: None,
            bootfile_ipxe: None,
            next_server: None,
            image_manager: None,
            driver: BootDriver::Native,
            cache_enabled: false,
            cache_size_mb: 0,
            rename_boot: rename,
            personal_disk_enabled: false,
        }
    }

    fn temp_clients(clients: &[ClientConfig]) -> String {
        let path = std::env::temp_dir().join(format!("pxe_rename_{}.toml", uuid::Uuid::new_v4()));
        let p = path.to_str().unwrap().to_string();
        let map = clients.iter().map(|c| (c.mac.clone(), c.clone())).collect();
        save_clients(&p, &map).unwrap();
        p
    }

    #[test]
    fn parses_mac_and_validates_fields() {
        let q = parse_query("mac=aa%3Abb%3Acc%3Add%3Aee%3Aff&name=PC-01");
        assert_eq!(normalize_mac(&q["mac"]), "AA:BB:CC:DD:EE:FF");
        assert_eq!(q["name"], "PC-01");
        assert!(validate_hostname("PC-01").is_ok());
        assert!(validate_hostname("-PC").is_err());
        assert!(validate_hostname("PC 01").is_err());
        assert!(validate_hostname("abcdefghijklmnop").is_err());
        assert!(validate_ipv4("10.10.10.25").is_ok());
        assert!(validate_ipv4("999.1.1.1").is_err());
    }

    #[test]
    fn scripts_keep_boot_and_rename_flow() {
        let boot = render_boot_script();
        assert!(boot.contains("sanhook --drive 0x81 ${170:string}"));
        assert!(boot.contains("sanboot --drive 0x80 ${root-path}"));
        let c = client("AA:BB:CC:DD:EE:FF", "10.0.0.10", "PC-01", true);
        let script = render_rename_script(&c, 9091);
        assert!(script.contains("set hostname PC-01"));
        assert!(script.contains("set newip 10.0.0.10"));
        assert!(script.contains("read hostname"));
        assert!(script.contains("read newip"));
        assert!(script.contains("http://${next-server}:9091/rename?mac=${net0/mac}&name=${hostname}&ip=${newip}"));
        assert!(!script.contains("clear"));
        let result = render_rename_result("PC-20", "10.0.0.20");
        assert!(result.contains("sleep 10"));
        assert!(result.contains("reboot"));
    }

    #[test]
    fn pxe_get_respects_flag_and_mode() {
        let path = temp_clients(&[
            client("AA:BB:CC:DD:EE:FF", "10.0.0.10", "PC-01", true),
            client("11:22:33:44:55:66", "10.0.0.11", "PC-02", false),
        ]);
        let on = handle_pxe_get("mac=aa%3Abb%3Acc%3Add%3Aee%3Aff", &path, 8081);
        assert!(on.contains("RENAME IN BOOTING"));
        let off = handle_pxe_get("mac=11%3A22%3A33%3A44%3A55%3A66", &path, 8081);
        assert!(!off.contains("RENAME IN BOOTING"));
        let forced = handle_pxe_get("mac=11%3A22%3A33%3A44%3A55%3A66&mode=rename", &path, 8081);
        assert!(forced.contains("RENAME IN BOOTING"));
        let unknown = handle_pxe_get("mac=00%3A00%3A00%3A00%3A00%3A01", &path, 8081);
        assert!(unknown.starts_with("#!ipxe\n"));
        assert!(!unknown.contains("RENAME IN BOOTING"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rename_saves_and_rejects_invalid_or_duplicate() {
        let path = temp_clients(&[
            client("AA:BB:CC:DD:EE:FF", "10.0.0.10", "PC-01", true),
            client("11:22:33:44:55:66", "10.0.0.11", "PC-02", true),
        ]);
        let ok = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-20&ip=10.0.0.20", &path, 8081);
        assert!(ok.contains("Rename tersimpan: PC-20 / 10.0.0.20"));
        let saved = load_clients(&path).unwrap();
        let c = &saved["AA:BB:CC:DD:EE:FF"];
        assert_eq!(c.hostname.as_deref(), Some("PC-20"));
        assert_eq!(c.ip, "10.0.0.20");
        assert!(!c.rename_boot);
        let bad_ip = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-21&ip=999.1.1.1", &path, 8081);
        assert!(bad_ip.contains("Gagal: IP tidak valid"));
        let dup_ip = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-21&ip=10.0.0.11", &path, 8081);
        assert!(dup_ip.contains("IP sudah dipakai"));
        let dup_name = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=pc-02&ip=10.0.0.21", &path, 8081);
        assert!(dup_name.contains("Hostname sudah dipakai"));
        let unchanged = load_clients(&path).unwrap();
        assert_eq!(unchanged["AA:BB:CC:DD:EE:FF"].hostname.as_deref(), Some("PC-20"));
        let _ = std::fs::remove_file(path);
    }
