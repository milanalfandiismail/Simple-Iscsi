use super::*;


    #[test]
    fn test_gamedisk_volume_path() {
        let gd: GamediskConfig = toml::from_str("physical_disk = ''\nblock_size = 512\nvolume = 'Z:'").unwrap();
        assert_eq!(gamedisk_path(&gd), "\\\\.\\Z:");
    }

    #[test]
    fn test_default_config_template_complete() {
        let cfg: Config = toml::from_str(DEFAULT_CONFIG_TOML).unwrap();
        assert!(cfg.windows.is_some());
        assert!(cfg.dhcp.is_some());
        assert!(cfg.image_manager.is_some());
        assert_eq!(cfg.writeback.max_writeback_per_client_gb, 0);
        assert_eq!(cfg.dhcp.as_ref().unwrap().nic_ips, Some(vec![]));
        assert!(cfg.dhcp.as_ref().unwrap().auto_add_client);
        assert!(!cfg.dhcp.as_ref().unwrap().rename_boot_default);
        assert_eq!(cfg.dhcp.as_ref().unwrap().pxe_http_port, 8081);
        assert_eq!(cfg.gamedisk_target.vendor_id, "RUSTISCS");
        assert_eq!(cfg.gamedisk_target.product_id, "GameDisk");
        assert_eq!(cfg.gamedisk_target.product_revision, "1.00");
        assert!(cfg.gamedisk.is_empty());
        assert!(cfg.writeback.writeback_dirs.is_empty());
    }

    #[test]
    fn test_ensure_config_file_only_creates() {
        let path = std::env::temp_dir().join(format!("simpleiscsi_cfg_{}.toml", uuid::Uuid::new_v4()));
        let p = path.to_str().unwrap();
        assert!(ensure_config_file(p).unwrap());
        assert_eq!(std::fs::read_to_string(p).unwrap(), DEFAULT_CONFIG_TOML);
        std::fs::write(p, "custom = true
").unwrap();
        assert!(!ensure_config_file(p).unwrap());
        assert_eq!(std::fs::read_to_string(p).unwrap(), "custom = true
");
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn test_writeback_duplicate_json_keys_are_tolerated() {
        let cfg: Config = serde_json::from_str(
            r#"{"writeback":{"writeback_dirs":[],"max_writeback_per_client_gb":5,"max_cache_per_client_gb":7,"max_write_speed_mbps":0}}"#,
        )
        .unwrap();
        assert_eq!(cfg.writeback.max_writeback_per_client_gb, 5);
    }

    #[test]
    fn test_writeback_duplicate_keys_are_tolerated() {
        let cfg: Config = toml::from_str(
            "[writeback]\nwriteback_dirs = []\nmax_writeback_per_client_gb = 5\nmax_cache_per_client_gb = 7\n",
        )
        .unwrap();
        assert_eq!(cfg.writeback.max_writeback_per_client_gb, 5);
    }

    #[test]
    fn test_legacy_writeback_limit_alias() {
        let cfg: Config = toml::from_str("[writeback]
writeback_dirs = []
max_cache_per_client_gb = 7
").unwrap();
        assert_eq!(cfg.writeback.max_writeback_per_client_gb, 7);
    }

    #[test]
    fn test_zero_writeback_limit_allowed() {
        let path = std::env::temp_dir().join(format!("simpleiscsi_cfg_zero_{}.toml", uuid::Uuid::new_v4()));
        let p = path.to_str().unwrap();
        std::fs::write(p, "[writeback]
writeback_dirs = []
max_writeback_per_client_gb = 0
").unwrap();
        assert!(load_config(p).is_ok());
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn test_example_config_parses() {
        let txt = std::fs::read_to_string("config.toml.example").unwrap();
        let _: Config = toml::from_str(&txt).unwrap();
    }

    #[test]
    fn test_load_current_config() {
        let res = load_config("config.toml");
        println!("load_config result: {:?}", res);
        assert!(res.is_ok());
    }

    #[test]
    fn test_parse_human_cache_size() {
        assert_eq!(parse_human_cache_size("512M"), 512);
        assert_eq!(parse_human_cache_size("1G"), 1024);
        assert_eq!(parse_human_cache_size("2GB"), 2048);
        assert_eq!(parse_human_cache_size("4G"), 4096);
        assert_eq!(parse_human_cache_size("2048"), 2048);
    }
