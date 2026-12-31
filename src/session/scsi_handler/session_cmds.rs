use super::*;

impl SessionContext {
    pub(crate) async fn handle_nop_out(&self, req: Pdu) -> Result<(), std::io::Error> {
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

    pub(crate) async fn handle_tmf_req(&self, req: Pdu) -> Result<(), std::io::Error> {
        info!("Menerima TMF Request. ITT: {}, Function: 0x{:02X}", req.initiator_task_tag, req.flags & 0x7F);

        let mut resp = Pdu::default();
        resp.opcode = OP_TMF_RESP;
        resp.flags = 0x80; // F (Final)
        resp.initiator_task_tag = req.initiator_task_tag;
        resp.opcode_specific[0] = 0x00; // Function Complete

        let _ = self.tx.send(WriterMessage::Pdu(resp)).await;
        Ok(())
    }

    pub(crate) async fn handle_logout(&self, req: Pdu) -> Result<(), std::io::Error> {
        info!("Client logout request diterima.");
        let mut resp = Pdu::default();
        resp.opcode = OP_LOGOUT_RESP;
        resp.flags = 0x80;
        resp.initiator_task_tag = req.initiator_task_tag;

        let _ = self.tx.send(WriterMessage::Pdu(resp)).await;
        Ok(())
    }

    pub(crate) async fn handle_text_req(&self, req: Pdu) -> Result<(), std::io::Error> {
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

}
