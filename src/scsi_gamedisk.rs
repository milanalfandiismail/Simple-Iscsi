use crate::backend::Backend;
use tracing::{info, warn};

// TEMP DIAG: histogram ukuran READ untuk diagnosis fase boot. Hapus setelah selesai.
use std::sync::atomic::{AtomicU64, Ordering};
static DIAG_READS: AtomicU64 = AtomicU64::new(0);
static DIAG_HIST: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
pub(crate) fn diag_record_read(nb: u32) {
    let idx = if nb == 0 { 0 } else { (32 - nb.leading_zeros()).min(15) as usize };
    DIAG_HIST[idx].fetch_add(1, Ordering::Relaxed);
    let n = DIAG_READS.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || n % 256 == 0 {
        let hist: Vec<u64> = DIAG_HIST.iter().map(|c| c.load(Ordering::Relaxed)).collect();
        info!("READ diag: total={} hist[1,2,4,8,16,32,64,128,256,512,1k,2k,4k,8k,16k,32k blok]={:?}", n, hist);
    }
}

/// Representasi hasil eksekusi SCSI command.
pub enum ScsiResult {
    Status { status: u8 },
    Data { data: Vec<u8>, status: u8 },
    CheckCondition { key: u8, asc: u8, ascq: u8 },
}

/// Menangani SCSI command dari CDB (Command Descriptor Block).
pub fn handle_scsi_command(
    cdb: &[u8],
    backend: &Backend,
    block_size: u64,
    active_luns: &[u8],
    lun_id: u8,
) -> ScsiResult {
    let opcode = cdb[0];

    match opcode {
        0x00 => ScsiResult::Status { status: 0x00 }, // TEST UNIT READY
        0x03 => handle_request_sense(),
        0x12 => handle_inquiry(cdb, backend, lun_id),
        0x15 | 0x55 => ScsiResult::Status { status: 0x00 }, // MODE SELECT (6)/(10)
        0x1A => handle_mode_sense_6(cdb),
        0x5A => handle_mode_sense_10(cdb),
        0x1B => ScsiResult::Status { status: 0x00 }, // START STOP UNIT
        0x1E => ScsiResult::Status { status: 0x00 }, // PREVENT ALLOW MEDIUM REMOVAL
        0x25 => handle_read_capacity_10(backend, block_size),
        0x28 => handle_read_10(cdb, backend, block_size),
        0x88 => handle_read_16(cdb, backend, block_size),
        0x2F | 0x8F => ScsiResult::Status { status: 0x00 }, // VERIFY (10)/(16)
        0x35 | 0x91 => handle_synchronize_cache(backend),     // SYNCHRONIZE CACHE (10)/(16)
        0x41 | 0x93 | 0x42 => ScsiResult::CheckCondition { key: 0x05, asc: 0x20, ascq: 0x00 }, // WRITE SAME / UNMAP tidak didukung
        0x9E => handle_service_action_in_16(cdb, backend, block_size),
        0xA0 => handle_report_luns(cdb, active_luns),
        _ => {
            warn!("SCSI command tidak dikenal/didukung: 0x{:02X}", opcode);
            ScsiResult::CheckCondition { key: 0x05, asc: 0x20, ascq: 0x00 }
        }
    }
}

mod commands;
use commands::*;
#[cfg(test)]
mod tests;
