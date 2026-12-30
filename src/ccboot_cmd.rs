pub mod service;

use crate::config::{ClientConfig, GamediskConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientCommand {
    Online,
    WaitServerCommand([u8; 4]),
    GetConfigs,
    SetPnpid,
    Other(String),
}

pub fn effective_serial(gd: &GamediskConfig, index: usize) -> String {
    gd.serial
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("MGC{:04}", index))
}

pub fn drive_letter_for_client(client: &ClientConfig, target_index: usize) -> Option<char> {
    let base = client.game_drive_letter.as_deref()?.trim().chars().next()?.to_ascii_uppercase();
    let letter = (base as u8).checked_add(target_index as u8)? as char;
    if ('D'..='Z').contains(&letter) { Some(letter) } else { None }
}

pub fn mapping_for_client(client: &ClientConfig, gamedisks: &[GamediskConfig]) -> Vec<(String, char)> {
    gamedisks
        .iter()
        .enumerate()
        .filter_map(|(i, gd)| drive_letter_for_client(client, i).map(|letter| (effective_serial(gd, i), letter)))
        .collect()
}

pub fn build_setdiskletter_line(serial: &str, letter: char) -> String {
    format!("setdiskletter {}={};\r\n", serial, letter)
}

pub fn build_config_payload(lines: &[String]) -> String {
    let mut payload = String::new();
    for line in lines {
        payload.push_str(line);
        if !line.ends_with("\r\n") {
            payload.push_str("\r\n");
        }
    }
    payload.push_str("\r\n:end\r\n\r\n");
    payload
}

pub fn build_change_letter_line(serial: &str, letter: char) -> String {
    format!("change letter {}={}\r\n", serial, letter)
}

pub fn parse_client_command(raw: &[u8]) -> Option<ClientCommand> {
    let text = std::str::from_utf8(raw).ok()?.trim();
    if text == "online" {
        return Some(ClientCommand::Online);
    }
    if text.starts_with("wait_server_command ") {
        if raw.len() >= 24 {
            let mut ip = [0u8; 4];
            ip.copy_from_slice(&raw[20..24]);
            return Some(ClientCommand::WaitServerCommand(ip));
        }
        return None;
    }
    if text == "get_configs" {
        return Some(ClientCommand::GetConfigs);
    }
    if text.starts_with("setpnpid") {
        return Some(ClientCommand::SetPnpid);
    }
    Some(ClientCommand::Other(text.to_string()))
}

pub fn config_lines_for_client(client: &ClientConfig, gamedisks: &[GamediskConfig]) -> Vec<String> {
    mapping_for_client(client, gamedisks)
        .into_iter()
        .map(|(serial, letter)| build_setdiskletter_line(&serial, letter))
        .collect()
}
