use super::*;

impl SessionContext {
    pub(crate) async fn handle_scsi_cmd(&self, req: Pdu) -> Result<(), std::io::Error> {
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
            if backend.is_iso() && (opcode == 0x28 || opcode == 0x88) {
                let active_luns: Vec<u8> = self.backends.keys().cloned().collect();
                let result = crate::scsi_imagedisk::handle_iso_scsi(&cdb, backend.as_ref(), backend.block_size(), &active_luns, lun_id);
                self.send_scsi_result(&req, result).await?;
                return Ok(());
            }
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
            if backend.is_iso() {
                self.send_scsi_check_condition(req.initiator_task_tag, 0x07, 0x27, 0x00).await?;
                return Ok(());
            }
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

    pub(crate) async fn handle_data_out(&self, req: Pdu) -> Result<(), std::io::Error> {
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
