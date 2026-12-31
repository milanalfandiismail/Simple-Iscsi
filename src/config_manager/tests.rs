#[cfg(test)]
mod tests {
    use crate::config_manager::superclient::{update_super_client_config_file, clear_super_client_config};
    use crate::config_manager::shared::SharedConfig;
    use crate::config_manager::watch::{plan_reload_services, ReloadServices};

    #[test]
    fn test_plan_reload_services_selective_restart() {
        assert_eq!(plan_reload_services(false, true, true, true), ReloadServices::Start);
        assert_eq!(plan_reload_services(true, false, false, false), ReloadServices::Stop);
        assert_eq!(plan_reload_services(true, true, false, false), ReloadServices::None);
        assert_eq!(plan_reload_services(true, true, true, false), ReloadServices::Restart { dhcp: true, tftp: false });
        assert_eq!(plan_reload_services(true, true, false, true), ReloadServices::Restart { dhcp: false, tftp: true });
        assert_eq!(plan_reload_services(false, false, true, true), ReloadServices::None);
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
