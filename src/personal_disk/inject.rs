use crate::config::{normalize_destination, PersonalDiskConfig};
use std::path::{Path, PathBuf};

pub struct InjectReport {
    pub junctions: usize,
}

fn parse_source(source: &str) -> Result<(String, Vec<String>), String> {
    let trimmed = source.trim();
    let rest = trimmed.strip_prefix('%').ok_or_else(|| format!("source_path harus diawali variabel lingkungan: {}", source))?;
    let end = rest.find('%').ok_or_else(|| format!("source_path variabel tidak tertutup: {}", source))?;
    let var = rest[..end].to_uppercase();
    let allowed = ["LOCALAPPDATA", "APPDATA", "USERPROFILE", "PROGRAMDATA", "PUBLIC", "TEMP", "TMP", "SYSTEMROOT", "WINDIR"];
    if !allowed.contains(&var.as_str()) {
        return Err(format!("source_path variabel tidak diizinkan: {}", var));
    }
    let suffix = &rest[end + 1..];
    let mut parts = Vec::new();
    for part in suffix.replace('/', "\\").split('\\') {
        let seg = part.trim();
        if seg.is_empty() {
            continue;
        }
        if seg == "." || seg == ".." || seg.contains(':') {
            return Err(format!("source_path tidak valid: {}", source));
        }
        parts.push(seg.to_string());
    }
    if parts.is_empty() {
        return Err("source_path tidak memiliki subfolder".into());
    }
    Ok((var, parts))
}

pub fn is_user_scoped_source(source: &str) -> bool {
    parse_source(source)
        .map(|(var, _)| matches!(var.as_str(), "LOCALAPPDATA" | "APPDATA" | "USERPROFILE" | "TEMP" | "TMP"))
        .unwrap_or(false)
}

pub fn list_user_profiles(mount: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let users = mount.join("Users");
    let Ok(entries) = std::fs::read_dir(users) else {
        return out;
    };
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if matches!(lower.as_str(), "public" | "default" | "default user" | "all users") {
            continue;
        }
        out.push(name);
    }
    out.sort();
    out
}

pub fn expand_source_path(mount: &Path, source: &str, profile: Option<&str>) -> Result<PathBuf, String> {
    let (var, parts) = parse_source(source)?;
    let base = if matches!(var.as_str(), "LOCALAPPDATA" | "APPDATA" | "USERPROFILE" | "TEMP" | "TMP") {
        let user = profile.ok_or_else(|| format!("source_path butuh profil user: {}", source))?;
        let user_root = mount.join("Users").join(user);
        match var.as_str() {
            "LOCALAPPDATA" => user_root.join("AppData").join("Local"),
            "APPDATA" => user_root.join("AppData").join("Roaming"),
            "USERPROFILE" => user_root,
            _ => user_root.join("AppData").join("Local").join("Temp"),
        }
    } else {
        match var.as_str() {
            "PROGRAMDATA" => mount.join("ProgramData"),
            "PUBLIC" => mount.join("Users").join("Public"),
            "SYSTEMROOT" | "WINDIR" => mount.join("Windows"),
            _ => return Err(format!("source_path variabel tidak diizinkan: {}", var)),
        }
    };
    let mut path = base;
    for part in parts {
        path.push(part);
    }
    Ok(path)
}

pub fn junction_target(drive: &str, destination: &str) -> Result<String, String> {
    let letter = drive.trim().to_uppercase();
    let valid = letter.len() == 1 && ('D'..='Z').contains(&letter.chars().next().unwrap());
    if !valid {
        return Err(format!("drive Personal Disk tidak valid: {}", drive));
    }
    let dest = normalize_destination(destination)?;
    Ok(format!("{}:\\{}", letter, dest))
}

#[cfg(windows)]
fn is_reparse(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

pub fn remove_path_no_follow(path: &Path) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("gagal membaca {}: {}", path.display(), e)),
    };
    let res = if is_reparse(&meta) {
        std::fs::remove_dir(path)
    } else if meta.file_type().is_symlink() {
        if meta.is_dir() { std::fs::remove_dir(path) } else { std::fs::remove_file(path) }
    } else if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    res.map_err(|e| format!("gagal menghapus {}: {}", path.display(), e))
}

pub fn inject_junctions(mount: &Path, cfg: &PersonalDiskConfig) -> Result<InjectReport, String> {
    let profiles = list_user_profiles(mount);
    let mut count = 0usize;
    for rule in &cfg.rules {
        let target = junction_target(&cfg.client_drive_letter, &rule.destination)?;
        if is_user_scoped_source(&rule.source_path) {
            for profile in &profiles {
                let source = expand_source_path(mount, &rule.source_path, Some(profile))?;
                if let Some(parent) = source.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("gagal membuat folder {}: {}", parent.display(), e))?;
                }
                remove_path_no_follow(&source)?;
                super::junction::create_junction(&source, &target)?;
                count += 1;
            }
        } else {
            let source = expand_source_path(mount, &rule.source_path, None)?;
            if let Some(parent) = source.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("gagal membuat folder {}: {}", parent.display(), e))?;
            }
            remove_path_no_follow(&source)?;
            super::junction::create_junction(&source, &target)?;
            count += 1;
        }
    }
    Ok(InjectReport { junctions: count })
}
