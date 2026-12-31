use super::*;

pub struct PendingWrite {
    pub lun_id: u8,
    pub lun: u64,
    pub lba: u64,
    pub num_blocks: u32,
    pub expected_len: usize,
    pub buffer: Vec<u8>,
    pub data_sn_count: u32,
    pub fua: bool,
    pub r2tsn: u32,
    pub requested_until: usize,
}

pub struct WriteJob {
    pub lun_id: u8,
    pub lba: u64,
    pub num_blocks: u32,
    pub buffer: Vec<u8>,
}

pub enum DiskWriteJob {
    Write {
        itt: u32,
        lun_id: u8,
        lba: u64,
        num_blocks: u32,
        buffer: Vec<u8>,
        expected_len: usize,
        fua: bool,
        exp_data_sn: u32,
    },
    Sync {
        itt: u32,
        lun_id: u8,
        lun: u64,
    },
    Flush {
        done: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
    Shutdown {
        done: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
}

// Messages sent from worker tasks to the dedicated Writer Task
pub enum WriterMessage {
    Pdu(Pdu),
    DataIn {
        itt: u32,
        data: Vec<u8>,
        status: u8,
        expected_len: u32,
    },
    R2T {
        itt: u32,
        lun: u64,
        buffer_offset: u32,
        desired_len: u32,
        r2tsn: u32,
        ttt: u32,
    },
    ScsiResponse {
        itt: u32,
        status: u8,
        exp_data_sn: u32,
        expected_len: u32,
        actual_len: u32,
    },
    CheckCondition {
        itt: u32,
        key: u8,
        asc: u8,
        ascq: u8,
    },
}
