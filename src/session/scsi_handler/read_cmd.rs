use super::*;

impl SessionContext {
    pub(crate) async fn try_handle_read_hit(&self, req: &Pdu) -> Result<bool, std::io::Error> {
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
        if backend.is_iso() || !backend.all_pages_cached(lba, num_blocks) {
            return Ok(false);
        }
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
        let start_byte = lba * backend.block_size();
        let end_byte = (lba + num_blocks as u64) * backend.block_size();
        let end_off = end_byte % PAGE_SIZE as u64;
        if end_off == 0 || end_off >= PAGE_SIZE as u64 / 2 {
            backend.prefetch_after_read(start_byte, end_byte);
        }
        self.send_scsi_data_in(req.initiator_task_tag, buf, 0x00, req.expected_data_len).await?;
        self.stats.record_read_for(&self.client_io, self.is_imagedisk, buf_len);
        self.stats.read_hit_nanos.fetch_add(started.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        Ok(true)
    }

}
