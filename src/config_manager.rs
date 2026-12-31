use std::sync::Arc;
use parking_lot::RwLock;
use crate::config::Config;

mod shared;
mod superclient;
mod watch;
#[cfg(test)]
mod tests;

pub use shared::SharedConfig;
pub use superclient::{update_super_client_config_file, clear_super_client_config};
pub use watch::start_config_watcher;
