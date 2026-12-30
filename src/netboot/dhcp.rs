use tokio::net::UdpSocket;
use std::sync::Arc;
use tracing::{info, warn, error, debug};
use std::net::{Ipv4Addr, SocketAddrV4, SocketAddr};
use std::collections::{HashMap, BTreeMap, HashSet};
use tokio::sync::Mutex;
use std::str::FromStr;
use socket2::{Socket, Domain, Type, Protocol};

use crate::config::ClientConfig;
use crate::config_manager::SharedConfig;

use crate::netboot::dhcp_packet::*;

fn find_free_ip(start: Ipv4Addr, end: Ipv4Addr, used: &HashSet<Ipv4Addr>) -> Option<Ipv4Addr> {
    let start_u32 = u32::from_be_bytes(start.octets());
    let end_u32 = u32::from_be_bytes(end.octets());
    if start_u32 > end_u32 {
        return None;
    }
    let mut current = start_u32;
    loop {
        let candidate = Ipv4Addr::from(current);
        if !used.contains(&candidate) {
            return Some(candidate);
        }
        if current == end_u32 {
            return None;
        }
        current += 1;
    }
}

fn pick_next_server(
    nic_ips: &[String],
    clients: &HashMap<[u8; 6], ClientConfig>,
    fallback: &str,
) -> String {
    let candidates: Vec<String> = nic_ips
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| Ipv4Addr::from_str(s).is_ok())
        .collect();
    if candidates.is_empty() {
        return fallback.trim().to_string();
    }
    candidates
        .iter()
        .min_by_key(|ip| {
            clients
                .values()
                .filter(|c| c.next_server.as_deref().map(|s| s.trim()) == Some(ip.as_str()))
                .count()
        })
        .cloned()
        .unwrap_or_else(|| fallback.trim().to_string())
}

pub struct DhcpServer {
    config: SharedConfig,
    stats: Arc<crate::stats::ServerStats>,
    socket: Arc<UdpSocket>,
    sender: Arc<UdpSocket>,
    leases: Mutex<HashMap<[u8; 6], Ipv4Addr>>,
    next_ip: Mutex<u32>,
    clients: Arc<Mutex<HashMap<[u8; 6], ClientConfig>>>,
}

fn parse_mac(mac: &str) -> Option<[u8; 6]> {
    let parts: Vec<&str> = mac.split(':').collect();
    if parts.len() != 6 { return None; }
    let mut bytes = [0u8; 6];
    for (i, p) in parts.iter().enumerate() {
        bytes[i] = u8::from_str_radix(p, 16).ok()?;
    }
    Some(bytes)
}

/// Ambil angka desimal di akhir hostname, mis. "PC-07" -> 7.
fn trailing_number(s: &str) -> Option<u32> {
    let digits: String = s
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() { None } else { digits.parse().ok() }
}

/// Hash FNV-1a 32-bit untuk kode client yang stabil dari MAC.
fn fnv1a(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h
}

/// Suffix yang divalidasi CCBootPNPX.sys: ':' di len-4 dan '0' di len-3.
fn ccboot_iqn_suffix(client: Option<&ClientConfig>) -> String {
    let code = client
        .and_then(|c| c.hostname.as_deref())
        .and_then(trailing_number)
        .or_else(|| client.map(|c| fnv1a(c.mac.as_bytes())))
        .unwrap_or(0);
    format!(":0{:02X}", (code & 0xFF) as u8)
}

fn with_ccboot_suffix(iqn: &str, client: Option<&ClientConfig>) -> String {
    let b = iqn.as_bytes();
    if b.len() >= 4 && b[b.len() - 4] == b':' && b[b.len() - 3] == b'0' {
        return iqn.to_string();
    }
    format!("{}{}", iqn, ccboot_iqn_suffix(client))
}

/// Hostname DHCP yang aman (maks 15 char, alfanumerik + '-').
fn sanitize_hostname(raw: &str) -> String {
    let out: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(15)
        .collect();
    if out.is_empty() { "PC-01".to_string() } else { out }
}

/// Hostname iBFT: suffix CCacheX hanya untuk driver CCBoot.
/// CCBootPNPX memotong di '(' untuk ComputerName; CCacheX butuh suffix utuh.
fn format_ccachex_hostname(raw: &str, client: &ClientConfig, is_super_client: bool, global_enabled: bool) -> String {
    // shortcut: manual suffix replaced; API rejects '(' in hostname.
    let base = sanitize_hostname(raw.split('(').next().unwrap_or(raw));
    if global_enabled && !is_super_client && client.driver == crate::config::BootDriver::Ccboot && client.cache_enabled {
        match crate::config::normalize_cache_size_mb(client.cache_size_mb) {
            Ok(size) => return format!("{}(1-{}-0)", base, size),
            Err(e) => warn!("CCacheX cache diabaikan untuk {}: {}", base, e),
        }
    }
    base
}

