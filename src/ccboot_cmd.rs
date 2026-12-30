pub mod service;

use crate::config::{ClientConfig, GamediskConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientCommand {
    Online,
    WaitServerCommand(String),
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

pub fn drive_letter_for_gamedisk(gd: &GamediskConfig) -> Option<char> {
    let base = gd.client_drive_letter.as_deref()?.trim().chars().next()?.to_ascii_uppercase();
    if ('D'..='Z').contains(&base) { Some(base) } else { None }
}

#[cfg(windows)]
fn volume_serial_for_gamedisk(gd: &GamediskConfig) -> Option<String> {
    fn root_path(gd: &GamediskConfig) -> Option<String> {
        let raw = gd.volume.as_deref().or(Some(gd.physical_disk.as_str()))?.trim();
        let drive = if raw.len() == 2 && raw.ends_with(':') {
            raw
        } else {
            raw.strip_prefix("\\\\.\\\\")?.strip_suffix(':')?
        };
        if drive.len() == 2 && drive.as_bytes()[0].is_ascii_alphabetic() && drive.ends_with(':') {
            Some(format!("{}\\", drive))
        } else {
            None
        }
    }
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
    }
    let root = root_path(gd)?;
    let wide: Vec<u16> = std::ffi::OsStr::new(&root).encode_wide().chain(Some(0)).collect();
    let mut serial = 0u32;
    let mut name = [0u16; 261];
    let mut flags = 0u32;
    let mut max_component = 0u32;
    let mut fs_name = [0u16; 261];
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            name.as_mut_ptr(),
            name.len() as u32,
            &mut serial,
            &mut max_component,
            &mut flags,
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        )
    };
    (ok != 0 && serial != 0).then(|| format!("{:08X}", serial))
}

#[cfg(not(windows))]
fn volume_serial_for_gamedisk(_gd: &GamediskConfig) -> Option<String> {
    None
}

pub fn command_serial(gd: &GamediskConfig, index: usize) -> String {
    volume_serial_for_gamedisk(gd).unwrap_or_else(|| effective_serial(gd, index))
}

pub fn mapping_for_client(_client: &ClientConfig, gamedisks: &[GamediskConfig]) -> Vec<(String, char)> {
    gamedisks
        .iter()
        .enumerate()
        .filter_map(|(i, gd)| drive_letter_for_gamedisk(gd).map(|letter| (command_serial(gd, i), letter)))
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
    let text = String::from_utf8_lossy(raw);
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("wait_server_command ") {
        return Some(ClientCommand::WaitServerCommand(rest.trim().to_string()));
    }
    if text == "online" {
        return Some(ClientCommand::Online);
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
