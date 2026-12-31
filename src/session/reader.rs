use super::*;

pub(super) async fn reader_loop(context: Arc<SessionContext>, mut read_half: OwnedReadHalf) -> Result<(), std::io::Error> {
    let context_reader = Arc::clone(&context);
    let loop_result: Result<(), std::io::Error> = async {
            let mut unreplied_pings: u32 = 0;
            let mut ping_seq: u32 = 1;
            loop {
                let read_timeout = std::time::Duration::from_secs(10);
                let req = match tokio::time::timeout(read_timeout, pdu::parser::read_pdu(&mut read_half)).await {
                    Ok(Ok(p)) => {
                        unreplied_pings = 0;
                        p
                    }
                    Ok(Err(e)) => {
                        info!("TCP connection closed or errored: {}", e);
                        break;
                    }
                    Err(_) => {
                        // 10 detik tanpa paket masuk dari client
                        if unreplied_pings >= 6 {
                            warn!("Client {} tidak merespons iSCSI heartbeat (NOP-In) dalam 60 detik — mengakhiri sesi yang menggantung.", context_reader.client_ip);
                            break;
                        }
                        unreplied_pings += 1;
                        let mut ping = Pdu::default();
                        ping.opcode = OP_NOP_IN;
                        ping.flags = 0x80;
                        ping.initiator_task_tag = 0xFFFFFFFF;
                        ping.expected_data_len = ping_seq; // Digunakan sebagai Target Transfer Tag di builder.rs
                        ping_seq = ping_seq.wrapping_add(1);
                        if let Err(e) = context_reader.tx.send(WriterMessage::Pdu(ping)).await {
                            info!("Gagal mengirim NOP-In heartbeat ke {}: {}", context_reader.client_ip, e);
                            break;
                        }
                        continue;
                    }
                };

                let is_cmd = req.opcode == OP_SCSI_CMD 
                    || req.opcode == OP_NOP_OUT 
                    || req.opcode == OP_TEXT_REQ 
                    || req.opcode == OP_LOGOUT_REQ 
                    || req.opcode == OP_TMF_REQ;

                if is_cmd && !req.is_immediate && req.cmd_sn != 0xFFFFFFFF {
                    let next_exp = req.cmd_sn.wrapping_add(1);
                    context_reader.exp_cmd_sn.store(next_exp, Ordering::Relaxed);
                    context_reader.max_cmd_sn.store(next_exp.wrapping_add(128), Ordering::Relaxed);
                }

                match req.opcode {
                    OP_NOP_OUT => {
                        let ctx = Arc::clone(&context_reader);
                        tokio::spawn(async move {
                            if let Err(e) = ctx.handle_nop_out(req).await {
                                error!("Gagal memproses NOP-Out: {}", e);
                            }
                        });
                    }
                    OP_LOGOUT_REQ => {
                        let _ = context_reader.handle_logout(req).await;
                        break;
                    }
                    OP_TEXT_REQ => {
                        let ctx = Arc::clone(&context_reader);
                        tokio::spawn(async move {
                            if let Err(e) = ctx.handle_text_req(req).await {
                                error!("Gagal memproses Text-Req: {}", e);
                            }
                        });
                    }
                    OP_TMF_REQ => {
                        let ctx = Arc::clone(&context_reader);
                        tokio::spawn(async move {
                            if let Err(e) = ctx.handle_tmf_req(req).await {
                                error!("Gagal memproses TMF-Req: {}", e);
                            }
                        });
                    }
                    OP_SCSI_CMD => {
                        let scsi_opcode = req.custom_bhs[0];
                        let is_write = scsi_opcode == 0x2A || scsi_opcode == 0x8A;
                        
                        if is_write {
                            // Jalankan secara synchronous untuk WRITE agar terhindar dari race condition dengan OP_DATA_OUT
                            if let Err(e) = context_reader.handle_scsi_cmd(req).await {
                                error!("Gagal memproses SCSI-Cmd WRITE secara synchronous: {}", e);
                            }
                        } else if scsi_opcode == 0x28 || scsi_opcode == 0x88 {
                            match context_reader.try_handle_read_hit(&req).await {
                                Ok(true) => {}
                                Ok(false) => {
                                    context_reader.stats.cache_misses.fetch_add(1, Ordering::Relaxed);
                                    let started = std::time::Instant::now();
                                    let ctx = Arc::clone(&context_reader);
                                    tokio::spawn(async move {
                                        if let Err(e) = ctx.handle_scsi_cmd(req).await {
                                            error!("Gagal memproses SCSI-Cmd: {}", e);
                                        }
                                        ctx.stats.read_miss_nanos.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
                                    });
                                }
                                Err(e) => error!("Gagal memproses SCSI-Cmd READ: {}", e),
                            }
                        } else {
                            let ctx = Arc::clone(&context_reader);
                            tokio::spawn(async move {
                                if let Err(e) = ctx.handle_scsi_cmd(req).await {
                                    error!("Gagal memproses SCSI-Cmd: {}", e);
                                }
                            });
                        }
                    }
                    OP_DATA_OUT => {
                        // Jalankan secara synchronous agar data yang masuk berurutan masuk ke buffer yang tepat
                        if let Err(e) = context_reader.handle_data_out(req).await {
                            error!("Gagal memproses Data-Out secara synchronous: {}", e);
                        }
                    }
                    _ => {
                        warn!("Menerima opcode PDU tidak didukung di FFP: 0x{:02X}", req.opcode);
                    }
                }
            }
            Ok(())
        }.await;
    drop(context_reader);
    if let Err(e) = loop_result {
        info!("Session error atau terputus: {}", e);
    }
    Ok(())
}
