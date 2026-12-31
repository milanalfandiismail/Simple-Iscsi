use super::*;

impl DhcpServer {
    pub(super) async fn send_reply(&self, req: DhcpPacket, _mac: [u8; 6], msg_type: DhcpMessageType, yiaddr: Ipv4Addr, bootfile: &str, client_conf: Option<&ClientConfig>) {
        let mut file_buf = [0u8; 128];
        let bytes = bootfile.as_bytes();
        let len = std::cmp::min(bytes.len(), 127);
        file_buf[..len].copy_from_slice(&bytes[..len]);

        let global_next = self.config.read().dhcp.as_ref().map(|d| d.next_server.clone()).unwrap_or_default();
        let (tftp_server_ip_str, iscsi_server_str) = resolve_boot_servers(&global_next, client_conf);
        let tftp_server_ip = Ipv4Addr::from_str(&tftp_server_ip_str).unwrap_or(Ipv4Addr::UNSPECIFIED);

        let mut resp = DhcpPacket {
            op: 2, // Reply
            htype: req.htype,
            hlen: req.hlen,
            hops: 0,
            xid: req.xid,
            secs: 0,
            flags: req.flags,
            ciaddr: req.ciaddr,
            yiaddr,
            siaddr: tftp_server_ip,
            giaddr: req.giaddr,
            chaddr: req.chaddr,
            sname: [0u8; 64],
            file: file_buf,
            options: BTreeMap::new(),
        };

        resp.options.insert(53, vec![msg_type.clone() as u8]);

        // Option 54: Server Identifier — IP DHCP server
        let dhcp_server_ip = {
            let ip = Ipv4Addr::from_str(&self.config.read().server.address.as_vec().first().cloned().unwrap_or_default()).unwrap_or(Ipv4Addr::UNSPECIFIED);
            if ip.is_unspecified() {
                tftp_server_ip
            } else {
                ip
            }
        };
        resp.options.insert(54, dhcp_server_ip.octets().to_vec());

        // Option 93: Echo-back Client System Architecture (required by EDK2 UEFI)
        if let Some(arch_data) = req.options.get(&93) {
            resp.options.insert(93, arch_data.clone());
        }

        let subnet_str = self.config.read().dhcp.as_ref().unwrap().subnet_mask.clone();
        let subnet = Ipv4Addr::from_str(&subnet_str).unwrap_or(Ipv4Addr::new(255, 255, 255, 0));
        resp.options.insert(1, subnet.octets().to_vec());

        let router_str = client_conf
            .and_then(|c| c.gateway.clone())
            .unwrap_or_else(|| self.config.read().dhcp.as_ref().unwrap().router.clone());
        let router = Ipv4Addr::from_str(&router_str).unwrap_or(Ipv4Addr::UNSPECIFIED);
        if router != Ipv4Addr::UNSPECIFIED {
            resp.options.insert(3, router.octets().to_vec());
        }

        let is_super_client = self.config.read().windows.as_ref().map_or(false, |w| {
            !w.super_client_ip.is_empty() && (
                w.super_client_ip == yiaddr.to_string()
                || client_conf.map_or(false, |c| c.ip == w.super_client_ip)
            )
        });
        if is_super_client && client_conf.map_or(false, |c| c.cache_enabled) {
            info!("Super Client terdeteksi untuk IP {} — CCacheX client cache dinonaktifkan otomatis (direct I/O)", yiaddr);
        }

        let hostname = client_conf
            .as_ref()
            .and_then(|c| c.hostname.as_deref().map(|h| format_ccachex_hostname(h, c, is_super_client, self.config.read().windows.as_ref().map_or(false, |w| w.client_cache_enabled))))
            .unwrap_or_else(|| {
                let code = client_conf
                    .as_ref()
                    .map(|c| fnv1a(c.mac.as_bytes()) & 0xFF)
                    .unwrap_or(1);
                format!("PC-{:02}", code)
            });
        resp.options.insert(12, hostname.as_bytes().to_vec());

        let dns_str = client_conf
            .and_then(|c| c.dns.clone())
            .unwrap_or_else(|| self.config.read().dhcp.as_ref().unwrap().dns.clone());
        let dns = Ipv4Addr::from_str(&dns_str).unwrap_or(Ipv4Addr::UNSPECIFIED);
        if dns != Ipv4Addr::UNSPECIFIED {
            resp.options.insert(6, dns.octets().to_vec());
        }

        // Lease time: 86400 detik (24 jam)
        resp.options.insert(51, 86400u32.to_be_bytes().to_vec());
        // Renewal time (T1): 43200 (12 jam)
        resp.options.insert(58, 43200u32.to_be_bytes().to_vec());
        // Rebinding time (T2): 75600 (21 jam)
        resp.options.insert(59, 75600u32.to_be_bytes().to_vec());

        let mut bootfile_vec = bootfile.as_bytes().to_vec();
        bootfile_vec.push(0);
        resp.options.insert(67, bootfile_vec);

        // Option 66: TFTP Server Name / IP (selalu mengacu ke server TFTP terpusat)
        let mut tftp_server_bytes = tftp_server_ip_str.as_bytes().to_vec();
        tftp_server_bytes.push(0);
        resp.options.insert(66, tftp_server_bytes);

        // Option 168: iSCSI Target IP (mendukung alokasi IP per-klien / multi-NIC)
        resp.options.insert(168, iscsi_server_str.as_bytes().to_vec());

        // Option 169: iSCSI Target IQN (iPXE reads as ${169})
        let image_name = client_conf
            .and_then(|c| c.image_manager.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                self.config.read().image_manager.as_ref()
                    .and_then(|m| m.keys().next())
                    .cloned()
                    .unwrap_or_else(|| "windows_10".to_string())
            });
        let iscsi_iqn_base = if let Some(ref win) = self.config.read().windows {
            format!("{}{}", win.target_iqn_prefix, image_name)
        } else {
            image_name.clone()
        };
        // CCBootPNPX.sys memvalidasi s[len-4]==':' dan s[len-3]=='0'.
        let iscsi_iqn = with_ccboot_suffix(&iscsi_iqn_base, client_conf);
        resp.options.insert(169, iscsi_iqn.as_bytes().to_vec());

