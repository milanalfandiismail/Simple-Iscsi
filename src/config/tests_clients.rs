use super::*;


    fn sample_ccboot_client() -> ClientConfig {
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
            driver: BootDriver::Ccboot,
            cache_enabled: true,
            cache_size_mb: 2048,
            rename_boot: false,
            personal_disk_enabled: false,
        }
    }

    #[test]
    fn test_client_config_defaults_are_native_cache_off() {
        let cfg: ClientsConfig = toml::from_str(
            "[[client]]\nmac = \"00:11:22:33:44:55\"\nip = \"192.168.1.101\"\n",
        ).unwrap();
        let c = &cfg.clients[0];
        assert_eq!(c.driver, BootDriver::Native);
        assert!(!c.cache_enabled);
        assert_eq!(c.cache_size_mb, 0);
    }

    #[test]
    fn test_normalize_cache_size_zero_auto() {
        assert_eq!(normalize_cache_size_mb(0).unwrap(), 0);
        assert_eq!(normalize_cache_size_mb(32).unwrap(), 32);
        assert_eq!(normalize_cache_size_mb(1008).unwrap(), 1008);
        assert_eq!(normalize_cache_size_mb(8192).unwrap(), 8192);
        assert!(normalize_cache_size_mb(31).is_err());
        assert!(normalize_cache_size_mb(33).is_err());
        assert!(normalize_cache_size_mb(8193).is_err());
    }

    #[test]
    fn test_normalize_native_clears_cache() {
        let mut c = sample_ccboot_client();
        c.driver = BootDriver::Native;
        normalize_client_cache(&mut c).unwrap();
        assert!(!c.cache_enabled);
        assert_eq!(c.cache_size_mb, 0);
    }

    #[test]
    fn test_normalize_ccboot_validates_and_keeps() {
        let mut c = sample_ccboot_client();
        normalize_client_cache(&mut c).unwrap();
        assert_eq!(c.cache_size_mb, 2048);

        c.cache_size_mb = 1000;
        assert!(normalize_client_cache(&mut c).is_err());

        c.cache_enabled = false;
        normalize_client_cache(&mut c).unwrap();
        assert_eq!(c.cache_size_mb, 0);
    }

    #[test]
    fn test_clients_toml_roundtrip_ccachex() {
        let cfg = ClientsConfig { clients: vec![sample_ccboot_client()] };
        let s = toml::to_string(&cfg).unwrap();
        let back: ClientsConfig = toml::from_str(&s).unwrap();
        assert_eq!(back.clients[0].driver, BootDriver::Ccboot);
        assert!(back.clients[0].cache_enabled);
        assert_eq!(back.clients[0].cache_size_mb, 2048);
    }

    #[test]
    fn test_normalize_rejects_hostname_parentheses() {
        let mut c = sample_ccboot_client();
        c.hostname = Some("PC-01(1-2048-0)".to_string());
        assert!(normalize_client_cache(&mut c).is_err());
    }

    #[test]
    fn rename_boot_and_port_parse() {
        let cfg: Config = toml::from_str(r#"
[dhcp]
enabled = true
start_ip = "10.0.0.10"
router = "10.0.0.1"
dns = "8.8.8.8"
next_server = "10.0.0.1"
subnet_mask = "255.255.255.0"
tftp_dir = "pxe"
rename_boot_default = true
pxe_http_port = 9091
"#).unwrap();
        let d = cfg.dhcp.unwrap();
        assert!(d.rename_boot_default);
        assert_eq!(d.pxe_http_port, 9091);
    }

    #[test]
    fn image_cache_config_parse_and_validate() {
        let cfg: Config = toml::from_str(r#"
[image_cache]
max_total_mb = 2048
[[image_cache.targets]]
image = "11"
read_mb = 1024
[image_manager]
11 = "C:/vhd/11.vhd"
"#).unwrap();
        assert_eq!(cfg.image_cache.max_total_mb, 2048);
        assert_eq!(cfg.image_cache.targets[0].image, "11");
        assert_eq!(cfg.image_cache.targets[0].read_mb, 1024);
        assert!(validate_image_cache(&cfg.image_cache, cfg.image_manager.as_ref()).is_ok());
    }

    #[test]
    fn image_cache_config_rejects_bad_targets() {
        let cfg = ImageCacheConfig {
            max_total_mb: 512,
            targets: vec![ImageCacheTargetConfig { image: "11".into(), read_mb: 1024 }],
        };
        assert!(validate_image_cache(&cfg, None).is_err());
        let dup = ImageCacheConfig {
            max_total_mb: 4096,
            targets: vec![
                ImageCacheTargetConfig { image: "11".into(), read_mb: 1 },
                ImageCacheTargetConfig { image: "11".into(), read_mb: 1 },
            ],
        };
        assert!(validate_image_cache(&dup, None).is_err());
        let images = HashMap::from([("11".to_string(), "x".to_string())]);
        let unknown = ImageCacheConfig {
            max_total_mb: 1024,
            targets: vec![ImageCacheTargetConfig { image: "12".into(), read_mb: 1 }],
        };
        assert!(validate_image_cache(&unknown, Some(&images)).is_err());
        let off = ImageCacheConfig::default();
        assert!(validate_image_cache(&off, None).is_ok());
    }

    #[test]
    fn client_rename_boot_roundtrip() {
        let path = std::env::temp_dir().join(format!("clients_rename_{}.toml", uuid::Uuid::new_v4()));
        let mut c = sample_ccboot_client();
        c.rename_boot = true;
        append_client(path.to_str().unwrap(), &c).unwrap();
        let loaded = load_clients(path.to_str().unwrap()).unwrap();
        assert!(loaded.values().next().unwrap().rename_boot);
        let _ = std::fs::remove_file(path);
    }
