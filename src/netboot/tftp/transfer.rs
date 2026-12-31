use super::*;

impl TftpServer {
    pub(super) async fn transfer_file(client_addr: SocketAddr, bind_ip: String, file_data: Vec<u8>, options: Vec<(String, String)>) {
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
                                error!("TFTP client mengirim Error saat OACK: kode {}", ack_block);
                                return;
                            }
                        }
                    }
                    Ok(Err(e)) if is_peer_closed(&e) => {
                        warn!("TFTP OACK dibatalkan: klien {} menutup port transfer ({})", client_addr, e);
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
                error!("TFTP transfer gagal (OACK timeout) ke {}", client_addr);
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
                            error!("TFTP client mengirim Error saat transfer DATA: kode {}", ack_block);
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

    pub(super) async fn send_error(bind_ip: &str, addr: SocketAddr, error_code: u16, msg: &str) {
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
