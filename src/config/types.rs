use super::*;

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Config {
    pub server: ServerConfig,
    pub gamedisk_target: GamediskTargetConfig,
    #[serde(default)]
    pub gamedisk: Vec<GamediskConfig>,
    pub windows: Option<WindowsConfig>,
    pub writeback: WritebackConfig,
    #[serde(alias = "image_manager")]
    pub image_manager: Option<HashMap<String, String>>,
    pub dhcp: Option<DhcpConfig>,
    #[serde(default)]
    pub ccboot_cmd: CcbootCmdConfig,
    #[serde(default)]
    pub image_cache: ImageCacheConfig,
    #[serde(default)]
    pub personal_disk: PersonalDiskConfig,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(default)]
pub struct ImageCacheConfig {
    pub max_total_mb: u64,
    pub targets: Vec<ImageCacheTargetConfig>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(default)]
pub struct ImageCacheTargetConfig {
    pub image: String,
    pub read_mb: u64,
}

pub fn validate_image_cache(
    cfg: &ImageCacheConfig,
    image_manager: Option<&HashMap<String, String>>,
) -> Result<(), String> {
    if cfg.targets.is_empty() {
        return Ok(());
    }
    if cfg.max_total_mb == 0 {
        return Err("image_cache.max_total_mb harus > 0 bila targets diisi".into());
    }
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for t in &cfg.targets {
        if t.image.trim().is_empty() {
            return Err("image_cache target image kosong".into());
        }
        if !seen.insert(t.image.clone()) {
            return Err(format!("image_cache target duplikat: {}", t.image));
        }
        if let Some(images) = image_manager {
            if !images.contains_key(&t.image) {
                return Err(format!("image_cache image tidak ada di image_manager: {}", t.image));
            }
        }
        if t.read_mb == 0 {
            continue;
        }
        total = total.saturating_add(t.read_mb);
        if total > cfg.max_total_mb {
            return Err(format!("total image_cache {} MB melebihi max_total_mb {}", total, cfg.max_total_mb));
        }
    }
    Ok(())
}

fn default_true() -> bool {
    true
}

fn default_pxe_http_port() -> u16 {
    8081
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct CcbootCmdConfig {
    pub enabled: bool,
    pub port: u16,
}

impl Default for CcbootCmdConfig {
    fn default() -> Self {
        Self { enabled: false, port: 1000 }
    }
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct DhcpConfig {
    pub enabled: bool,
    pub start_ip: String,
    #[allow(dead_code)]
    pub end_ip: Option<String>,
    pub router: String,
    pub dns: String,
    pub next_server: String,
    pub subnet_mask: String,
    pub tftp_dir: String,
    pub pxe_default: Option<String>,
    #[serde(default)]
    pub nic_ips: Option<Vec<String>>,
    #[serde(default = "default_true")]
    pub auto_add_client: bool,
    #[serde(default)]
    pub rename_boot_default: bool,
    #[serde(default = "default_pxe_http_port")]
    pub pxe_http_port: u16,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(untagged)]
pub enum AddressConfig {
    Single(String),
    Multiple(Vec<String>),
}

impl AddressConfig {
    pub fn as_vec(&self) -> Vec<String> {
        match self {
            AddressConfig::Single(s) => vec![s.clone()],
            AddressConfig::Multiple(v) => v.clone(),
        }
    }
}

impl Default for AddressConfig {
    fn default() -> Self {
        AddressConfig::Single("0.0.0.0".to_string())
    }
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ServerConfig {
    pub address: AddressConfig,
    pub port: u16,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            address: AddressConfig::default(),
            port: 3300,
        }
    }
}

