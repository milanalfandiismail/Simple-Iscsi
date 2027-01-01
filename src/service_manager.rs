use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{error, info};
use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::config_manager::SharedConfig;
use crate::stats::ServerStats;
use crate::writeback_lifecycle::WritebackLifecycle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceState {
    Running,
    Stopped,
    Restarting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatusReport {
    pub iscsi: ServiceState,
    pub dhcp: ServiceState,
    pub tftp: ServiceState,
    pub ccboot_cmd: ServiceState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServiceBindReport {
    pub dhcp: Option<String>,
    pub tftp: Vec<String>,
}

pub struct ServiceManager {
    config: SharedConfig,
    stats: Arc<ServerStats>,
    backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
    clients_path: String,
    lifecycle: Arc<WritebackLifecycle>,
    
    // Task Handles & Sinyal Kontrol
    dhcp_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    dhcp_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,

    pxe_http_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    pxe_http_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,
    
    tftp_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    tftp_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,
    
    iscsi_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    iscsi_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,

    ccboot_cmd_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    ccboot_cmd_shutdown_tx: Mutex<Option<tokio::sync::broadcast::Sender<()>>>,
    
    status_lock: Arc<std::sync::RwLock<ServiceStatusReport>>,
    bind_lock: Arc<std::sync::RwLock<ServiceBindReport>>,
}

impl ServiceManager {
    pub fn new(
        config: SharedConfig,
        stats: Arc<ServerStats>,
        backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
        clients_path: String,
    ) -> Arc<Self> {
        let initial_dhcp_state = if config.read().dhcp.as_ref().map(|d| d.enabled).unwrap_or(false) {
            ServiceState::Stopped
        } else {
            ServiceState::Stopped
        };

        let grace = std::time::Duration::from_secs(config.read().writeback.cleanup_grace_seconds);
        let lifecycle = WritebackLifecycle::new(grace);
        Arc::new(ServiceManager {
            config,
            stats,
            backends,
            clients_path,
            lifecycle,
            dhcp_task: Mutex::new(None),
            dhcp_shutdown_tx: Mutex::new(None),
            pxe_http_task: Mutex::new(None),
            pxe_http_shutdown_tx: Mutex::new(None),
            tftp_task: Mutex::new(None),
            tftp_shutdown_tx: Mutex::new(None),
            iscsi_task: Mutex::new(None),
            iscsi_shutdown_tx: Mutex::new(None),
            ccboot_cmd_task: Mutex::new(None),
            ccboot_cmd_shutdown_tx: Mutex::new(None),
            status_lock: Arc::new(std::sync::RwLock::new(ServiceStatusReport {
                iscsi: ServiceState::Stopped,
                dhcp: initial_dhcp_state,
                tftp: initial_dhcp_state,
                ccboot_cmd: ServiceState::Stopped,
            })),
            bind_lock: Arc::new(std::sync::RwLock::new(ServiceBindReport::default())),
        })
    }

    pub fn get_status(&self) -> ServiceStatusReport {
        self.status_lock.read().unwrap().clone()
    }

    pub fn get_backends(&self) -> Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>> {
        Arc::clone(&self.backends)
    }

    pub fn get_bind_report(&self) -> ServiceBindReport {
        self.bind_lock.read().unwrap().clone()
    }

    fn set_dhcp_bind(&self, value: Option<String>) {
        self.bind_lock.write().unwrap().dhcp = value;
    }

    fn set_tftp_bind(&self, ips: Vec<String>) {
        self.bind_lock.write().unwrap().tftp = ips;
    }

    fn set_dhcp_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.dhcp = state;
    }

    fn set_tftp_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.tftp = state;
    }

    fn set_iscsi_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.iscsi = state;
    }

    fn set_ccboot_cmd_status(&self, state: ServiceState) {
        let mut report = self.status_lock.write().unwrap();
        report.ccboot_cmd = state;
    }
}

mod dhcp;
mod tftp;
mod storage;
mod control;
mod reconcile;
