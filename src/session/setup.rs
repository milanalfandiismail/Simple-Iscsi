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
                let wb = GameDiskWriteback::new(&dirs, &self.client_ip, &name, Arc::clone(backend), max_gb, self.is_super, max_speed)?;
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

            match writeback_imagedisk::init_child_vhd(
                &config_guard,
                &self.client_ip,
                &suffix,
                self.is_super,
            ) {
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
            let pd_cfg = config_guard.personal_disk.clone();
            if pd_cfg.enabled && !self.is_discovery {
                let clients = crate::config::load_clients("clients.toml").unwrap_or_default();
                if let Some(client_id) = crate::personal_disk::resolve_client_id(&clients, &self.client_ip) {
                    let manager = crate::personal_disk::manager::global();
                    match manager.begin_session(&client_id) {
                        Ok(pd_guard) => {
                            match crate::personal_disk::ensure_client_vhd(&pd_cfg, &client_id, manager.mounter().as_ref()) {
                                Ok(path) => {
                                    let path_str = path.to_string_lossy().to_string();
                                    match Backend::new_vhd(&path_str, 512, &win.vendor_id, "PersonalDisk", "1.00") {
                                        Ok(backend) => {
                                            self.backends.insert(pd_cfg.lun, Arc::new(backend));
                                            self.personal_disk_guard = Some(pd_guard);
                                            info!("Personal Disk terpasang untuk {} di LUN {}", client_id, pd_cfg.lun);
                                        }
                                        Err(e) => error!("Gagal membuka Personal Disk {}: {}", client_id, e),
                                    }
                                }
                                Err(e) => error!("Gagal menyiapkan Personal Disk {}: {}", client_id, e),
                            }
                        }
                        Err(e) => {
                            error!("Personal Disk {} ditolak: {}", client_id, e);
                            if e.contains("disinkronkan") { return Ok(PreparedSession::Aborted); }
                        }
                    }
                } else {
                    warn!("Client {} tidak ditemukan untuk Personal Disk", self.client_ip);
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
