use std::time::Instant;
use crate::cache::PAGE_SIZE;
use crate::pdu::{self, Pdu, OP_NOP_IN, OP_LOGOUT_RESP, OP_TEXT_RESP, OP_TMF_RESP};
use crate::session::{SessionContext, WriterMessage};
use tracing::{error, info, warn, trace};

impl SessionContext {
    pub(super) async fn handle_nop_out(&self, req: Pdu) -> Result<(), std::io::Error> {
        // Jika Initiator Task Tag adalah 0xFFFFFFFF, ini adalah jawaban echo atas Target-Initiated NOP-In kita.
        // Tidak perlu membalas lagi untuk menghindari infinite loop.
        if req.initiator_task_tag == 0xFFFFFFFF {
            return Ok(());
        }

        let mut resp = Pdu::default();
        resp.opcode = OP_NOP_IN;
        resp.flags = 0x80;
        resp.initiator_task_tag = req.initiator_task_tag;

        let _ = self.tx.send(WriterMessage::Pdu(resp)).await;
        Ok(())
    }

    pub(super) async fn handle_tmf_req(&self, req: Pdu) -> Result<(), std::io::Error> {
        info!("Menerima TMF Request. ITT: {}, Function: 0x{:02X}", req.initiator_task_tag, req.flags & 0x7F);

        let mut resp = Pdu::default();
        resp.opcode = OP_TMF_RESP;
        resp.flags = 0x80; // F (Final)
        resp.initiator_task_tag = req.initiator_task_tag;
        resp.opcode_specific[0] = 0x00; // Function Complete

        let _ = self.tx.send(WriterMessage::Pdu(resp)).await;
        Ok(())
    }

    pub(super) async fn handle_logout(&self, req: Pdu) -> Result<(), std::io::Error> {
        info!("Client logout request diterima.");
        let mut resp = Pdu::default();
        resp.opcode = OP_LOGOUT_RESP;
        resp.flags = 0x80;
        resp.initiator_task_tag = req.initiator_task_tag;

        let _ = self.tx.send(WriterMessage::Pdu(resp)).await;
        Ok(())
    }

    pub(super) async fn handle_text_req(&self, req: Pdu) -> Result<(), std::io::Error> {
        let params = pdu::parser::parse_text_parameters(&req.data);
        info!("Menerima Text Request parameters: {:?}", params);

        let mut resp_params = Vec::new();

        if params.get("SendTargets").map(|s| s.as_str()) == Some("All") {
            let local_addr = self.local_addr;
            let ip = local_addr.ip();
            let port = local_addr.port();
            
            let target_address = format!("{}:{},1", ip, port);
            
            let config_guard = self.config.read();
            if config_guard.gamedisk_target.discovery {
                info!("Discovery mengembalikan target portal: {} di {}", config_guard.gamedisk_target.target_iqn, target_address);
                resp_params.push(("TargetName".to_string(), config_guard.gamedisk_target.target_iqn.clone()));
                resp_params.push(("TargetAddress".to_string(), target_address.clone()));
            }
        }
        info!("Mengirim Text Response parameters: {:?}", resp_params);

        let mut resp = Pdu::default();
        resp.opcode = OP_TEXT_RESP;
        resp.flags = 0x80;
        resp.initiator_task_tag = req.initiator_task_tag;
        resp.data = pdu::builder::build_text_parameters(&resp_params);

        let _ = self.tx.send(WriterMessage::Pdu(resp)).await;
        Ok(())
    }

