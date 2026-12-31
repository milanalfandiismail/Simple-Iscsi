use super::*;

impl SessionContext {
    pub(crate) async fn send_r2t(
        &self,
        itt: u32,
        lun: u64,
        buffer_offset: u32,
        desired_len: u32,
        r2tsn: u32,
        ttt: u32,
    ) -> Result<(), std::io::Error> {
        let _ = self.tx.send(WriterMessage::R2T {
            itt,
            lun,
            buffer_offset,
            desired_len,
            r2tsn,
            ttt,
        }).await;
        Ok(())
    }

    pub(crate) async fn send_scsi_data_in(
        &self,
        itt: u32,
        data: Vec<u8>,
        status: u8,
        expected_len: u32,
    ) -> Result<(), std::io::Error> {
        let _ = self.tx.send(WriterMessage::DataIn {
            itt,
            data,
            status,
            expected_len,
        }).await;
        Ok(())
    }

    pub(crate) async fn send_scsi_response(
        &self,
        itt: u32,
        status: u8,
        exp_data_sn: u32,
        expected_len: u32,
        actual_len: u32,
    ) -> Result<(), std::io::Error> {
        let _ = self.tx.send(WriterMessage::ScsiResponse {
            itt,
            status,
            exp_data_sn,
            expected_len,
            actual_len,
        }).await;
        Ok(())
    }

    pub(crate) async fn send_scsi_check_condition(
        &self,
        itt: u32,
        key: u8,
        asc: u8,
        ascq: u8,
    ) -> Result<(), std::io::Error> {
        let _ = self.tx.send(WriterMessage::CheckCondition {
            itt,
            key,
            asc,
            ascq,
        }).await;
        Ok(())
    }

    /// Shared helper: convert ScsiResult → send response/data/check-condition
    pub(crate) async fn send_scsi_result(
        &self,
        req: &Pdu,
        result: ScsiResult,
    ) -> Result<(), std::io::Error> {
        match result {
            ScsiResult::Status { status } => {
                self.send_scsi_response(req.initiator_task_tag, status, 0, req.expected_data_len, 0).await?;
            }
            ScsiResult::Data { data, status } => {
                self.send_scsi_data_in(req.initiator_task_tag, data, status, req.expected_data_len).await?;
            }
            ScsiResult::CheckCondition { key, asc, ascq } => {
                self.send_scsi_check_condition(req.initiator_task_tag, key, asc, ascq).await?;
            }
        }
        Ok(())
    }
}
