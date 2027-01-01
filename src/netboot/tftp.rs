use tokio::net::UdpSocket;
use std::sync::Arc;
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

mod helpers;
mod request;
mod transfer;
use helpers::*;

pub struct TftpServer {
    config: SharedConfig,
    sockets: Vec<(String, Arc<UdpSocket>)>,
    lifecycle: Arc<WritebackLifecycle>,
}

impl TftpServer {
    pub async fn new(config: SharedConfig, lifecycle: Arc<WritebackLifecycle>) -> std::io::Result<Arc<Self>> {
        let plan = crate::netboot::bind_plan::plan_tftp_bind(&config.read());
        if plan.wildcard {
            warn!("TFTP: tidak ada IP interface eksplisit; menggunakan fallback 0.0.0.0:69.");
        }
        let mut sockets = Vec::new();
        for ip in plan.ips {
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
            warn!("TFTP: semua bind IP eksplisit gagal; fallback ke 0.0.0.0:69.");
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
        }))
    }

    pub fn bound_ips(&self) -> Vec<String> {
        self.sockets.iter().map(|(ip, _)| ip.clone()).collect()
    }

    pub async fn run(self: Arc<Self>, shutdown_rx: tokio::sync::broadcast::Receiver<()>) {
        let tftp_dir = self.config.read().dhcp.as_ref()
            .map(|d| d.tftp_dir.clone())
            .unwrap_or_else(|| "pxe".to_string());
        let bind_ips = self.bound_ips();
        info!("TFTP listener: udp://{}:69 (dir: {})", bind_ips.join(", "), tftp_dir);
        let mut tasks = Vec::new();
        for (local_ip, socket) in &self.sockets {
            let local_ip = local_ip.clone();
            let socket = socket.clone();
            let config = self.config.clone();
            let lifecycle = self.lifecycle.clone();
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
                                    let local_ip = local_ip.clone();
                                    tokio::spawn(async move {
                                        TftpServer::handle_request(config, lifecycle, data, addr, local_ip).await;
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
}
