use super::*;

    use crate::config::{save_clients, BootDriver, ClientConfig, Config};
    use std::collections::HashMap;

    fn temp_clients(rename: bool) -> String {
        let path = std::env::temp_dir().join(format!("pxe_http_{}.toml", uuid::Uuid::new_v4()));
        let p = path.to_str().unwrap().to_string();
        let c = ClientConfig {
            mac: "AA:BB:CC:DD:EE:FF".to_string(),
            ip: "10.0.0.10".to_string(),
            hostname: Some("PC-01".to_string()),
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
        };
        let mut map = HashMap::new();
        map.insert(c.mac.clone(), c);
        save_clients(&p, &map).unwrap();
        p
    }

    #[test]
    fn routes_pxe_rename_and_404() {
        let cfg = SharedConfig::new(Config::default());
        let lifecycle = WritebackLifecycle::new(std::time::Duration::from_secs(10));
        let path = temp_clients(true);
        let (status, _, body) = route_request("/pxe?mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF", &cfg, &path, &lifecycle);
        assert_eq!(status, 200);
        assert!(body.contains("RENAME IN BOOTING"));
        let (status, _, body) = route_request(
            "/rename?mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-20&ip=10.0.0.20",
            &cfg,
            &path,
            &lifecycle,
        );
        assert_eq!(status, 200);
        assert!(body.contains("Rename tersimpan: PC-20 / 10.0.0.20"));
        let (status, _, _) = route_request("/api/stats", &cfg, &path, &lifecycle);
        assert_eq!(status, 404);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn response_has_content_length() {
        let bytes = build_response(200, "text/plain", "abc".to_string());
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("HTTP/1.1 200 OK"));
        assert!(text.contains("Content-Length: 3"));
        assert!(text.ends_with("\r\n\r\nabc"));
    }
