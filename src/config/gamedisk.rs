use super::*;

#[derive(Deserialize, Serialize, Debug, Clone)]
#[allow(dead_code)]
pub struct GamediskTargetConfig {
    pub target_iqn: String,
    pub discovery: bool,
    #[serde(default = "default_vendor_id")]
    pub vendor_id: String,
    #[serde(default = "default_gamedisk_product_id")]
    pub product_id: String,
    #[serde(default = "default_product_revision")]
    pub product_revision: String,
}

impl Default for GamediskTargetConfig {
    fn default() -> Self {
        Self {
            target_iqn: "iqn.2024-01.com.tmdebug:gamedisks".to_string(),
            discovery: true,
            vendor_id: default_vendor_id(),
            product_id: default_gamedisk_product_id(),
            product_revision: default_product_revision(),
        }
    }
}

fn default_vendor_id() -> String {
    "RUSTISCS".to_string()
}

fn default_windows_product_id() -> String {
    "WindowsBoot".to_string()
}

fn default_gamedisk_product_id() -> String {
    "GameDisk".to_string()
}

fn default_product_revision() -> String {
    "1.00".to_string()
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct GamediskConfig {
    pub physical_disk: String,
    #[serde(default)]
    pub volume: Option<String>,
    pub block_size: u64,
    #[serde(default = "default_vendor_id")]
    pub vendor_id: String,
    #[serde(default = "default_gamedisk_product_id")]
    pub product_id: String,
    #[serde(default = "default_product_revision")]
    pub product_revision: String,
    #[serde(default)]
    pub serial: Option<String>,
    #[serde(default)]
    pub client_drive_letter: Option<String>,
}

/// Path raw yang dipakai GameDisk. Volume menang atas physical_disk.
pub fn gamedisk_path(gd: &GamediskConfig) -> String {
    let resolve_volume = |vol: &str| {
        if let Some(phys) = crate::backend::resolve_volume_physical_path(vol) {
            return phys;
        }
        vol.to_string()
    };
    if let Some(v) = &gd.volume {
        let letter = v.trim().trim_end_matches(|c| c == ':' || c == '\\');
        if !letter.is_empty() {
            return resolve_volume(&format!("\\\\.\\{}:", letter.to_uppercase()));
        }
    }
    let path = gd.physical_disk.clone();
    let trimmed = path.trim();
    if trimmed.len() == 7 && trimmed.starts_with("\\\\.\\") && trimmed.ends_with(':') {
        return resolve_volume(trimmed);
    }
    path
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[allow(dead_code)]
pub struct WindowsConfig {
    pub target_iqn_prefix: String,
    pub vhd_dir: String,
    pub block_size: u64,
    #[serde(default = "default_vendor_id")]
    pub vendor_id: String,
    #[serde(default = "default_windows_product_id")]
    pub product_id: String,
    #[serde(default = "default_product_revision")]
    pub product_revision: String,
    pub discovery: bool,
    #[serde(default)]
    pub super_client_ip: String,
    #[serde(default)]
    pub super_client_action: String,
    #[serde(default)]
    pub client_cache_enabled: bool,
}

#[derive(Serialize, Debug, Clone)]
pub struct WritebackConfig {
    pub writeback_dirs: Vec<String>,
    pub max_writeback_per_client_gb: u64,
    pub max_write_speed_mbps: u64,
    pub cleanup_grace_seconds: u64,
}

fn default_cleanup_grace_seconds() -> u64 {
    10
}

impl<'de> Deserialize<'de> for WritebackConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            writeback_dirs: Vec<String>,
            #[serde(default)]
            max_writeback_per_client_gb: Option<u64>,
            #[serde(default)]
            max_cache_per_client_gb: Option<u64>,
            #[serde(default)]
            max_write_speed_mbps: u64,
            #[serde(default = "default_cleanup_grace_seconds")]
            cleanup_grace_seconds: u64,
        }

        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            writeback_dirs: raw.writeback_dirs,
            max_writeback_per_client_gb: raw
                .max_writeback_per_client_gb
                .or(raw.max_cache_per_client_gb)
                .unwrap_or(0),
            max_write_speed_mbps: raw.max_write_speed_mbps,
            cleanup_grace_seconds: raw.cleanup_grace_seconds,
        })
    }
}

impl Default for WritebackConfig {
    fn default() -> Self {
        Self {
            writeback_dirs: Vec::new(),
            max_writeback_per_client_gb: 0,
            max_write_speed_mbps: 20,
            cleanup_grace_seconds: 10,
        }
    }
}

