use super::*;

impl DhcpServer {
    pub(super) async fn handle_packet(&self, req: DhcpPacket, _src_addr: SocketAddr) {
        let msg_type = req.options.get(&53).and_then(|data| data.first()).map(|&v| DhcpMessageType::from(v)).unwrap_or(DhcpMessageType::Unknown);
        
        let mut mac = [0u8; 6];
        mac.copy_from_slice(&req.chaddr[0..6]);

        let mac_str = format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);

        let dhcp_cfg = self.config.read().dhcp.clone();
        let (is_new_client, client_conf) = {
            let mut clients_guard = self.clients.lock().await;
            if let Some(c) = clients_guard.get(&mac) {
                (false, Some(c.clone()))
            } else {
                let pc_count = clients_guard.len() + 1;
                let hostname = format!("PC-{:02}", pc_count);
                let dhcp = dhcp_cfg.as_ref();
                let global_next = dhcp.map(|d| d.next_server.clone()).unwrap_or_default();
                let nic_ips = dhcp.and_then(|d| d.nic_ips.clone()).unwrap_or_default();
                let assigned_next = pick_next_server(&nic_ips, &clients_guard, &global_next);

                let start = dhcp
                    .and_then(|d| Ipv4Addr::from_str(&d.start_ip).ok())
                    .unwrap_or(Ipv4Addr::new(10, 10, 10, 100));
                let end = dhcp
                    .and_then(|d| d.end_ip.as_deref().and_then(|s| Ipv4Addr::from_str(s).ok()))
                    .unwrap_or(Ipv4Addr::new(10, 10, 10, 200));
                let leases_guard = self.leases.lock().await;
                let mut used = HashSet::new();
                for c in clients_guard.values() {
                    if let Ok(ip) = Ipv4Addr::from_str(&c.ip) {
                        used.insert(ip);
                    }
                }
                for ip in leases_guard.values() {
                    used.insert(*ip);
                }
                let ip_addr = match find_free_ip(start, end, &used) {
                    Some(ip) => ip,
                    None => {
                        warn!("Rentang IP DHCP {}..{} habis", start, end);
                        let mut next = self.next_ip.lock().await;
                        let fallback = Ipv4Addr::from(*next);
                        *next += 1;
                        fallback
                    }
                };
                drop(leases_guard);
                {
                    let mut next = self.next_ip.lock().await;
                    let current = u32::from_be_bytes(ip_addr.octets());
                    if current >= *next {
                        *next = current.saturating_add(1);
                    }
                }

                let new_client = ClientConfig {
                    hostname: Some(hostname),
                    mac: mac_str.clone(),
                    ip: ip_addr.to_string(),
                    gateway: Some(dhcp.map(|d| d.router.clone()).unwrap_or_default()),
                    dns: Some(dhcp.map(|d| d.dns.clone()).unwrap_or_default()),
                    pxe: Some("sb-custom".to_string()),
                    bootfile_uefi: None,
                    bootfile_legacy: None,
                    bootfile_ipxe: None,
                    next_server: Some(assigned_next),
                    image_manager: None,
                    driver: crate::config::BootDriver::Native,
                    cache_enabled: false,
                    cache_size_mb: 0,
                    rename_boot: dhcp.map(|d| d.rename_boot_default).unwrap_or(false),
                    personal_disk_enabled: false,
                };

                clients_guard.insert(mac, new_client.clone());
                (true, Some(new_client))
            }
        };

        if is_new_client {
            if let Some(ref conf) = client_conf {
                let auto_add = self.config.read().dhcp.as_ref().map(|d| d.auto_add_client).unwrap_or(true);
                if auto_add {
                    if let Err(e) = crate::config::append_client("clients.toml", conf) {
                        error!("Gagal auto-add klien baru ke clients.toml: {}", e);
                    } else {
                        info!("Berhasil Auto-Add Klien Baru: {} ({}) -> IP: {}", conf.hostname.as_deref().unwrap_or(""), conf.mac, conf.ip);
                    }
                } else {
                    info!("Auto-Add dinonaktifkan. Klien {} ({}) dilayani sementara dengan IP: {}", conf.hostname.as_deref().unwrap_or(""), conf.mac, conf.ip);
                }
            }
        }

        // ─── Bootfile selection ───────────────────────────────────────
        // client_arch dari DHCP option 93 (2-byte big-endian)
        // 0x0000 = BIOS x86 (Legacy), 0x0006 = UEFI x86
        // 0x0007 = UEFI x64, 0x0009 = UEFI x64 w/PXE, 0x000D = BIOS w/UEFI BC
        let client_arch = req.options.get(&93).and_then(|v| {
            if v.len() >= 2 {
                Some(u16::from_be_bytes([v[0], v[1]]))
            } else {
                None
            }
        });
        let has_opt_175 = req.options.contains_key(&175);
        let c = client_conf.as_ref();
        let default_bf = self.config.read().dhcp.as_ref().unwrap().pxe_default.as_deref().unwrap_or("sb-custom").to_string();

        let bootfile = match client_arch {
            // Legacy BIOS
            Some(0x0000) | Some(0x000D) => c
                .and_then(|c| c.bootfile_legacy.as_ref())
                .filter(|s| !s.is_empty())
                .or_else(|| c.and_then(|c| c.pxe.as_ref()))
                .cloned()
                .unwrap_or_else(|| default_bf.to_string()),

            // UEFI
            Some(0x0006) | Some(0x0007) | Some(0x0009) => {
                let ipxe_bf = c
                    .and_then(|c| c.bootfile_ipxe.as_ref())
                    .filter(|s| !s.is_empty());
                if has_opt_175 && ipxe_bf.is_some() {
                    ipxe_bf.cloned().unwrap()
                } else {
                    let uefi_bf = c
                        .and_then(|c| c.bootfile_uefi.as_ref())
                        .filter(|s| !s.is_empty());
                    if let Some(bf) = uefi_bf {
                        bf.clone()
                    } else {
                        let pxe_dir = c.and_then(|c| c.pxe.as_ref()).cloned()
                            .unwrap_or_else(|| default_bf.to_string());
                        format!("{}/ipxe-shim.efi", pxe_dir)
                    }
                }
            }

            // Unknown → fallback legacy
            _ => c
                .and_then(|c| c.bootfile_legacy.as_ref())
                .filter(|s| !s.is_empty())
                .or_else(|| c.and_then(|c| c.pxe.as_ref()))
                .cloned()
                .unwrap_or_else(|| default_bf.to_string()),
        };

        // info!(
        //     "DHCP {:?} dari {} arch={:?} opt175={} flags=0x{:04X} bootfile={}",
        //     msg_type, mac_str, client_arch, has_opt_175, req.flags, bootfile
        // );

        match msg_type {
            DhcpMessageType::Discover => {
                self.send_offer(req, mac, &bootfile, client_conf.as_ref()).await;
            }
            DhcpMessageType::Request => {
                self.send_ack(req, mac, &bootfile, client_conf.as_ref()).await;
            }
            _ => {
                debug!("Mengabaikan tipe DHCP: {:?}", msg_type);
            }
        }
    }
}
