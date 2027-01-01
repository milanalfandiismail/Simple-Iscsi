use super::*;

pub fn load_config(path: &str) -> Result<Config, Box<dyn std::error::Error>> {
    let config_content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(e) => {
            error!("Gagal membaca config file {}: {}", path, e);
            return Err(Box::new(e));
        }
    };

    let mut config: Config = match toml::from_str(&config_content) {
        Ok(cfg) => cfg,
        Err(e) => {
            error!("Gagal parsing config file {}: {}", path, e);
            return Err(Box::new(e));
        }
    };

    validate_config(&mut config)?;
    Ok(config)
}

pub fn validate_config(config: &mut Config) -> Result<(), Box<dyn std::error::Error>> {
    if config.server.port != 3260 && config.server.port != 3300 {
        error!("Port server {} tidak didukung; gunakan 3260 atau 3300", config.server.port);
        return Err("port server harus 3260 atau 3300".into());
    }
    let is_power_of_2 = |v: u64| v.count_ones() == 1;
    let mut gamedisk_volumes = HashSet::new();
    let mut gamedisk_drive_letters = HashSet::new();
    for (i, gd) in config.gamedisk.iter_mut().enumerate() {
        if let Some(letter) = gd.client_drive_letter.as_deref() {
            let l = letter.trim().to_uppercase();
            if l.is_empty() {
                gd.client_drive_letter = None;
            } else if l.len() != 1 || !('D'..='Z').contains(&l.chars().next().unwrap()) {
                error!("GameDisk[{}] client_drive_letter harus satu huruf D-Z", i);
                return Err("client_drive_letter harus satu huruf D-Z".into());
            } else if !gamedisk_drive_letters.insert(l.clone()) {
                error!("GameDisk[{}] client_drive_letter {} duplikat", i, l);
                return Err("client_drive_letter duplikat".into());
            } else {
                gd.client_drive_letter = Some(l);
            }
        }
        if !is_power_of_2(gd.block_size) {
            error!("GameDisk[{}] block_size {} harus power of 2 (512/1024/4096)", i, gd.block_size);
            return Err("block_size invalid".into());
        }
        if let Some(v) = &gd.volume {
            let letter = v.trim().trim_end_matches(|c| c == ':' || c == '\\').to_uppercase();
            if letter.is_empty() {
                error!("GameDisk[{}] volume kosong", i);
                return Err("volume invalid".into());
            }
            if letter == "C" {
                error!("GameDisk[{}] tidak boleh memakai volume C:", i);
                return Err("volume C: dilarang".into());
            }
            if !gamedisk_volumes.insert(letter.clone()) {
                error!("GameDisk[{}] volume {} duplikat", i, letter);
                return Err("volume duplikat".into());
            }
            if !Path::new(&format!("{}:\\", letter)).exists() {
                warn!("GameDisk[{}] volume {}:\\ tidak ditemukan", i, letter);
            }
        } else {
            // Windows device paths (\\\\.\\PhysicalDriveN) can't be checked via Path::exists
            if !gd.physical_disk.starts_with("\\\\.\\") {
                if !Path::new(&gd.physical_disk).exists() {
                    warn!("GameDisk[{}] path {} tidak ditemukan", i, gd.physical_disk);
                }
            }
        }
    }
    if let Some(ref win) = config.windows {
        if !is_power_of_2(win.block_size) {
            error!("Windows block_size {} harus power of 2", win.block_size);
            return Err("block_size invalid".into());
        }
    }
    for (i, dir) in config.writeback.writeback_dirs.iter().enumerate() {
        let p = Path::new(dir);
        if p.exists() && !p.is_dir() {
            error!("writeback_dirs[{}] {:?} bukan direktori", i, dir);
            return Err("writeback_dirs invalid".into());
        }
    }
    if let Err(e) = validate_image_cache(
        &config.image_cache,
        config.image_manager.as_ref(),
    ) {
        error!("image_cache tidak valid: {}", e);
        return Err(e.into());
    }
    if let Err(e) = validate_personal_disk(&config.personal_disk) {
        error!("personal_disk tidak valid: {}", e);
        return Err(e.into());
    }
    if config.personal_disk.enabled {
        let letter = config.personal_disk.client_drive_letter.trim();
        if gamedisk_drive_letters.contains(letter) {
            let msg = format!("personal_disk.client_drive_letter bertabrakan dengan gamedisk {}", letter);
            error!("{}", msg);
            return Err(msg.into());
        }
    }

    Ok(())
}

