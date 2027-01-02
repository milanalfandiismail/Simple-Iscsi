use super::*;

pub(super) enum PreparedSession {
    Ready(Option<WritebackSessionGuard>),
    Aborted,
}

impl Session {
    pub(super) async fn prepare(&mut self) -> Result<PreparedSession, std::io::Error> {
        let peer_addr = self.peer_addr;
        info!("Sesi baru dimulai dari client: {}", peer_addr);

        self.handle_login_phase().await?;
        let is_super = writeback_cleanup::is_super_client(
            self.config.read().windows.as_ref(),
            &self.client_ip,
        );
        self.is_super = is_super;

        let target_name: String;
        let mut wb_guard: Option<WritebackSessionGuard> = None;

        if self.is_discovery {
            target_name = "discovery".to_string();
            info!("Sesi adalah Discovery Session. Melewati inisialisasi backend.");
        } else if self.target_iqn == self.config.read().gamedisk_target.target_iqn {
            target_name = "gamedisk".to_string();
            let handle = self.lifecycle.begin_session(&self.client_ip, &self.target_iqn);
            let mut guard = WritebackSessionGuard::new(Arc::clone(&self.lifecycle), handle);
            let gamedisks = self.gamedisk_backends.read().unwrap();
            let cfg = self.config.read();
            let dirs = cfg.writeback.writeback_dirs.clone();
            let max_gb = cfg.writeback.max_writeback_per_client_gb;
            let max_speed = cfg.writeback.max_write_speed_mbps;
            for (lun_id, backend) in gamedisks.iter() {
                let name = format!("gamedisk_lun{}", lun_id);
                let wb = if crate::vmdk::format::detect_format(backend.base_path()).is_vmdk() {
                    crate::writeback_gamedisk_vmdk::new_vmdk(&dirs, &self.client_ip, &name, Arc::clone(backend))?
                } else {
                    GameDiskWriteback::new(&dirs, &self.client_ip, &name, Arc::clone(backend), max_gb, self.is_super, max_speed)?
                };
                let path = wb.file_path().to_string_lossy().to_string();
                guard.push_path(&path);
                self.writeback_paths.push(path);
                self.backends.insert(*lun_id, wb.backend());
            }
            wb_guard = Some(guard);
        } else if self.config.read().windows.as_ref().map_or(false, |win| self.target_iqn.starts_with(&win.target_iqn_prefix)) {
            let config_guard = self.config.read();
            let win = config_guard.windows.as_ref().unwrap();
            self.is_imagedisk = true;
            let raw_suffix = &self.target_iqn[win.target_iqn_prefix.len()..];
            let suffix = strip_ccboot_suffix(raw_suffix).to_string();
            target_name = suffix.clone();
            let handle = self.lifecycle.begin_session(&self.client_ip, &self.target_iqn);
            let mut guard = WritebackSessionGuard::new(Arc::clone(&self.lifecycle), handle);

            let pd_cfg = config_guard.personal_disk.clone();
            let clients = crate::config::load_clients("clients.toml").unwrap_or_default();
            let client_cfg = crate::personal_disk::session::client_by_ip(&clients, &self.client_ip);
            let use_child = crate::personal_disk::child::should_use_personal_disk(
                pd_cfg.enabled, self.is_super,
                client_cfg.map(|c| c.personal_disk_enabled).unwrap_or(false),
            );
            let base_path = crate::writeback_super::resolve_base_path(&config_guard, &suffix);
            let vmdk_mode = crate::vmdk::format::detect_format(&base_path).is_vmdk();
            let init_result = if use_child {
                if vmdk_mode {
                    Err("Personal Disk untuk image VMDK belum didukung".to_string())
                } else {
                let manager = crate::personal_disk::manager::global();
                let child_guard = crate::personal_disk::child_manager::begin_child_session(&suffix);
                let active_others = crate::personal_disk::child_manager::active_count(&suffix).saturating_sub(1);
                let child = crate::personal_disk::child::sync_child_for_boot(
                    &config_guard, &suffix, &clients, manager.mounter().as_ref(), active_others,
                );
                self.personal_disk_child_guard = Some(child_guard);
                match child {
                    Ok(path) => crate::writeback_personal::init_personal_child_vhd(&config_guard, &self.client_ip, &suffix, &path)
                        .map_err(|e| e.to_string()),
                    Err(e) => Err(format!("Child Image gagal disiapkan: {}", e)),
                }
                }
            } else if vmdk_mode {
                crate::writeback_imagedisk_vmdk::init_child_vmdk(&config_guard, &self.client_ip, &suffix, self.is_super)
                    .map_err(|e| e.to_string())
            } else {
                writeback_imagedisk::init_child_vhd(&config_guard, &self.client_ip, &suffix, self.is_super)
                    .map_err(|e| e.to_string())
            };
            match init_result {
                Ok(result) => {
                    self.backends.insert(0, result.backend);
                    if let Some(path) = result.writeback_path {
                        guard.push_path(&path);
                        self.image_writeback_path = Some(path);
                    }
                }
                Err(e) => {
                    error!("Gagal init VHD: {}", e);
                    return Ok(PreparedSession::Aborted);
                }
            }
            if use_child {
                let Some(client_id) = crate::personal_disk::resolve_client_id(&clients, &self.client_ip) else {
                    error!("Client {} tidak ditemukan untuk Personal Disk", self.client_ip);
                    return Ok(PreparedSession::Aborted);
                };
                match crate::personal_disk::session::attach_personal_disk(&pd_cfg, &client_id, &win.vendor_id) {
                    Ok((backend, pd_guard)) => {
                        self.backends.insert(pd_cfg.lun, backend);
                        self.personal_disk_guard = Some(pd_guard);
                        info!("Personal Disk terpasang untuk {} di LUN {}", client_id, pd_cfg.lun);
                    }
                    Err(e) => {
                        error!("Gagal memasang Personal Disk {}: {}", client_id, e);
                        return Ok(PreparedSession::Aborted);
                    }
                }
            }
            wb_guard = Some(guard);
        } else {
            error!("Target IQN tidak valid atau tidak dikenali: {}", self.target_iqn);
            return Ok(PreparedSession::Aborted);
        }

        // 2. Statistik path writeback
        if !self.is_discovery {
            if self.is_imagedisk {
                let mut paths = Vec::new();
                if let Some(p) = &self.image_writeback_path { paths.push(p.clone()); }
                if paths.is_empty() && self.is_super { paths.push("super.vhd".to_string()); }
                self.stats.set_writeback_paths(&self.client_ip, true, paths);
            } else if !self.writeback_paths.is_empty() {
                self.stats.set_writeback_paths(&self.client_ip, false, self.writeback_paths.clone());
            }
        }

        let cleanup_paths = writeback_cleanup::collect_cleanup_paths(
            self.is_super,
            self.is_imagedisk,
            self.image_writeback_path.as_deref(),
            &self.writeback_paths,
        );
        if let Some(guard) = wb_guard.as_mut() {
            guard.set_paths(cleanup_paths);
        }
        Ok(PreparedSession::Ready(wb_guard))
    }
}
