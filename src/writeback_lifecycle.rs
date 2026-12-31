use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tracing::warn;

use crate::config::Config;
use crate::writeback_cleanup::is_super_vhd_path;

#[derive(Clone, Debug)]
pub struct SessionHandle {
    pub ip: String,
    pub target: String,
    pub generation: u64,
}

#[derive(Default)]
struct BootState {
    cleanup_done: bool,
    session_since: bool,
}

#[derive(Default)]
struct State {
    active: HashMap<(String, String), usize>,
    generation: HashMap<(String, String), u64>,
    boot: HashMap<String, BootState>,
}

pub struct WritebackLifecycle {
    grace: Duration,
    state: Mutex<State>,
    cleanup_lock: Mutex<()>,
}

impl WritebackLifecycle {
    pub fn new(grace: Duration) -> Arc<Self> {
        Arc::new(Self {
            grace,
            state: Mutex::new(State::default()),
            cleanup_lock: Mutex::new(()),
        })
    }

    pub fn fresh_boot(&self, config: &Config, client_ip: &str) -> io::Result<Vec<String>> {
        {
            let st = self.state.lock().unwrap();
            if let Some(boot) = st.boot.get(client_ip) {
                if boot.cleanup_done && !boot.session_since {
                    return Ok(Vec::new());
                }
            }
        }
        let _cleanup = self.cleanup_lock.lock().unwrap();
        {
            let st = self.state.lock().unwrap();
            if let Some(boot) = st.boot.get(client_ip) {
                if boot.cleanup_done && !boot.session_since {
                    return Ok(Vec::new());
                }
            }
        }
        let prefix = format!("{}-", client_ip);
        let mut removed = Vec::new();
        for dir in &config.writeback.writeback_dirs {
            let entries = match std::fs::read_dir(dir) {
                Ok(e) => e,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => {
                    warn!("Gagal membaca writeback dir {}: {}", dir, e);
                    continue;
                }
            };
            for entry in entries {
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        warn!("Gagal membaca entry writeback di {}: {}", dir, e);
                        continue;
                    }
                };
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_ascii_lowercase();
                if !name.starts_with(&prefix) || !lower.ends_with(".vhd") || is_super_vhd_path(&name) {
                    continue;
                }
                let path = entry.path();
                match std::fs::remove_file(&path) {
                    Ok(()) => removed.push(path.to_string_lossy().to_string()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => {
                        warn!("Gagal hapus writeback {} saat fresh boot {}: {}", path.display(), client_ip, e);
                    }
                }
            }
        }
        let mut st = self.state.lock().unwrap();
        st.boot.insert(
            client_ip.to_string(),
            BootState {
                cleanup_done: true,
                session_since: false,
            },
        );
        let keys: Vec<(String, String)> = st
            .generation
            .keys()
            .filter(|(ip, _)| ip == client_ip)
            .cloned()
            .collect();
        for key in keys {
            if let Some(value) = st.generation.get_mut(&key) {
                *value = value.wrapping_add(1);
            }
        }
        Ok(removed)
    }

    pub fn begin_session(self: &Arc<Self>, client_ip: &str, target: &str) -> SessionHandle {
        let key = (client_ip.to_string(), target.to_string());
        let mut st = self.state.lock().unwrap();
        *st.active.entry(key.clone()).or_insert(0) += 1;
        let generation = st.generation.entry(key).or_insert(0);
        *generation = generation.wrapping_add(1);
        let generation = *generation;
        st.boot.insert(
            client_ip.to_string(),
            BootState {
                cleanup_done: true,
                session_since: true,
            },
        );
        SessionHandle {
            ip: client_ip.to_string(),
            target: target.to_string(),
            generation,
        }
    }

    pub fn end_session(self: &Arc<Self>, handle: SessionHandle, paths: Vec<String>) {
        let key = (handle.ip.clone(), handle.target.clone());
        {
            let mut st = self.state.lock().unwrap();
            let remaining = match st.active.get_mut(&key) {
                Some(count) => {
                    *count = count.saturating_sub(1);
                    *count
                }
                None => 0,
            };
            if remaining > 0 {
                return;
            }
            st.active.remove(&key);
        }
        if paths.is_empty() {
            return;
        }
        let lifecycle = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(lifecycle.grace).await;
            {
                let st = lifecycle.state.lock().unwrap();
                if st.generation.get(&key).copied().unwrap_or(0) != handle.generation {
                    return;
                }
                if st.active.get(&key).copied().unwrap_or(0) > 0 {
                    return;
                }
            }
            for path in paths {
                if is_super_vhd_path(&path) {
                    continue;
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => warn!("Gagal hapus writeback {}: {}", path, e),
                }
            }
        });
    }
}
