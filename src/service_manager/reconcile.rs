use super::*;
use crate::config_manager::{ReloadAction, ReloadPlan};

impl ServiceManager {
    pub async fn apply_reload_plan(&self, plan: &ReloadPlan) {
        match plan.dhcp {
            ReloadAction::None => {}
            ReloadAction::Start => self.start_dhcp().await,
            ReloadAction::Stop => self.stop_dhcp().await,
            ReloadAction::Restart => self.restart_dhcp().await,
        }
        match plan.tftp {
            ReloadAction::None => {}
            ReloadAction::Start => self.start_tftp().await,
            ReloadAction::Stop => self.stop_tftp().await,
            ReloadAction::Restart => self.restart_tftp().await,
        }
        match plan.ccboot_cmd {
            ReloadAction::None => {}
            ReloadAction::Start => self.start_ccboot_cmd().await,
            ReloadAction::Stop => self.stop_ccboot_cmd().await,
            ReloadAction::Restart => self.restart_ccboot_cmd().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CcbootCmdConfig;
    use crate::config_manager::SharedConfig;
    use crate::stats::ServerStats;
    use std::collections::HashMap;
    use std::sync::Arc;

    #[tokio::test]
    async fn test_ccboot_bind_failure_sets_error_status() {
        let listener = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut cfg = crate::config::Config::default();
        cfg.ccboot_cmd = CcbootCmdConfig { enabled: true, port };
        let shared = SharedConfig::new(cfg);
        let stats = Arc::new(ServerStats::default());
        let backends = Arc::new(std::sync::RwLock::new(HashMap::new()));
        let sm = ServiceManager::new(shared, stats, backends, "clients.toml".into());
        sm.start_ccboot_cmd().await;
        assert_eq!(sm.get_status().ccboot_cmd, ServiceState::Error);
        drop(listener);
    }
}
