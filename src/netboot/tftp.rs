use tokio::net::UdpSocket;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tracing::{info, warn, error, debug};
use std::net::SocketAddr;
use std::path::Path;
use bytes::{BytesMut, BufMut, Buf};
use socket2::{Socket, Domain, Type, Protocol};

use crate::config_manager::SharedConfig;
use crate::writeback_lifecycle::WritebackLifecycle;

const TFTP_PORT: u16 = 69;
const TFTP_OP_RRQ: u16 = 1;
const TFTP_OP_DATA: u16 = 3;
const TFTP_OP_ACK: u16 = 4;
const TFTP_OP_ERROR: u16 = 5;
const TFTP_OP_OACK: u16 = 6;
const SOCKET_BUF_SIZE: usize = 1024 * 1024;
const MAX_WINDOW: usize = 32;
const OACK_FALLBACK_TTL: Duration = Duration::from_secs(300);

fn apply_socket_buffers(sock: &Socket) {
    let _ = sock.set_recv_buffer_size(SOCKET_BUF_SIZE);
    let _ = sock.set_send_buffer_size(SOCKET_BUF_SIZE);
}

fn should_skip_oack(map: &Arc<Mutex<HashMap<IpAddr, Instant>>>, ip: IpAddr) -> bool {
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.retain(|_, t| t.elapsed() < OACK_FALLBACK_TTL);
    guard.contains_key(&ip)
}

fn mark_oack_fallback(map: &Arc<Mutex<HashMap<IpAddr, Instant>>>, ip: IpAddr) {
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(ip, Instant::now());
}

fn bind_transfer_socket(bind_ip: &str) -> std::io::Result<UdpSocket> {
    let addr: SocketAddr = format!("{}:0", bind_ip).parse().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    apply_socket_buffers(&sock);
    sock.set_nonblocking(true)?;
    sock.bind(&addr.into())?;
    UdpSocket::from_std(sock.into())
}

fn is_peer_closed(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::ConnectionAborted)
}

fn match_ack(wire: u16, last_acked: u64, last_sent: u64) -> Option<u64> {
    if last_sent < last_acked { return None; }
    for count in last_acked..=last_sent {
        if (count as u16) == wire {
            return Some(count);
        }
    }
    None
}

