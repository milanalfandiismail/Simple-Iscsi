use tokio::net::TcpSocket;
use tracing::{info, error};
use std::sync::Arc;
use crate::backend::Backend;
use crate::session::Session;
use crate::config_manager::SharedConfig;
use crate::stats::ServerStats;
use crate::writeback_lifecycle::WritebackLifecycle;
use std::collections::HashMap;

#[cfg(windows)]
unsafe fn tune_tcp_socket(raw_socket: usize) {
    use std::ffi::c_void;
    extern "system" {
        fn WSAIoctl(s: usize, dwIoControlCode: u32, lpvInBuffer: *mut c_void, cbInBuffer: u32, lpvOutBuffer: *mut c_void, cbOutBuffer: u32, lpcbBytesReturned: *mut u32, lpOverlapped: *mut c_void, lpCompletionRoutine: *mut c_void) -> i32;
    }
    let mut ack: u8 = 1;
    let mut ret = 0u32;
    let _ = WSAIoctl(raw_socket, 0x58000017, &mut ack as *mut u8 as *mut c_void, 1, std::ptr::null_mut(), 0, &mut ret, std::ptr::null_mut(), std::ptr::null_mut());
    let mut level: i32 = 2;
    let _ = WSAIoctl(raw_socket, 0x58000016, &mut level as *mut i32 as *mut c_void, 4, std::ptr::null_mut(), 0, &mut ret, std::ptr::null_mut(), std::ptr::null_mut());
}

pub async fn start_server(
    config: SharedConfig,
    gamedisk_backends: Arc<std::sync::RwLock<HashMap<u8, Arc<Backend>>>>,
    stats: Arc<ServerStats>,
    lifecycle: Arc<WritebackLifecycle>,
    mut shutdown_rx: tokio::sync::broadcast::Receiver<()>,
) -> Result<(), Box<dyn std::error::Error>> {
    let current_config = config.read();
    let addrs = current_config.server.address.as_vec();
    let port = current_config.server.port;
    
    let mut handles = Vec::new();

    for addr in addrs {
        let bind_addr: std::net::SocketAddr = match format!("{}:{}", addr, port).parse() {
            Ok(sa) => sa,
            Err(e) => {
                error!("Format alamat bind tidak valid: {}", e);
                return Err(Box::new(e));
            }
        };

        let socket = if bind_addr.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };

        socket.set_reuseaddr(true)?;

        if let Err(e) = socket.bind(bind_addr) {
            error!("Gagal bind ke {}: {}", bind_addr, e);
            return Err(Box::new(e));
        }

        let listener = match socket.listen(1024) {
            Ok(l) => l,
            Err(e) => {
                error!("Gagal listen pada socket: {}", e);
                return Err(Box::new(e));
            }
        };
        info!("Server iSCSI berjalan di: iSCSI://{}", bind_addr);

        let gamedisk_backends_clone = Arc::clone(&gamedisk_backends);
        let config_clone = config.clone();
        let stats_clone = Arc::clone(&stats);
        let lifecycle_clone = Arc::clone(&lifecycle);
        let mut listener_shutdown = shutdown_rx.resubscribe();

        let handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    accept_res = listener.accept() => {
                        let (stream, peer) = match accept_res {
                            Ok(conn) => conn,
                            Err(e) => {
                                error!("Gagal menerima koneksi TCP masuk di {}: {}", bind_addr, e);
                                continue;
                            }
                        };

                        stats_clone.total_connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

                        if let Err(e) = stream.set_nodelay(true) {
                            error!("Gagal mengaktifkan TCP_NODELAY untuk {}: {}", peer, e);
                        }

                        #[cfg(windows)]
                        {
                            use std::os::windows::io::{AsRawSocket, FromRawSocket};
                            let raw_socket = stream.as_raw_socket();
                            unsafe {
                                let socket = socket2::Socket::from_raw_socket(raw_socket);
                                let keepalive = socket2::TcpKeepalive::new()
                                    .with_time(std::time::Duration::from_secs(5))
                                    .with_interval(std::time::Duration::from_secs(2));
                                let _ = socket.set_tcp_keepalive(&keepalive);
                                let _ = socket.set_send_buffer_size(8 * 1024 * 1024);
                                let _ = socket.set_recv_buffer_size(8 * 1024 * 1024);
                                tune_tcp_socket(raw_socket as usize);
                                std::mem::forget(socket);
                            }
                        }

                        let session_gamedisk = Arc::clone(&gamedisk_backends_clone);
                        let session_config = config_clone.clone();
                        let session_stats = Arc::clone(&stats_clone);
                        let session_lifecycle = Arc::clone(&lifecycle_clone);

                        tokio::spawn(async move {
                            let session = Session::new(
                                stream,
                                peer.ip(),
                                session_gamedisk,
                                session_config,
                                session_stats,
                                session_lifecycle,
                            );
                            
                            if let Err(e) = session.run().await {
                                error!("Sesi iSCSI client {} terputus dengan error: {}", peer.ip(), e);
                            } else {
                                info!("Sesi iSCSI client {} ditutup dengan normal.", peer.ip());
                            }
                        });
                    }
                    _ = listener_shutdown.recv() => {
                        info!("iSCSI listener di {} menerima sinyal shutdown, listener port ditutup.", bind_addr);
                        break;
                    }
                }
            }
        });
        handles.push(handle);
    }

    let _ = shutdown_rx.recv().await;
    info!("iSCSI server daemon menerima sinyal shutdown.");
    for handle in &handles {
        handle.abort();
    }

    Ok(())
}
