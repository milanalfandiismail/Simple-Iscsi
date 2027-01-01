use super::*;

    use super::*;

    #[test]
    fn suffix_has_colon_zero_at_required_positions() {
        let iqn = with_ccboot_suffix("iqn.2024-01.com.tmdebug:windows_10", None);
        let b = iqn.as_bytes();
        assert_eq!(b[b.len() - 4], b':');
        assert_eq!(b[b.len() - 3], b'0');
    }

    #[test]
    fn suffix_is_not_applied_twice() {
        let once = with_ccboot_suffix("iqn.2024-01.com.tmdebug:windows_10", None);
        let twice = with_ccboot_suffix(&once, None);
        assert_eq!(once, twice);
    }

    #[test]
    fn hostname_is_sanitized_and_nonempty() {
        assert_eq!(sanitize_hostname("PC 01/abc"), "PC01abc");
        assert!(!sanitize_hostname("").is_empty());
        assert!(sanitize_hostname("abcdefghijklmnopqrstuvwxyz").len() <= 15);
    }

    fn test_client(driver: crate::config::BootDriver, enabled: bool, size: u32) -> ClientConfig {
        ClientConfig {
            mac: "00:11:22:33:44:55".to_string(),
            ip: "192.168.1.101".to_string(),
            hostname: Some("PC-01".to_string()),
            gateway: None,
            dns: None,
            pxe: None,
            bootfile_uefi: None,
            bootfile_legacy: None,
            bootfile_ipxe: None,
            next_server: None,
            image_manager: None,
            driver,
            cache_enabled: enabled,
            cache_size_mb: size,
            rename_boot: false,
            personal_disk_enabled: false,
        }
    }

    #[test]
    fn hostname_native_unchanged() {
        let c = test_client(crate::config::BootDriver::Native, true, 2048);
        assert_eq!(format_ccachex_hostname("PC 01/abc", &c, false, true), "PC01abc");
    }

    #[test]
    fn hostname_ccboot_cache_auto() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 0);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01(1-0-0)");
    }

    #[test]
    fn hostname_ccboot_cache_fixed() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01(1-2048-0)");
    }

    #[test]
    fn hostname_ccboot_cache_off() {
        let c = test_client(crate::config::BootDriver::Ccboot, false, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01");
    }

    #[test]
    fn hostname_ccboot_super_client_disables_cache() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, true, true), "PC-01");
    }

    #[test]
    fn hostname_global_cache_off() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, false), "PC-01");
    }

    #[test]
    fn hostname_strips_manual_suffix() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 1024);
        assert_eq!(format_ccachex_hostname("PC-01(1-2048-0)", &c, false, true), "PC-01(1-1024-0)");
    }

    #[test]
    fn hostname_invalid_size_disables_cache() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 33);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01");
    }

    #[test]
    fn test_resolve_boot_servers_separation() {
        let mut client = test_client(crate::config::BootDriver::Native, false, 0);
        client.next_server = Some("10.10.10.12".to_string());

        let (tftp, iscsi) = resolve_boot_servers("10.10.10.10", Some(&client));
        assert_eq!(tftp, "10.10.10.10", "TFTP must strictly use global DHCP/TFTP server IP");
        assert_eq!(iscsi, "10.10.10.12", "iSCSI target can use client-specific multi-NIC IP");

        let (tftp_fallback, iscsi_fallback) = resolve_boot_servers("10.10.10.10", None);
        assert_eq!(tftp_fallback, "10.10.10.10");
        assert_eq!(iscsi_fallback, "10.10.10.10");
    }
    #[test]
    fn auto_next_server_uses_least_used_nic_ip() {
        let nic_ips = vec!["10.10.10.10".to_string(), "10.10.10.11".to_string()];
        let mut clients = HashMap::new();
        let mut a = test_client(crate::config::BootDriver::Native, false, 0);
        a.next_server = Some("10.10.10.10".to_string());
        clients.insert([1u8; 6], a);
        assert_eq!(pick_next_server(&nic_ips, &clients, "10.10.10.25"), "10.10.10.11");

        let mut b = test_client(crate::config::BootDriver::Native, false, 0);
        b.next_server = Some("10.10.10.11".to_string());
        clients.insert([2u8; 6], b);
        assert_eq!(pick_next_server(&nic_ips, &clients, "10.10.10.25"), "10.10.10.10");

        let empty: Vec<String> = Vec::new();
        assert_eq!(pick_next_server(&empty, &clients, "10.10.10.25"), "10.10.10.25");
    }

    #[test]
    fn find_free_ip_skips_used_and_respects_end() {
        let start = Ipv4Addr::new(10, 10, 10, 30);
        let end = Ipv4Addr::new(10, 10, 10, 31);
        let mut used = HashSet::new();
        used.insert(Ipv4Addr::new(10, 10, 10, 30));
        assert_eq!(find_free_ip(start, end, &used), Some(Ipv4Addr::new(10, 10, 10, 31)));
        used.insert(Ipv4Addr::new(10, 10, 10, 31));
        assert_eq!(find_free_ip(start, end, &used), None);
    }

