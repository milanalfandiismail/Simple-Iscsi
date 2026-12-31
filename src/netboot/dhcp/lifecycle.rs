use super::*;

impl DhcpServer {
    pub async fn new(
        config: SharedConfig,
        stats: Arc<crate::stats::ServerStats>,
        mut shutdown_rx: tokio::sync::broadcast::Receiver<()>,
    ) -> std::io::Result<Arc<Self>> {
        let current_config = config.read();
        let addr: std::net::SocketAddr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DHCP_SERVER_PORT).into();
        
        // Receiver socket dengan SO_REUSEADDR & BROADCAST
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        sock.set_reuse_address(true)?;
        sock.set_broadcast(true)?;
        apply_socket_buffers(&sock);
        sock.bind(&addr.into())?;
        sock.set_nonblocking(true)?;
        let socket = UdpSocket::from_std(sock.into())?;
        let socket_arc = Arc::new(socket);

        // Dedicated sender socket dengan SO_REUSEADDR & BROADCAST
        let server_addr = Ipv4Addr::from_str(&current_config.server.address.as_vec().first().cloned().unwrap_or_default())
            .unwrap_or(Ipv4Addr::UNSPECIFIED);

        let sender = if server_addr.is_unspecified() {
            info!("DHCP Server: Alamat server 0.0.0.0. Menggunakan receiver socket untuk sender.");
            socket_arc.clone()
        } else {
            let sock2 = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
            sock2.set_reuse_address(true)?;
            sock2.set_broadcast(true)?;
            apply_socket_buffers(&sock2);
            let sender_addr: std::net::SocketAddr = SocketAddrV4::new(server_addr, DHCP_SERVER_PORT).into();
            match sock2.bind(&sender_addr.into()) {
                Ok(_) => {
                    sock2.set_nonblocking(true)?;
                    let s = UdpSocket::from_std(sock2.into())?;
                    info!("Sender DHCP socket berhasil di-bind ke {}:{}", server_addr, DHCP_SERVER_PORT);
                    Arc::new(s)
                }
                Err(e) => {
                    warn!("Gagal bind dedicated DHCP sender socket ({}:{}): {}. Fallback ke receiver socket.", server_addr, DHCP_SERVER_PORT, e);
                    socket_arc.clone()
                }
            }
        };

        // Parse IPs
        let start_ip = Ipv4Addr::from_str(&current_config.dhcp.as_ref().unwrap().start_ip).unwrap_or(Ipv4Addr::new(10, 10, 10, 100));
        let start_ip_u32 = u32::from_be_bytes(start_ip.octets());

        // Load clients.toml
        let mut clients_map = HashMap::new();
        if let Ok(loaded_clients) = crate::config::load_clients("clients.toml") {
            for (_, c) in loaded_clients {
                if let Some(mac_bytes) = parse_mac(&c.mac) {
                    clients_map.insert(mac_bytes, c);
                }
            }
        }

        // Pertahankan lease dari stats yang sudah ada antar restart
        let mut leases_map = HashMap::new();
        for entry in stats.dhcp_leases.iter() {
            if let Some(mac_bytes) = parse_mac(entry.key()) {
                if let Ok(ip) = Ipv4Addr::from_str(entry.value()) {
                    leases_map.insert(mac_bytes, ip);
                }
            }
        }

        let clients_arc = Arc::new(Mutex::new(clients_map));
        let server = Arc::new(DhcpServer {
            config,
            stats,
            socket: socket_arc,
            sender,
            leases: Mutex::new(leases_map),
            next_ip: Mutex::new(start_ip_u32),
            clients: Arc::clone(&clients_arc),
        });

        // Spawn clients.toml watcher; hanya pegang Arc<clients> (bukan socket)
        {
            tokio::spawn(async move {
                let mut last_mtime = std::fs::metadata("clients.toml").and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(3));
                loop {
                    tokio::select! {
                        _ = interval.tick() => {
                            let current_mtime = std::fs::metadata("clients.toml").and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                            if current_mtime != last_mtime {
                                let new_map_opt = match crate::config::load_clients("clients.toml") {
                                    Ok(loaded_clients) => {
                                        let mut new_map = HashMap::new();
                                        for (_, c) in loaded_clients {
                                            if let Some(mac_bytes) = parse_mac(&c.mac) {
                                                new_map.insert(mac_bytes, c);
                                            }
                                        }
                                        Some(new_map)
                                    }
                                    Err(_) => None,
                                };

                                if let Some(new_map) = new_map_opt {
                                    *clients_arc.lock().await = new_map;
                                    info!("DhcpServer: clients.toml berhasil di-reload otomatis.");
                                }
                                last_mtime = current_mtime;
                            }
                        }
                        _ = shutdown_rx.recv() => {
                            debug!("DhcpServer: clients.toml watcher task berhenti.");
                            break;
                        }
                    }
                }
            });
        }

        Ok(server)
    }

    pub(super) async fn allocate_ip(&self, mac: &[u8; 6], client_conf: Option<&ClientConfig>) -> Ipv4Addr {
        if let Some(c) = client_conf {
            let static_ip_str = &c.ip;
            if let Ok(ip) = Ipv4Addr::from_str(static_ip_str) {
                return ip;
            } else {
                warn!("IP statis tidak valid di clients.toml untuk MAC: {:?}", mac);
            }
        }

        let mut leases = self.leases.lock().await;
        if let Some(ip) = leases.get(mac) {
            return *ip;
        }

        let mut next = self.next_ip.lock().await;
        let ip = Ipv4Addr::from(*next);
        *next += 1;
        
        leases.insert(*mac, ip);

        let mac_str = format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
        self.stats.dhcp_leases.insert(mac_str, ip.to_string());

        ip
    }

    pub async fn run(self: Arc<Self>, mut shutdown_rx: tokio::sync::broadcast::Receiver<()>) {
        info!("Memulai DHCP Server listener di 0.0.0.0:67...");
        let mut buf = [0u8; 2048];
        
        loop {
            tokio::select! {
                res = self.socket.recv_from(&mut buf) => {
                    match res {
                        Ok((len, addr)) => {
                            if let Some(packet) = DhcpPacket::parse(&buf[..len]) {
                                self.handle_packet(packet, addr).await;
                            }
                        }
                        Err(e) => {
                            error!("Error menerima DHCP packet: {}", e);
                        }
                    }
                }
                _ = shutdown_rx.recv() => {
                    info!("DHCP Server loop menerima sinyal shutdown, listener port 67 ditutup.");
                    break;
                }
            }
        }
    }

    pub(super) async fn send_offer(&self, req: DhcpPacket, mac: [u8; 6], bootfile: &str, client_conf: Option<&ClientConfig>) {
        let yiaddr = self.allocate_ip(&mac, client_conf).await;
        self.send_reply(req, mac, DhcpMessageType::Offer, yiaddr, bootfile, client_conf).await;
    }

    pub(super) async fn send_ack(&self, req: DhcpPacket, mac: [u8; 6], bootfile: &str, client_conf: Option<&ClientConfig>) {
        let yiaddr = self.allocate_ip(&mac, client_conf).await;
        self.send_reply(req, mac, DhcpMessageType::Ack, yiaddr, bootfile, client_conf).await;
    }

}
