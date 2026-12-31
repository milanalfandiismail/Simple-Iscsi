#[cfg(test)]
mod tests {
    use crate::config::{AddressConfig, CcbootCmdConfig, Config, DhcpConfig};
    use crate::config_manager::superclient::{update_super_client_config_file, clear_super_client_config};
    use crate::config_manager::shared::SharedConfig;
    use crate::config_manager::{plan_config_reload, ReloadAction, ReloadPlan};

    fn base_config() -> Config {
        let mut cfg = Config::default();
        cfg.server.address = AddressConfig::Single("10.10.10.25".into());
        cfg.server.port = 3260;
        cfg.dhcp = Some(DhcpConfig {
            enabled: true,
            start_ip: "10.10.10.100".into(),
            end_ip: Some("10.10.10.200".into()),
            router: "10.10.10.1".into(),
            dns: "8.8.8.8".into(),
            next_server: "10.10.10.25".into(),
            subnet_mask: "255.255.255.0".into(),
            tftp_dir: "pxe".into(),
            pxe_default: None,
            nic_ips: None,
            auto_add_client: true,
            rename_boot_default: false,
            pxe_http_port: 8081,
        });
        cfg.ccboot_cmd = CcbootCmdConfig { enabled: false, port: 1000 };
        cfg
    }

    #[test]
    fn test_plan_config_reload_dhcp_toggle_and_edit() {
        let old = base_config();
        let mut new = old.clone();
        new.dhcp.as_mut().unwrap().enabled = false;
        assert_eq!(plan_config_reload(&old, &new), ReloadPlan { dhcp: ReloadAction::Stop, tftp: ReloadAction::Stop, ccboot_cmd: ReloadAction::None });
        assert_eq!(plan_config_reload(&new, &old), ReloadPlan { dhcp: ReloadAction::Start, tftp: ReloadAction::Start, ccboot_cmd: ReloadAction::None });

        let mut tftp = old.clone();
        tftp.dhcp.as_mut().unwrap().tftp_dir = "pxe2".into();
        assert_eq!(plan_config_reload(&old, &tftp), ReloadPlan { dhcp: ReloadAction::None, tftp: ReloadAction::Restart, ccboot_cmd: ReloadAction::None });

        let mut dhcp = old.clone();
        dhcp.dhcp.as_mut().unwrap().start_ip = "10.10.10.120".into();
        assert_eq!(plan_config_reload(&old, &dhcp), ReloadPlan { dhcp: ReloadAction::Restart, tftp: ReloadAction::None, ccboot_cmd: ReloadAction::None });

        let mut addr = old.clone();
        addr.server.address = AddressConfig::Single("10.10.10.26".into());
        assert_eq!(plan_config_reload(&old, &addr), ReloadPlan { dhcp: ReloadAction::None, tftp: ReloadAction::Restart, ccboot_cmd: ReloadAction::None });
    }

    #[test]
    fn test_plan_config_reload_ccboot_toggle_and_port() {
        let old = base_config();
        let mut enabled = old.clone();
        enabled.ccboot_cmd.enabled = true;
        assert_eq!(plan_config_reload(&old, &enabled).ccboot_cmd, ReloadAction::Start);
        assert_eq!(plan_config_reload(&enabled, &old).ccboot_cmd, ReloadAction::Stop);

        let mut port = enabled.clone();
        port.ccboot_cmd.port = 1001;
        assert_eq!(plan_config_reload(&enabled, &port).ccboot_cmd, ReloadAction::Restart);
        let mut disabled_port = old.clone();
        disabled_port.ccboot_cmd.port = 1001;
        assert_eq!(plan_config_reload(&old, &disabled_port).ccboot_cmd, ReloadAction::None);
        assert_eq!(plan_config_reload(&enabled, &enabled).ccboot_cmd, ReloadAction::None);
    }

    #[test]
    fn test_plan_config_reload_ignores_iscsi_port() {
        let old = base_config();
        let mut new = old.clone();
        new.server.port = 3261;
        assert_eq!(plan_config_reload(&old, &new), ReloadPlan { dhcp: ReloadAction::None, tftp: ReloadAction::None, ccboot_cmd: ReloadAction::None });
    }

    #[tokio::test]
    async fn test_apply_config_file_is_idempotent() {
        let mut cfg = Config::default();
        cfg.server.port = 3300;
        let path = std::env::temp_dir().join(format!(
            "simple_iscsi_reload_{}_{}.toml",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let path_str = path.to_str().unwrap();
        std::fs::write(&path, toml::to_string(&cfg).unwrap()).unwrap();
        let loaded = crate::config::load_config(path_str).unwrap();
        let shared = SharedConfig::new(loaded);
        let stats = std::sync::Arc::new(crate::stats::ServerStats::default());
        let backends = std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));
        let sm = crate::service_manager::ServiceManager::new(shared.clone(), stats, backends.clone(), "clients.toml".into());
        let expected = ReloadPlan { dhcp: ReloadAction::None, tftp: ReloadAction::None, ccboot_cmd: ReloadAction::None };
        assert_eq!(crate::config_manager::apply_config_file(path_str, "clients.toml", &shared, &backends, &sm).await.unwrap(), expected);
        assert_eq!(shared.read().server.port, 3300);
        assert_eq!(crate::config_manager::apply_config_file(path_str, "clients.toml", &shared, &backends, &sm).await.unwrap(), expected);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn test_super_client_file_and_shared_config_lifecycle() {
        let temp_dir = std::env::temp_dir();
        let test_cfg_path = temp_dir.join("test_super_config.toml");
        let path_str = test_cfg_path.to_str().unwrap();

        // 1. Initial config file without super_client keys
        let initial_content = r#"
[server]
address = "127.0.0.1"
port = 3260

[gamedisk_target]
target_iqn = "iqn.test:gamedisk"
discovery = true

[windows]
target_iqn_prefix = "iqn.test:vhd-"
vhd_dir = "C:\\vhd"
block_size = 512
vendor_id = "RUSTISCS"
product_id = "WindowsBoot"
product_revision = "1.00"
discovery = false

[writeback]
writeback_dirs = ["C:\\writeback"]
max_writeback_per_client_gb = 10
"#;
        std::fs::write(&test_cfg_path, initial_content).unwrap();

        // 2. Enable Super Client (inserts keys under [windows])
        update_super_client_config_file(path_str, "192.168.180.2", "enable").unwrap();
        let loaded = crate::config::load_config(path_str).unwrap();
        assert_eq!(loaded.windows.as_ref().unwrap().super_client_ip, "192.168.180.2");
        assert_eq!(loaded.windows.as_ref().unwrap().super_client_action, "enable");

        // 3. Test SharedConfig in-memory update
        let shared = SharedConfig::new(loaded);
        assert_eq!(shared.read().windows.as_ref().unwrap().super_client_ip, "192.168.180.2");

        // 4. Disable Super Client (clears IP and action to empty string)
        update_super_client_config_file(path_str, "", "").unwrap();
        let loaded_disabled = crate::config::load_config(path_str).unwrap();
        assert_eq!(loaded_disabled.windows.as_ref().unwrap().super_client_ip, "");
        assert_eq!(loaded_disabled.windows.as_ref().unwrap().super_client_action, "");

        // 5. Test SharedConfig clear_super_client
        shared.clear_super_client();
        assert_eq!(shared.read().windows.as_ref().unwrap().super_client_ip, "");
        assert_eq!(shared.read().windows.as_ref().unwrap().super_client_action, "");

        // Cleanup
        let _ = std::fs::remove_file(test_cfg_path);
    }
}