/// Memisahkan resolusi IP TFTP server (source of truth dari config.toml)
/// dan IP iSCSI target server (mendukung alokasi per-klien untuk multi-NIC / auto-balance).
pub fn resolve_boot_servers(global_next_server: &str, client: Option<&ClientConfig>) -> (String, String) {
    let tftp_server_ip_str = if global_next_server.trim().is_empty() {
        "127.0.0.1".to_string()
    } else {
        global_next_server.trim().to_string()
    };
    let iscsi_server_str = client
        .and_then(|c| c.next_server.as_ref())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| tftp_server_ip_str.clone());

    (tftp_server_ip_str, iscsi_server_str)
}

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

    async fn allocate_ip(&self, mac: &[u8; 6], client_conf: Option<&ClientConfig>) -> Ipv4Addr {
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

    async fn handle_packet(&self, req: DhcpPacket, _src_addr: SocketAddr) {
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
                self.send_offer(req, mac, bootfile, client_conf.as_ref()).await;
            }
            DhcpMessageType::Request => {
                self.send_ack(req, mac, bootfile, client_conf.as_ref()).await;
            }
            _ => {
                debug!("Mengabaikan tipe DHCP: {:?}", msg_type);
            }
        }
    }

    async fn send_offer(&self, req: DhcpPacket, mac: [u8; 6], bootfile: String, client_conf: Option<&ClientConfig>) {
        let yiaddr = self.allocate_ip(&mac, client_conf).await;
        self.send_reply(req, mac, DhcpMessageType::Offer, yiaddr, bootfile, client_conf.cloned()).await;
    }

    async fn send_ack(&self, req: DhcpPacket, mac: [u8; 6], bootfile: String, client_conf: Option<&ClientConfig>) {
        let yiaddr = self.allocate_ip(&mac, client_conf).await;
        self.send_reply(req, mac, DhcpMessageType::Ack, yiaddr, bootfile, client_conf.cloned()).await;
    }

    async fn send_reply(&self, req: DhcpPacket, _mac: [u8; 6], msg_type: DhcpMessageType, yiaddr: Ipv4Addr, bootfile: String, client_conf: Option<ClientConfig>) {
        let mut file_buf = [0u8; 128];
        let bytes = bootfile.as_bytes();
        let len = std::cmp::min(bytes.len(), 127);
        file_buf[..len].copy_from_slice(&bytes[..len]);

        let global_next = self.config.read().dhcp.as_ref().map(|d| d.next_server.clone()).unwrap_or_default();
        let (tftp_server_ip_str, iscsi_server_str) = resolve_boot_servers(&global_next, client_conf.as_ref());
        let tftp_server_ip = Ipv4Addr::from_str(&tftp_server_ip_str).unwrap_or(Ipv4Addr::UNSPECIFIED);
        // TFTP Server IP — Source of truth harus selalu dari [dhcp].next_server di config.toml
        let tftp_server_ip_str = self.config.read().dhcp.as_ref()
            .map(|d| d.next_server.clone())
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let tftp_server_ip = Ipv4Addr::from_str(&tftp_server_ip_str).unwrap_or(Ipv4Addr::UNSPECIFIED);

        // iSCSI Target Server IP — Boleh dialokasikan per-klien (misal multi-NIC / auto-allocating boot server),
        // atau fallback ke tftp_server_ip_str jika klien tidak mengatur next_server khusus.
        let iscsi_server_str = client_conf.as_ref()
            .and_then(|c| c.next_server.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| tftp_server_ip_str.clone());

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

        let router_str = client_conf.as_ref()
            .and_then(|c| c.gateway.clone())
            .unwrap_or_else(|| self.config.read().dhcp.as_ref().unwrap().router.clone());
        let router = Ipv4Addr::from_str(&router_str).unwrap_or(Ipv4Addr::UNSPECIFIED);
        if router != Ipv4Addr::UNSPECIFIED {
            resp.options.insert(3, router.octets().to_vec());
        }

        let is_super_client = self.config.read().windows.as_ref().map_or(false, |w| {
            !w.super_client_ip.is_empty() && (
                w.super_client_ip == yiaddr.to_string()
                || client_conf.as_ref().map_or(false, |c| c.ip == w.super_client_ip)
            )
        });
        if is_super_client && client_conf.as_ref().map_or(false, |c| c.cache_enabled) {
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

        let dns_str = client_conf.as_ref()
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
        let image_name = client_conf.as_ref()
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
        let iscsi_iqn = with_ccboot_suffix(&iscsi_iqn_base, client_conf.as_ref());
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

        if let Err(e) = self.sender.send_to(&packet, dest).await {
            error!("Gagal mengirim DHCP Reply ke {}: {}", dest, e);
        } else {
            // Also send to global broadcast as fallback (for multi-homed setups)
            let backup_dest = SocketAddrV4::new(Ipv4Addr::BROADCAST, DHCP_CLIENT_PORT);
            if dest.ip() != &Ipv4Addr::BROADCAST {
                let _ = self.sender.send_to(&packet, backup_dest).await;
            }
            // info!("Sukses mengirim {:?} ke {} (Bootfile: {})", msg_type, dest, bootfile);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_has_colon_zero_at_required_positions() {
        let iqn = with_ccboot_suffix("iqn.2024-01.com.tmdebug:windows_10", None);
        let b = iqn.as_bytes();
        assert_eq!(b[b.len() - 4], b':');
        assert_eq!(b[b.len() - 3], b'0');
    }

    #[test]
    fn suffix_is_not_applied_twice() {
        let once = with_ccboot_suffix("iqn.2024-01.com.tmdebug:windows_10", None);
        let twice = with_ccboot_suffix(&once, None);
        assert_eq!(once, twice);
    }

    #[test]
    fn hostname_is_sanitized_and_nonempty() {
        assert_eq!(sanitize_hostname("PC 01/abc"), "PC01abc");
        assert!(!sanitize_hostname("").is_empty());
        assert!(sanitize_hostname("abcdefghijklmnopqrstuvwxyz").len() <= 15);
    }

    fn test_client(driver: crate::config::BootDriver, enabled: bool, size: u32) -> ClientConfig {
        ClientConfig {
            mac: "00:11:22:33:44:55".to_string(),
            ip: "192.168.1.101".to_string(),
            hostname: Some("PC-01".to_string()),
            gateway: None,
            dns: None,
            pxe: None,
            bootfile_uefi: None,
            bootfile_legacy: None,
            bootfile_ipxe: None,
            next_server: None,
            image_manager: None,
            driver,
            cache_enabled: enabled,
            cache_size_mb: size,
            rename_boot: false,
        }
    }

    #[test]
    fn hostname_native_unchanged() {
        let c = test_client(crate::config::BootDriver::Native, true, 2048);
        assert_eq!(format_ccachex_hostname("PC 01/abc", &c, false, true), "PC01abc");
    }

    #[test]
    fn hostname_ccboot_cache_auto() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 0);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01(1-0-0)");
    }

    #[test]
    fn hostname_ccboot_cache_fixed() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01(1-2048-0)");
    }

    #[test]
    fn hostname_ccboot_cache_off() {
        let c = test_client(crate::config::BootDriver::Ccboot, false, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01");
    }

    #[test]
    fn hostname_ccboot_super_client_disables_cache() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, true, true), "PC-01");
    }

    #[test]
    fn hostname_global_cache_off() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 2048);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, false), "PC-01");
    }

    #[test]
    fn hostname_strips_manual_suffix() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 1024);
        assert_eq!(format_ccachex_hostname("PC-01(1-2048-0)", &c, false, true), "PC-01(1-1024-0)");
    }

    #[test]
    fn hostname_invalid_size_disables_cache() {
        let c = test_client(crate::config::BootDriver::Ccboot, true, 33);
        assert_eq!(format_ccachex_hostname("PC-01", &c, false, true), "PC-01");
    }

    #[test]
    fn test_resolve_boot_servers_separation() {
        let mut client = test_client(crate::config::BootDriver::Native, false, 0);
        client.next_server = Some("10.10.10.12".to_string());

        let (tftp, iscsi) = resolve_boot_servers("10.10.10.10", Some(&client));
        assert_eq!(tftp, "10.10.10.10", "TFTP must strictly use global DHCP/TFTP server IP");
        assert_eq!(iscsi, "10.10.10.12", "iSCSI target can use client-specific multi-NIC IP");

        let (tftp_fallback, iscsi_fallback) = resolve_boot_servers("10.10.10.10", None);
        assert_eq!(tftp_fallback, "10.10.10.10");
        assert_eq!(iscsi_fallback, "10.10.10.10");
    }
    #[test]
    fn auto_next_server_uses_least_used_nic_ip() {
        let nic_ips = vec!["10.10.10.10".to_string(), "10.10.10.11".to_string()];
        let mut clients = HashMap::new();
        let mut a = test_client(crate::config::BootDriver::Native, false, 0);
        a.next_server = Some("10.10.10.10".to_string());
        clients.insert([1u8; 6], a);
        assert_eq!(pick_next_server(&nic_ips, &clients, "10.10.10.25"), "10.10.10.11");

        let mut b = test_client(crate::config::BootDriver::Native, false, 0);
        b.next_server = Some("10.10.10.11".to_string());
        clients.insert([2u8; 6], b);
        assert_eq!(pick_next_server(&nic_ips, &clients, "10.10.10.25"), "10.10.10.10");

        let empty: Vec<String> = Vec::new();
        assert_eq!(pick_next_server(&empty, &clients, "10.10.10.25"), "10.10.10.25");
    }

    #[test]
    fn find_free_ip_skips_used_and_respects_end() {
        let start = Ipv4Addr::new(10, 10, 10, 30);
        let end = Ipv4Addr::new(10, 10, 10, 31);
        let mut used = HashSet::new();
        used.insert(Ipv4Addr::new(10, 10, 10, 30));
        assert_eq!(find_free_ip(start, end, &used), Some(Ipv4Addr::new(10, 10, 10, 31)));
        used.insert(Ipv4Addr::new(10, 10, 10, 31));
        assert_eq!(find_free_ip(start, end, &used), None);
    }

}
