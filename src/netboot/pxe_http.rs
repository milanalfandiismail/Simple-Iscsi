use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tracing::{error, info};

use crate::config::load_clients;
use crate::config_manager::SharedConfig;
use crate::pxe_rename::{handle_pxe_get, handle_rename_get, normalize_mac, DEFAULT_RENAME_BOOT_PORT};
use crate::writeback_lifecycle::WritebackLifecycle;

pub fn pxe_http_port(config: &SharedConfig) -> u16 {
    config
        .read()
        .dhcp
        .as_ref()
        .map(|d| d.pxe_http_port)
        .filter(|p| *p > 0)
        .unwrap_or(DEFAULT_RENAME_BOOT_PORT)
}

fn client_ip_for_mac(clients_path: &str, mac: &str) -> Option<String> {
    let clients = load_clients(clients_path).ok()?;
    let target = normalize_mac(mac);
    clients
        .iter()
        .find(|(k, _)| normalize_mac(k) == target)
        .map(|(_, c)| c.ip.clone())
}

pub fn route_request(
    target: &str,
    config: &SharedConfig,
    clients_path: &str,
    lifecycle: &WritebackLifecycle,
) -> (u16, &'static str, String) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let port = pxe_http_port(config);
    match path {
        "/pxe" => {
            let mac = parse_query_mac(query);
            if let Some(ip) = client_ip_for_mac(clients_path, &mac) {
                let snapshot = config.read().clone();
                if let Err(e) = lifecycle.fresh_boot(&snapshot, &ip) {
                    return (
                        503,
                        "text/plain; charset=utf-8",
                        format!("Gagal hapus writeback klien {}: {}\n", ip, e),
                    );
                }
            }
            (200, "text/plain; charset=utf-8", handle_pxe_get(query, clients_path, port))
        }
        "/rename" => (200, "text/plain; charset=utf-8", handle_rename_get(query, clients_path, port)),
        _ => (404, "text/plain; charset=utf-8", "Not Found".to_string()),
    }
}

fn parse_query_mac(query: &str) -> String {
    let q = crate::pxe_rename::parse_query(query);
    normalize_mac(q.get("mac").map(String::as_str).unwrap_or(""))
}

fn build_response(status: u16, content_type: &str, body: String) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "Bad Request",
    };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status, reason, content_type, body.len()
    );
    let mut out = head.into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

async fn handle_client(
    mut socket: TcpStream,
    config: SharedConfig,
    clients_path: String,
    lifecycle: Arc<WritebackLifecycle>,
) {
    let mut buf = vec![0u8; 8192];
    let mut len = 0usize;
    while len < buf.len() {
        match tokio::time::timeout(
            std::time::Duration::from_secs(5),
            socket.read(&mut buf[len..]),
        )
        .await
        {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(n)) => {
                len += n;
                if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Ok(Err(_)) => return,
        }
    }
    if len == 0 {
        return;
    }
    let request = String::from_utf8_lossy(&buf[..len]);
    let line = request.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let response = if method == "GET" {
        let (status, ctype, body) = route_request(target, &config, &clients_path, lifecycle.as_ref());
        build_response(status, ctype, body)
    } else {
        build_response(400, "text/plain; charset=utf-8", "Bad Request".to_string())
    };
    let _ = socket.write_all(&response).await;
    let _ = socket.flush().await;
}

pub async fn run(
    listener: TcpListener,
    config: SharedConfig,
    clients_path: String,
    lifecycle: Arc<WritebackLifecycle>,
    mut shutdown_rx: broadcast::Receiver<()>,
) {
    loop {
        tokio::select! {
            _ = shutdown_rx.recv() => break,
            accepted = listener.accept() => match accepted {
                Ok((socket, _)) => {
                    let cfg = config.clone();
                    let path = clients_path.clone();
                    let lc = lifecycle.clone();
                    tokio::spawn(async move {
                        handle_client(socket, cfg, path, lc).await;
                    });
                }
                Err(e) => error!("Gagal menerima koneksi PXE HTTP: {}", e),
            }
        }
    }
}

pub async fn start_pxe_http(
    config: SharedConfig,
    clients_path: String,
    lifecycle: Arc<WritebackLifecycle>,
    shutdown_tx: broadcast::Sender<()>,
    shutdown_rx: broadcast::Receiver<()>,
) -> Option<tokio::task::JoinHandle<()>> {
    let port = pxe_http_port(&config);
    let addr = format!("0.0.0.0:{}", port);
    let listener = match TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            error!("Gagal bind PXE HTTP Server {}: {}", addr, e);
            return None;
        }
    };
    info!("PXE HTTP Server berjalan di http://0.0.0.0:{}", port);
    let handle = tokio::spawn(async move {
        let _keep_tx = shutdown_tx;
        run(listener, config, clients_path, lifecycle, shutdown_rx).await;
    });
    Some(handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{save_clients, BootDriver, ClientConfig, Config};
    use std::collections::HashMap;

    fn temp_clients(rename: bool) -> String {
        let path = std::env::temp_dir().join(format!("pxe_http_{}.toml", uuid::Uuid::new_v4()));
        let p = path.to_str().unwrap().to_string();
        let c = ClientConfig {
            mac: "AA:BB:CC:DD:EE:FF".to_string(),
            ip: "10.0.0.10".to_string(),
            hostname: Some("PC-01".to_string()),
            gateway: None,
            dns: None,
            pxe: None,
            bootfile_uefi: None,
            bootfile_legacy: None,
            bootfile_ipxe: None,
            next_server: None,
            image_manager: None,
            driver: BootDriver::Native,
            cache_enabled: false,
            cache_size_mb: 0,
            rename_boot: rename,
        };
        let mut map = HashMap::new();
        map.insert(c.mac.clone(), c);
        save_clients(&p, &map).unwrap();
        p
    }

    #[test]
    fn routes_pxe_rename_and_404() {
        let cfg = SharedConfig::new(Config::default());
        let lifecycle = WritebackLifecycle::new(std::time::Duration::from_secs(10));
        let path = temp_clients(true);
        let (status, _, body) = route_request("/pxe?mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF", &cfg, &path, &lifecycle);
        assert_eq!(status, 200);
        assert!(body.contains("RENAME IN BOOTING"));
        let (status, _, body) = route_request(
            "/rename?mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-20&ip=10.0.0.20",
            &cfg,
            &path,
            &lifecycle,
        );
        assert_eq!(status, 200);
        assert!(body.contains("Rename tersimpan: PC-20 / 10.0.0.20"));
        let (status, _, _) = route_request("/api/stats", &cfg, &path, &lifecycle);
        assert_eq!(status, 404);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn response_has_content_length() {
        let bytes = build_response(200, "text/plain", "abc".to_string());
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("HTTP/1.1 200 OK"));
        assert!(text.contains("Content-Length: 3"));
        assert!(text.ends_with("\r\n\r\nabc"));
    }
}
