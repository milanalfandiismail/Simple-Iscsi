use crate::pdu::Pdu;
use crate::scsi_imagedisk;
use crate::session::SessionContext;
use tracing::trace;

impl SessionContext {
    /// Execute imagedisk SCSI command dispatch (intercepts Windows-specific commands)
    pub(super) async fn handle_imagedisk_scsi_cmd(
        &self,
        req: &Pdu,
        cdb: &[u8],
        _opcode: u8,
        lun_id: u8,
    ) -> Result<(), std::io::Error> {
        let backend = self.backends.get(&lun_id).unwrap();
        let active_luns: Vec<u8> = self.backends.keys().cloned().collect();
        let result = if backend.is_iso() {
            scsi_imagedisk::handle_iso_scsi(cdb, backend.as_ref(), backend.block_size(), &active_luns, lun_id)
        } else {
            scsi_imagedisk::handle_imagedisk_scsi(
                cdb, backend.as_ref(), backend.block_size(), &active_luns, lun_id,
            )
        };
        self.send_scsi_result(req, result).await
    }

    pub(super) async fn handle_imagedisk_write(
        &self,
        req: &Pdu,
        lun_id: u8,
        lba: u64,
        num_blocks: u32,
        fua: bool,
    ) -> Result<(), std::io::Error> {
        let backend = self.backends.get(&lun_id).cloned().unwrap();
        let block_size = backend.block_size();
        let calculated_len = (num_blocks as usize) * (block_size as usize);
        let expected_len = calculated_len;
        trace!("SCSI_WRITE (imagedisk) ITT {}: expected_data_len={}, calculated_len={}, num_blocks={}, immediate_len={}",
              req.initiator_task_tag, req.expected_data_len, calculated_len, num_blocks, req.data.len());

        let mut write_buf = vec![0u8; expected_len];
        let mut bytes_received = 0;

        let immediate_len = req.data.len();
        if immediate_len > 0 {
            let copy_len = immediate_len.min(expected_len);
            write_buf[..copy_len].copy_from_slice(&req.data[..copy_len]);
            bytes_received = copy_len;
        }

        let itt = req.initiator_task_tag;
        if bytes_received < expected_len {
            let remaining = expected_len - bytes_received;
            let desired = remaining.min((self.max_burst_length as usize).max(512));
            let ttt = self.next_r2t_ttt();
            trace!("WRITE (imagedisk) LUN {} LBA {} ({} blocks): R2T offset={} desired={}",
                lun_id, lba, num_blocks, bytes_received, desired);
            {
                let mut pending_guard = self.pending_writes.lock();
                pending_guard.insert(itt, crate::session::PendingWrite {
                    lun_id,
                    lun: req.lun,
                    lba,
                    num_blocks,
                    expected_len,
                    buffer: write_buf,
                    data_sn_count: 0,
                    fua,
                    r2tsn: 0,
                    requested_until: bytes_received + desired,
                });
            }
            self.send_r2t(itt, req.lun, bytes_received as u32, desired as u32, 0, ttt).await?;
            return Ok(());
        }

        let _ = self.write_tx.send(crate::session::DiskWriteJob::Write {
            itt,
            lun_id,
            lba,
            num_blocks,
            buffer: write_buf,
            expected_len,
            fua,
            exp_data_sn: 0,
        }).await;
        Ok(())
    }
}
