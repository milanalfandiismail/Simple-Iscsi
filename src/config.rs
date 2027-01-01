use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::Path;
use tracing::{error, info, warn};

pub const DEFAULT_CONFIG_TOML: &str = include_str!("../assets/config.default.toml");

/// Membuat config.toml default hanya jika file belum ada.
pub fn ensure_config_file(path: &str) -> std::io::Result<bool> {
    if Path::new(path).exists() {
        return Ok(false);
    }
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, DEFAULT_CONFIG_TOML)?;
    Ok(true)
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::Mutex;

    static CLIENTS_LOCK: Mutex<()> = Mutex::new(());

    pub(crate) fn with_clients_file<T>(content: &str, f: impl FnOnce() -> T) -> T {
        let _guard = CLIENTS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original = std::fs::read_to_string("clients.toml").ok();
        std::fs::write("clients.toml", content).expect("gagal menulis fixture clients.toml");
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        match original {
            Some(s) => {
                let _ = std::fs::write("clients.toml", s);
            }
            None => {
                let _ = std::fs::remove_file("clients.toml");
            }
        }
        match result {
            Ok(v) => v,
            Err(e) => std::panic::resume_unwind(e),
        }
    }
}


mod types;
mod gamedisk;
mod io;
mod clients;
mod clients_io;
mod personal_disk;

pub use types::*;
pub use gamedisk::*;
pub use io::*;
pub use clients::*;
pub use clients_io::*;
pub use personal_disk::*;

#[cfg(test)]
mod tests_core;
#[cfg(test)]
mod tests_clients;
#[cfg(test)]
mod tests_personal_disk;
