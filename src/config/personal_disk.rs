use super::*;

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(default)]
pub struct PersonalDiskConfig {
    pub enabled: bool,
    pub dir: String,
    pub size_gb: u64,
    pub client_drive_letter: String,
    pub lun: u8,
    pub rules: Vec<ShaderCacheRule>,
}

impl Default for PersonalDiskConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            dir: "personal_disks".into(),
            size_gb: 20,
            client_drive_letter: "S".into(),
            lun: 1,
            rules: Vec::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct ShaderCacheRule {
    pub name: String,
    pub source_path: String,
    pub destination: String,
}

impl Default for ShaderCacheRule {
    fn default() -> Self {
        Self {
            name: String::new(),
            source_path: String::new(),
            destination: String::new(),
        }
    }
}

pub fn normalize_destination(input: &str) -> Result<String, String> {
    let trimmed = input.trim().replace('/', "\\");
    if trimmed.is_empty() {
        return Err("destination kosong".into());
    }
    if trimmed.starts_with('\\') || trimmed.contains(':') {
        return Err(format!("destination tidak valid: {}", input));
    }
    let mut parts = Vec::new();
    for part in trimmed.split('\\') {
        let seg = part.trim();
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!("destination tidak valid: {}", input));
        }
        if seg.chars().any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*')) {
            return Err(format!("destination tidak valid: {}", input));
        }
        parts.push(seg);
    }
    Ok(parts.join("\\"))
}

fn allowed_source_vars() -> &'static [&'static str] {
    &[
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "PROGRAMDATA",
        "PUBLIC",
        "TEMP",
        "TMP",
        "SystemRoot",
        "WINDIR",
    ]
}

fn validate_source_path(source: &str) -> Result<(), String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("source_path kosong".into());
    }
    let rest = trimmed
        .strip_prefix('%')
        .ok_or_else(|| format!("source_path harus diawali variabel lingkungan: {}", source))?;
    let end = rest
        .find('%')
        .ok_or_else(|| format!("source_path variabel tidak tertutup: {}", source))?;
    let var = &rest[..end];
    let allowed = allowed_source_vars()
        .iter()
        .any(|v| v.eq_ignore_ascii_case(var));
    if !allowed {
        return Err(format!("source_path variabel tidak diizinkan: {}", var));
    }
    let suffix = &rest[end + 1..];
    if suffix.trim().is_empty() {
        return Err("source_path tidak memiliki subfolder".into());
    }
    Ok(())
}

pub fn validate_personal_disk(cfg: &PersonalDiskConfig) -> Result<(), String> {
    if cfg.dir.trim().is_empty() {
        return Err("personal_disk.dir kosong".into());
    }
    if cfg.size_gb == 0 {
        return Err("personal_disk.size_gb harus > 0".into());
    }
    let letter = cfg.client_drive_letter.trim().to_uppercase();
    if letter.len() != 1 {
        return Err("personal_disk.client_drive_letter harus satu huruf".into());
    }
    let ch = letter.chars().next().unwrap();
    if !ch.is_ascii_uppercase() || ch == 'C' {
        return Err("personal_disk.client_drive_letter tidak valid".into());
    }
    if cfg.lun == 0 || cfg.lun > 15 {
        return Err("personal_disk.lun harus 1-15".into());
    }
    let mut seen = HashSet::new();
    for (i, rule) in cfg.rules.iter().enumerate() {
        if rule.name.trim().is_empty() {
            return Err(format!("personal_disk.rules[{}].name kosong", i));
        }
        validate_source_path(&rule.source_path)
            .map_err(|e| format!("personal_disk.rules[{}]: {}", i, e))?;
        let dest = normalize_destination(&rule.destination)
            .map_err(|e| format!("personal_disk.rules[{}]: {}", i, e))?;
        if !seen.insert(dest.to_lowercase()) {
            return Err(format!("personal_disk.rules[{}].destination duplikat: {}", i, dest));
        }
    }
    Ok(())
}
