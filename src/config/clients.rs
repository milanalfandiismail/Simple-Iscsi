use super::*;

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ClientsConfig {
    #[serde(rename = "client", default)]
    pub clients: Vec<ClientConfig>,
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BootDriver {
    Native,
    Ccboot,
}

impl Default for BootDriver {
    fn default() -> Self {
        Self::Native
    }
}

pub fn boot_driver_str(driver: &BootDriver) -> &'static str {
    match driver {
        BootDriver::Native => "native",
        BootDriver::Ccboot => "ccboot",
    }
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ClientConfig {
    pub mac: String,
    pub ip: String,
    pub hostname: Option<String>,
    pub gateway: Option<String>,
    pub dns: Option<String>,
    pub pxe: Option<String>,
    pub bootfile_uefi: Option<String>,
    pub bootfile_legacy: Option<String>,
    pub bootfile_ipxe: Option<String>,
    pub next_server: Option<String>,
    pub image_manager: Option<String>,
    #[serde(default)]
    pub driver: BootDriver,
    #[serde(default)]
    pub cache_enabled: bool,
    #[serde(default)]
    pub cache_size_mb: u32,
    #[serde(default)]
    pub rename_boot: bool,
    #[serde(default)]
    pub personal_disk_enabled: bool,
}

pub fn normalize_cache_size_mb(size: u32) -> Result<u32, String> {
    // shortcut: 8192 MB cap is a safety policy, not a CCacheX limit; raise if needed.
    if size == 0 {
        return Ok(0);
    }
    if !(32..=8192).contains(&size) {
        return Err("cache_size_mb harus 0 atau 32-8192".to_string());
    }
    if size % 16 != 0 {
        return Err("cache_size_mb harus kelipatan 16".to_string());
    }
    Ok(size)
}

pub fn normalize_client_cache(client: &mut ClientConfig) -> Result<(), String> {
    if let Some(h) = client.hostname.as_deref() {
        if h.contains('(') || h.contains(')') {
            return Err("hostname tidak boleh mengandung '(' atau ')'".to_string());
        }
    }
    if client.driver != BootDriver::Ccboot {
        client.cache_enabled = false;
        client.cache_size_mb = 0;
        return Ok(());
    }
    if client.cache_enabled {
        client.cache_size_mb = normalize_cache_size_mb(client.cache_size_mb)?;
    } else {
        client.cache_size_mb = 0;
    }
    Ok(())
}

