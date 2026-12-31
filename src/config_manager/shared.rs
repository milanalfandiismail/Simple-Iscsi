use super::*;

use std::sync::Arc;
use parking_lot::RwLock;
use crate::config::Config;

#[derive(Clone)]
pub struct SharedConfig {
    pub inner: Arc<RwLock<Arc<Config>>>,
    pub reload_lock: Arc<tokio::sync::Mutex<()>>,
}

impl SharedConfig {
    pub fn new(config: Config) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Arc::new(config))),
            reload_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn read(&self) -> Arc<Config> {
        self.inner.read().clone()
    }

    pub fn update(&self, new_config: Config) {
        *self.inner.write() = Arc::new(new_config);
    }

    pub fn set_dhcp_enabled(&self, enabled: bool) {
        let mut current_cfg = (*self.read()).clone();
        if let Some(ref mut d) = current_cfg.dhcp {
            d.enabled = enabled;
        }
        self.update(current_cfg);
    }

    pub fn set_super_client(&self, ip: String, action: String) {
        let mut current_cfg = (*self.read()).clone();
        if let Some(ref mut win) = current_cfg.windows {
            win.super_client_ip = ip;
            win.super_client_action = action;
        }
        self.update(current_cfg);
    }

    pub fn clear_super_client(&self) {
        self.set_super_client(String::new(), String::new());
    }
}