    pub(super) async fn try_handle_read_hit(&self, req: &Pdu) -> Result<bool, std::io::Error> {
        let started = Instant::now();
        let cdb = req.custom_bhs;
        let opcode = cdb[0];
        if opcode != 0x28 && opcode != 0x88 {
            return Ok(false);
        }
        let lun_id = ((req.lun >> 48) & 0xFF) as u8;
        let Some(backend) = self.backends.get(&lun_id) else {
            return Ok(false);
        };
        let (lba, num_blocks) = if opcode == 0x88 {
            (u64::from_be_bytes(cdb[2..10].try_into().unwrap()),
             u32::from_be_bytes(cdb[10..14].try_into().unwrap()))
        } else {
            (u32::from_be_bytes(cdb[2..6].try_into().unwrap()) as u64,
             u16::from_be_bytes(cdb[7..9].try_into().unwrap()) as u32)
        };
        let total_bytes = (num_blocks as usize) * (backend.block_size() as usize);
        let mut buf = vec![0u8; total_bytes];
        let hit = match backend.read_blocks_cached(lba, num_blocks, &mut buf) {
            Ok(hit) => hit,
            Err(e) => {
                error!("Gagal membaca cache LUN {} LBA {}: {}", req.lun, lba, e);
                self.send_scsi_check_condition(req.initiator_task_tag, 0x03, 0x11, 0x00).await?;
                return Ok(true);
            }
        };
        if !hit {
            return Ok(false);
        }
        let buf_len = buf.len() as u64;
        self.stats.cache_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let end_byte = (lba + num_blocks as u64) * backend.block_size();
        let end_off = end_byte % PAGE_SIZE as u64;
        if end_off == 0 || end_off >= PAGE_SIZE as u64 / 2 {
            backend.prefetch_next_page(end_byte);
        }
        self.send_scsi_data_in(req.initiator_task_tag, buf, 0x00, req.expected_data_len).await?;
        self.stats.record_read_for(&self.client_io, self.is_imagedisk, buf_len);
        self.stats.read_hit_nanos.fetch_add(started.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        Ok(true)
    }

    pub(super) async fn handle_scsi_cmd(&self, req: Pdu) -> Result<(), std::io::Error> {
        let cdb = req.custom_bhs;
        let opcode = cdb[0];
        let lun_id = ((req.lun >> 48) & 0xFF) as u8;
        trace!("SCSI opcode=0x{:02X} LUN={} is_imagedisk={}", opcode, lun_id, self.is_imagedisk);

        let backend = match self.backends.get(&lun_id) {
            Some(b) => b,
            None => {
                warn!("SCSI Command untuk LUN {} yang tidak ada. Mengirim Check Condition.", lun_id);
                self.send_scsi_check_condition(req.initiator_task_tag, 0x05, 0x25, 0x00).await?;
                return Ok(());
            }
        };

        // --- READ10/16: shared path ---
        if opcode == 0x28 || opcode == 0x88 {
            let (lba, num_blocks) = if opcode == 0x88 {
                (u64::from_be_bytes(cdb[2..10].try_into().unwrap()),
                 u32::from_be_bytes(cdb[10..14].try_into().unwrap()))
            } else {
                (u32::from_be_bytes(cdb[2..6].try_into().unwrap()) as u64,
                 u16::from_be_bytes(cdb[7..9].try_into().unwrap()) as u32)
            };
            let total_bytes = (num_blocks as usize) * (backend.block_size() as usize);
            let backend_clone = backend.clone();
            let itt = req.initiator_task_tag;
            let mut buf = vec![0u8; total_bytes];
            let res = tokio::task::spawn_blocking(move || {
                backend_clone.read_blocks(lba, num_blocks, &mut buf)?;
                Ok::<Vec<u8>, std::io::Error>(buf)
            }).await.unwrap();

            match res {
                Ok(buf) => {
                     let buf_len = buf.len() as u64;
                     self.send_scsi_data_in(itt, buf, 0x00, req.expected_data_len).await?;
                     self.stats.record_read_for(&self.client_io, self.is_imagedisk, buf_len);
                }
                Err(e) => {
                    error!("Gagal membaca disk LUN {} LBA {}: {}", req.lun, itt, e);
                    self.send_scsi_check_condition(itt, 0x03, 0x11, 0x00).await?;
                }
            }

        // --- SYNCHRONIZE CACHE (10/16) ---
        } else if opcode == 0x35 || opcode == 0x91 {
            let itt = req.initiator_task_tag;
            let _ = self.write_tx.send(crate::session::DiskWriteJob::Sync {
                itt,
                lun_id,
                lun: req.lun,
            }).await;

        // --- WRITE10/16: dispatch to specialized handlers ---
        } else if opcode == 0x2A || opcode == 0x8A {
            let lba = if opcode == 0x8A {
                u64::from_be_bytes(cdb[2..10].try_into().unwrap())
            } else {
                u32::from_be_bytes(cdb[2..6].try_into().unwrap()) as u64
            };
            let num_blocks = if opcode == 0x8A {
                u32::from_be_bytes(cdb[10..14].try_into().unwrap())
            } else {
                u16::from_be_bytes(cdb[7..9].try_into().unwrap()) as u32
            };
            let fua = (cdb[1] & 0x08) != 0;
            trace!("WRITE LUN={} LBA={} blocks={} fua={}", lun_id, lba, num_blocks, fua);

            if self.is_imagedisk {
                self.handle_imagedisk_write(&req, lun_id, lba, num_blocks, fua).await?;
            } else {
                self.handle_gamedisk_write(&req, lun_id, lba, num_blocks, fua).await?;
            }

        // --- Other SCSI commands: dispatch to specialized handlers ---
        } else if self.is_imagedisk {
            self.handle_imagedisk_scsi_cmd(&req, &cdb, opcode, lun_id).await?;
        } else {
            self.handle_gamedisk_scsi_cmd(&req, &cdb, opcode, lun_id).await?;
        }

        Ok(())
    }

    pub(super) async fn handle_data_out(&self, req: Pdu) -> Result<(), std::io::Error> {
        let itt = req.initiator_task_tag;
        let data_sn = u32::from_be_bytes(req.custom_bhs[4..8].try_into().unwrap());
        let buffer_offset = u32::from_be_bytes(req.custom_bhs[8..12].try_into().unwrap()) as usize;
        let mut complete = None;
        let mut next_r2t = None;

        {
            let mut pending_guard = self.pending_writes.lock();
            if let Some(pending) = pending_guard.get_mut(&itt) {
                pending.data_sn_count = data_sn.wrapping_add(1);
                let data_len = req.data.len();
                let end = buffer_offset.saturating_add(data_len);
                if end > pending.expected_len {
                    warn!("Data-Out ITT {} melebihi expected_len: offset={}, data_len={}, expected={}",
                          itt, buffer_offset, data_len, pending.expected_len);
                    return Ok(());
                }
                if pending.buffer.len() < pending.expected_len {
                    pending.buffer.resize(pending.expected_len, 0);
                }
                pending.buffer[buffer_offset..end].copy_from_slice(&req.data);

                let sequence_done = (req.flags & 0x80) != 0
                    || end >= pending.requested_until
                    || end >= pending.expected_len;
                if sequence_done {
                    if end < pending.expected_len {
                        let offset = end.min(pending.expected_len);
                        let remaining = pending.expected_len - offset;
                        let max_burst = (self.max_burst_length as usize).max(512);
                        let desired = remaining.min(max_burst);
                        pending.r2tsn += 1;
                        pending.requested_until = offset + desired;
                        next_r2t = Some((
                            pending.lun,
                            offset as u32,
                            desired as u32,
                            pending.r2tsn,
                            self.next_r2t_ttt(),
                        ));
                    } else if let Some(pending) = pending_guard.remove(&itt) {
                        complete = Some((
                            pending.lun_id,
                            pending.lba,
                            pending.num_blocks,
                            pending.expected_len,
                            pending.data_sn_count,
                            pending.fua,
                            pending.buffer,
                        ));
                    }
                }
            } else {
                warn!("Menerima Data-Out untuk task tag {} yang tidak ada di pending_writes. data_len={}, data_segment_len={}",
                      itt, req.data.len(), req.data_segment_len);
                return Ok(());
            }
        }

        if let Some((lun, offset, desired, r2tsn, ttt)) = next_r2t {
            self.send_r2t(itt, lun, offset, desired, r2tsn, ttt).await?;
        }

        if let Some((lun_id, lba, num_blocks, expected_len, data_sn_count, fua, buffer)) = complete {
            trace!("DATA_OUT Complete for ITT {}: buffer_len={}, expected_len={}, data_sn_count={}",
                  itt, buffer.len(), expected_len, data_sn_count);
            let _ = self.write_tx.send(crate::session::DiskWriteJob::Write {
                itt,
                lun_id,
                lba,
                num_blocks,
                buffer,
                expected_len,
                fua,
                exp_data_sn: data_sn_count,
            }).await;
        }
        Ok(())
    }
}