        // Option 17: Root-Path (RFC 4173 iSCSI root path standard with configured port)
        let server_port = self.config.read().server.port;
        let root_path = format!("iscsi:{}::{}::{}", iscsi_server_str, server_port, iscsi_iqn);
        resp.options.insert(17, root_path.as_bytes().to_vec());

        // Option 170: GameDisk Root-Path (RFC 4173 URI for secondary/game drive)
        if !self.config.read().gamedisk.is_empty() {
            let gd_iqn = &self.config.read().gamedisk_target.target_iqn;
            if !gd_iqn.is_empty() {
                let gd_root_path = format!("iscsi:{}::{}::{}", iscsi_server_str, server_port, gd_iqn);
                resp.options.insert(170, gd_root_path.as_bytes().to_vec());
            }
        }

        let is_broadcast = (req.flags & 0x8000) != 0;
        let packet = resp.serialize();

        // Hex dump first 48 bytes of packet for debugging
        // let hex_dump: String = packet.iter().take(48).enumerate().map(|(i, b)| {
        //     format!("{:02x}{}", b, if (i + 1) % 16 == 0 { "\n" } else { " " })
        // }).collect();
        // info!("DHCP {:?} packet hex dump (first 48 bytes):\n{}", msg_type, hex_dump);

        let server_ip = Ipv4Addr::from_str(&self.config.read().dhcp.as_ref().unwrap().next_server).unwrap_or(Ipv4Addr::UNSPECIFIED);
        let subnet = Ipv4Addr::from_str(&self.config.read().dhcp.as_ref().unwrap().subnet_mask).unwrap_or(Ipv4Addr::new(255, 255, 255, 0));
        
        // Calculate Subnet Broadcast Address (e.g., 10.10.10.255)
        let s_oct = server_ip.octets();
        let m_oct = subnet.octets();
        let broadcast_ip = Ipv4Addr::new(
            s_oct[0] | (!m_oct[0]),
            s_oct[1] | (!m_oct[1]),
            s_oct[2] | (!m_oct[2]),
            s_oct[3] | (!m_oct[3]),
        );

        let dest = if is_broadcast {
            SocketAddrV4::new(broadcast_ip, DHCP_CLIENT_PORT)
        } else {
            if req.giaddr != Ipv4Addr::UNSPECIFIED {
                SocketAddrV4::new(req.giaddr, DHCP_SERVER_PORT)
            } else {
                SocketAddrV4::new(yiaddr, DHCP_CLIENT_PORT)
            }
        };

        let backup_dest = SocketAddrV4::new(Ipv4Addr::BROADCAST, DHCP_CLIENT_PORT);
        match self.sender.try_send_to(&packet, dest.into()) {
            Ok(_) => {
                if dest.ip() != &Ipv4Addr::BROADCAST {
                    let _ = self.sender.try_send_to(&packet, backup_dest.into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                let sender = Arc::clone(&self.sender);
                tokio::spawn(async move {
                    if let Err(e) = sender.send_to(&packet, dest).await {
                        error!("Gagal mengirim DHCP Reply ke {}: {}", dest, e);
                    } else if dest.ip() != &Ipv4Addr::BROADCAST {
                        let _ = sender.send_to(&packet, backup_dest).await;
                    }
                });
            }
            Err(e) => error!("Gagal mengirim DHCP Reply ke {}: {}", dest, e),
        }
    }
}
