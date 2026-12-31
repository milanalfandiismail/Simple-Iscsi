use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use serde_json::json;
use tracing::{info, error, debug};
use std::fs;
use std::collections::HashMap;

use crate::config_manager::SharedConfig;
use crate::stats::ServerStats;

pub async fn start_api_server(
    config: SharedConfig,
    stats: Arc<ServerStats>,
    service_manager: Arc<crate::service_manager::ServiceManager>,
) {
    let addr = "127.0.0.1:8080";
    let listener = match TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            error!("Gagal bind API Server ke {}: {}", addr, e);
            return;
        }
    };
    info!("API Server berjalan di http://{}", addr);

    loop {
        match listener.accept().await {
            Ok((mut socket, _client_addr)) => {
                let config_clone = config.clone();
                let stats_clone = stats.clone();
                let service_mgr_clone = service_manager.clone();
                tokio::spawn(async move {
                    let mut req_bytes = Vec::new();
                    let mut buf = [0u8; 4096];
                    let mut content_length = None;
                    let mut headers_end = None;

                    loop {
                        match socket.read(&mut buf).await {
                            Ok(n) if n > 0 => {
                                req_bytes.extend_from_slice(&buf[..n]);

                                // Cari batas header \r\n\r\n
                                if headers_end.is_none() {
                                    if let Some(pos) = req_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                                        headers_end = Some(pos + 4);
                                        // Parse Content-Length dari header
                                        let header_str = String::from_utf8_lossy(&req_bytes[..pos]);
                                        for line in header_str.lines() {
                                            if line.to_lowercase().starts_with("content-length:") {
                                                if let Some(val_str) = line.split(':').nth(1) {
                                                    if let Ok(len) = val_str.trim().parse::<usize>() {
                                                        content_length = Some(len);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                // Jika header sudah terbaca dan body sudah lengkap
                                if let Some(h_end) = headers_end {
                                    let expected_len = h_end + content_length.unwrap_or(0);
                                    if req_bytes.len() >= expected_len {
                                        break;
                                    }
                                }
                            }
                            _ => break,
                        }
                    }

                    if !req_bytes.is_empty() {
                        let request = String::from_utf8_lossy(&req_bytes);
                        
                        // Intercept SSE Stream explicitly
                        if request.starts_with("GET /api/stats/stream ") {
                            crate::api::routes_stats::handle_sse_stream(socket, config_clone, stats_clone).await;
                        } else {
                            let response = handle_request(&request, &config_clone, &stats_clone, &service_mgr_clone).await;
                            let _ = socket.write_all(response.as_bytes()).await;
                            let _ = socket.flush().await;
                        }
                    }
                });
            }
            Err(e) => {
                error!("Gagal menerima koneksi API Server: {}", e);
            }
        }
    }
}

mod parse;
mod routes_services;
mod routes_config;
mod routes_api;
mod routes_assets;

async fn handle_request(
    req: &str,
    config: &SharedConfig,
    stats: &Arc<ServerStats>,
    service_manager: &Arc<crate::service_manager::ServiceManager>,
) -> String {
    let parse::RequestData { method, path, query_params, body } = match parse::parse_request(req) {
        Ok(data) => data,
        Err(resp) => return resp,
    };
    if let Some(resp) = routes_services::handle(method, path, &query_params, &body, config, stats, service_manager).await {
        return resp;
    }
    if let Some(resp) = routes_config::handle(method, path, &query_params, &body, config, service_manager).await {
        return resp;
    }
    if let Some(resp) = routes_api::handle(method, path, &query_params, &body, config, stats) {
        return resp;
    }
    if method == "GET" && !path.starts_with("/api/") {
        return routes_assets::handle_static(path);
    }
    build_response(404, "Not Found", "text/plain", "API Endpoint Not Found")
}

pub fn build_response(status_code: u16, status_text: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {} {}\r\n\
         Content-Type: {}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization, X-Requested-With, *\r\n\
         Connection: close\r\n\r\n{}",
        status_code, status_text, content_type, body.len(), body
    )
}
