use super::*;

impl TftpServer {
    pub(super) async fn handle_request(config: SharedConfig, lifecycle: Arc<WritebackLifecycle>, data: Vec<u8>, addr: SocketAddr, local_ip: String) {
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
        TftpServer::transfer_file(addr, local_ip, file_data, options).await;
    }

}