fn tftp_listen_ips(config: &SharedConfig) -> Vec<String> {
    let snapshot = config.read();
    let mut ips = Vec::new();
    if let Some(dhcp) = &snapshot.dhcp {
        if let Some(nics) = &dhcp.nic_ips {
            for ip in nics {
                if !ip.is_empty() && ip != "0.0.0.0" && !ips.contains(ip) {
                    ips.push(ip.clone());
                }
            }
        }
        if !dhcp.next_server.is_empty() && dhcp.next_server != "0.0.0.0" && !ips.contains(&dhcp.next_server) {
            ips.push(dhcp.next_server.clone());
        }
    }
    for ip in snapshot.server.address.as_vec() {
        if !ip.is_empty() && ip != "0.0.0.0" && !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    if ips.is_empty() {
        ips.push("0.0.0.0".to_string());
    }
    ips
}

pub struct TftpServer {
    config: SharedConfig,
    sockets: Vec<(String, Arc<UdpSocket>)>,
    lifecycle: Arc<WritebackLifecycle>,
    oack_fallback: Arc<Mutex<HashMap<IpAddr, Instant>>>,
}

impl TftpServer {
    pub async fn new(config: SharedConfig, lifecycle: Arc<WritebackLifecycle>) -> std::io::Result<Arc<Self>> {
        let ips = tftp_listen_ips(&config);
        let mut sockets = Vec::new();
        for ip in ips {
            let addr: SocketAddr = format!("{}:{}", ip, TFTP_PORT).parse().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
            let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
            sock.set_reuse_address(true)?;
            apply_socket_buffers(&sock);
            if let Err(e) = sock.bind(&addr.into()) {
                if e.kind() == std::io::ErrorKind::AddrInUse {
                    return Err(e);
                }
                warn!("Gagal bind TFTP listener di {}: {}", addr, e);
                continue;
            }
            sock.set_nonblocking(true)?;
            let socket = UdpSocket::from_std(sock.into())?;
            sockets.push((ip, Arc::new(socket)));
        }
        if sockets.is_empty() {
            let addr: SocketAddr = format!("0.0.0.0:{}", TFTP_PORT).parse().unwrap();
            let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
            sock.set_reuse_address(true)?;
            apply_socket_buffers(&sock);
            sock.bind(&addr.into())?;
            sock.set_nonblocking(true)?;
            sockets.push(("0.0.0.0".to_string(), Arc::new(UdpSocket::from_std(sock.into())?)));
        }
        Ok(Arc::new(TftpServer {
            config,
            sockets,
            lifecycle,
            oack_fallback: Arc::new(Mutex::new(HashMap::new())),
        }))
    }

    pub async fn run(self: Arc<Self>, shutdown_rx: tokio::sync::broadcast::Receiver<()>) {
        let tftp_dir = self.config.read().dhcp.as_ref()
            .map(|d| d.tftp_dir.clone())
            .unwrap_or_else(|| "pxe".to_string());
        let bind_ips: Vec<String> = self.sockets.iter().map(|(ip, _)| ip.clone()).collect();
        info!("Memulai TFTP Server listener di {}:69 (dir: {})...", bind_ips.join(", "), tftp_dir);
        let mut tasks = Vec::new();
        for (local_ip, socket) in &self.sockets {
            let local_ip = local_ip.clone();
            let socket = socket.clone();
            let config = self.config.clone();
            let lifecycle = self.lifecycle.clone();
            let oack_fallback = self.oack_fallback.clone();
            let mut shutdown_rx = shutdown_rx.resubscribe();
            tasks.push(tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                loop {
                    tokio::select! {
                        res = socket.recv_from(&mut buf) => {
                            match res {
                                Ok((len, addr)) => {
                                    let data = buf[..len].to_vec();
                                    let config = config.clone();
                                    let lifecycle = lifecycle.clone();
                                    let oack_fallback = oack_fallback.clone();
                                    let local_ip = local_ip.clone();
                                    tokio::spawn(async move {
                                        TftpServer::handle_request(config, lifecycle, data, addr, local_ip, oack_fallback).await;
                                    });
                                }
                                Err(e) => {
                                    error!("Error menerima TFTP packet di {}: {}", local_ip, e);
                                }
                            }
                        }
                        _ = shutdown_rx.recv() => {
                            info!("TFTP Server loop {} menerima sinyal shutdown, listener port 69 ditutup.", local_ip);
                            break;
                        }
                    }
                }
            }));
        }
        for task in tasks {
            let _ = task.await;
        }
    }

    async fn handle_request(config: SharedConfig, lifecycle: Arc<WritebackLifecycle>, data: Vec<u8>, addr: SocketAddr, local_ip: String, oack_fallback: Arc<Mutex<HashMap<IpAddr, Instant>>>) {
        if data.len() < 4 {
            return;
        }

        let mut buf = &data[..];
        let opcode = buf.get_u16();

        if opcode != TFTP_OP_RRQ {
            debug!("Hanya RRQ (Read Request) yang didukung. Opcode: {}", opcode);
            TftpServer::send_error(&local_ip, addr, 4, "Illegal TFTP operation.").await;
            return;
        }

        let client_ip = addr.ip().to_string();
        let snapshot = config.read().clone();
        if let Err(e) = lifecycle.fresh_boot(&snapshot, &client_ip) {
            warn!("Gagal cleanup writeback TFTP {}: {}", client_ip, e);
            TftpServer::send_error(&local_ip, addr, 2, "Writeback cleanup failed.").await;
            return;
        }

        // Parse filename
        let mut filename_bytes = Vec::new();
        while buf.has_remaining() {
            let b = buf.get_u8();
            if b == 0 { break; }
            filename_bytes.push(b);
        }
        let filename = String::from_utf8_lossy(&filename_bytes).to_string();
        
        // Parse mode
        let mut mode_bytes = Vec::new();
        while buf.has_remaining() {
            let b = buf.get_u8();
            if b == 0 { break; }
            mode_bytes.push(b);
        }
        
        // Parse options
        let mut options: Vec<(String, String)> = Vec::new();
        while buf.has_remaining() {
            let mut opt_name = Vec::new();
            while buf.has_remaining() {
                let b = buf.get_u8();
                if b == 0 { break; }
                opt_name.push(b);
            }
            if opt_name.is_empty() { break; }
            
            let mut opt_val = Vec::new();
            while buf.has_remaining() {
                let b = buf.get_u8();
                if b == 0 { break; }
                opt_val.push(b);
            }
            
            let key = String::from_utf8_lossy(&opt_name).to_lowercase();
            let val = String::from_utf8_lossy(&opt_val).to_string();
            options.push((key, val));
        }

        debug!("TFTP RRQ dari {}: meminta file '{}' ({} options)", addr, filename, options.len());

        // Path Sanitization
        if filename.contains("..") {
            warn!("TFTP Path Traversal terdeteksi dari {}", addr);
            TftpServer::send_error(&local_ip, addr, 2, "Access violation.").await;
            return;
        }

        let clean_filename = filename.replace("/", "\\");
        let base_dir_str = config.read().dhcp.as_ref().unwrap().tftp_dir.clone();
        let base_dir = Path::new(&base_dir_str);
        let full_path = base_dir.join(clean_filename);

        let file_data = match std::fs::read(&full_path) {
            Ok(data) => data,
            Err(e) => {
                warn!("TFTP File tidak ditemukan: {:?} ({})", full_path, e);
                TftpServer::send_error(&local_ip, addr, 1, "File not found.").await;
                return;
            }
        };

        debug!("Mulai transfer file {:?} ({} bytes) ke {}", full_path, file_data.len(), addr);
        TftpServer::transfer_file(addr, local_ip, file_data, options, oack_fallback).await;
    }

    async fn transfer_file(client_addr: SocketAddr, bind_ip: String, file_data: Vec<u8>, options: Vec<(String, String)>, oack_fallback: Arc<Mutex<HashMap<IpAddr, Instant>>>) {
        let socket = match bind_transfer_socket(&bind_ip) {
            Ok(s) => s,
            Err(e) => {
                error!("Gagal bind ephemeral port untuk TFTP di {}: {}", bind_ip, e);
                return;
            }
        };

        let mut blksize: usize = 512;
        let mut windowsize: usize = 1;
        let mut send_oack = false;
        let mut oack_packet = BytesMut::with_capacity(512);
        oack_packet.put_u16(TFTP_OP_OACK);

        let skip_oack = should_skip_oack(&oack_fallback, client_addr.ip());
        if skip_oack {
            debug!("TFTP {}: fallback tanpa OACK (blksize 512, windowsize 1)", client_addr);
        } else {
            for (opt, val) in options {
                if opt == "blksize" {
                    if let Ok(size) = val.parse::<usize>() {
                        blksize = size.clamp(512, 1468);
                        send_oack = true;
                        oack_packet.put_slice(b"blksize\0");
                        oack_packet.put_slice(blksize.to_string().as_bytes());
                        oack_packet.put_u8(0);
                    }
                } else if opt == "tsize" {
                    send_oack = true;
                    oack_packet.put_slice(b"tsize\0");
                    oack_packet.put_slice(file_data.len().to_string().as_bytes());
                    oack_packet.put_u8(0);
                } else if opt == "windowsize" {
                    if let Ok(size) = val.parse::<usize>() {
                        windowsize = size.clamp(1, MAX_WINDOW);
                        send_oack = true;
                        oack_packet.put_slice(b"windowsize\0");
                        oack_packet.put_slice(windowsize.to_string().as_bytes());
                        oack_packet.put_u8(0);
                    }
                }
            }
        }

        let mut recv_buf = vec![0u8; blksize + 100];

        if send_oack {
            let mut retries = 0;
            let mut acked = false;
            while retries < 3 && !acked {
                if let Err(e) = socket.send_to(&oack_packet, client_addr).await {
                    error!("Gagal mengirim TFTP OACK: {}", e);
                    return;
                }
                let timeout = tokio::time::timeout(std::time::Duration::from_secs(2), socket.recv_from(&mut recv_buf)).await;
                match timeout {
                    Ok(Ok((len, peer_addr))) => {
                        if peer_addr == client_addr && len >= 4 {
                            let ack_op = u16::from_be_bytes([recv_buf[0], recv_buf[1]]);
                            let ack_block = u16::from_be_bytes([recv_buf[2], recv_buf[3]]);
                            if ack_op == TFTP_OP_ACK && ack_block == 0 {
                                acked = true;
                            } else if ack_op == TFTP_OP_ERROR {
                                error!("TFTP client mengirim Error: kode {}", ack_block);
                                mark_oack_fallback(&oack_fallback, client_addr.ip());
                                return;
                            }
                        }
                    }
                    Ok(Err(e)) if is_peer_closed(&e) => {
                        mark_oack_fallback(&oack_fallback, client_addr.ip());
                        warn!("TFTP OACK dibatalkan: klien {} menutup port transfer ({}); percobaan berikutnya tanpa OACK", client_addr, e);
                        return;
                    }
                    Ok(Err(e)) => {
                        error!("TFTP Socket error: {}", e);
                        return;
                    }
                    Err(_) => {
                        warn!("TFTP OACK timeout, retry...");
                        retries += 1;
                    }
                }
            }
            if !acked {
                mark_oack_fallback(&oack_fallback, client_addr.ip());
                error!("TFTP transfer gagal (OACK timeout) ke {}; percobaan berikutnya tanpa OACK", client_addr);
                return;
            }
        }

        let total_blocks = if file_data.is_empty() { 1 } else { (file_data.len() + blksize - 1) / blksize } as u64;
        let mut last_acked: u64 = 0;
        let mut next_send: u64 = 1;
        let mut retries = 0;
        let mut packet = vec![0u8; blksize + 4];
        packet[0..2].copy_from_slice(&TFTP_OP_DATA.to_be_bytes());

        loop {
            while next_send <= total_blocks && next_send <= last_acked + windowsize as u64 {
                let idx = (next_send - 1) as usize;
                let start = idx * blksize;
                let end = std::cmp::min(start + blksize, file_data.len());
                let chunk = &file_data[start..end];
                let wire = (next_send & 0xFFFF) as u16;
                packet[2..4].copy_from_slice(&wire.to_be_bytes());
                packet[4..4 + chunk.len()].copy_from_slice(chunk);
                if let Err(e) = socket.send_to(&packet[..4 + chunk.len()], client_addr).await {
                    error!("Gagal mengirim TFTP DATA blok {}: {}", wire, e);
                    return;
                }
                next_send += 1;
            }

            let timeout = tokio::time::timeout(std::time::Duration::from_secs(2), socket.recv_from(&mut recv_buf)).await;
            match timeout {
                Ok(Ok((len, peer_addr))) => {
                    if peer_addr == client_addr && len >= 4 {
                        let ack_op = u16::from_be_bytes([recv_buf[0], recv_buf[1]]);
                        let ack_block = u16::from_be_bytes([recv_buf[2], recv_buf[3]]);
                        if ack_op == TFTP_OP_ACK {
                            let last_sent = next_send.saturating_sub(1);
                            if let Some(count) = match_ack(ack_block, last_acked, last_sent) {
                                if count > last_acked {
                                    last_acked = count;
                                    retries = 0;
                                }
                                if last_acked >= total_blocks {
                                    debug!("TFTP transfer selesai ke {} (Total: {} bytes)", client_addr, file_data.len());
                                    return;
                                }
                            }
                        } else if ack_op == TFTP_OP_ERROR {
                            error!("TFTP client mengirim Error: kode {}", ack_block);
                            return;
                        }
                    }
                }
                Ok(Err(e)) if is_peer_closed(&e) => {
                    warn!("TFTP transfer dihentikan: klien {} menutup port transfer ({})", client_addr, e);
                    return;
                }
                Ok(Err(e)) => {
                    error!("TFTP Socket error: {}", e);
                    return;
                }
                Err(_) => {
                    retries += 1;
                    if retries > 3 {
                        error!("TFTP transfer gagal (timeout) ke {}", client_addr);
                        return;
                    }
                    warn!("TFTP ACK timeout untuk blok {}, retry...", next_send.saturating_sub(1));
                    next_send = last_acked + 1;
                }
            }
        }
    }

    async fn send_error(bind_ip: &str, addr: SocketAddr, error_code: u16, msg: &str) {
        if let Ok(socket) = UdpSocket::bind(format!("{}:0", bind_ip)).await {
            let mut packet = BytesMut::with_capacity(100);
            packet.put_u16(TFTP_OP_ERROR);
            packet.put_u16(error_code);
            packet.put_slice(msg.as_bytes());
            packet.put_u8(0);
            
            let _ = socket.send_to(&packet, addr).await;
        }
    }
}
