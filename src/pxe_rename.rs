use crate::config::{load_clients, save_clients, ClientConfig};
use std::collections::HashMap;
use std::net::Ipv4Addr;

pub const DEFAULT_RENAME_BOOT_PORT: u16 = 8081;

pub fn parse_query(query: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        out.insert(percent_decode(k), percent_decode(v));
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(bytes[i]),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn normalize_mac(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

pub fn validate_hostname(name: &str) -> Result<(), String> {
    let b = name.as_bytes();
    if b.is_empty() || b.len() > 15 {
        return Err("Hostname harus 1-15 karakter".to_string());
    }
    if !b[0].is_ascii_alphanumeric() {
        return Err("Hostname harus diawali huruf/angka".to_string());
    }
    if !b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-') {
        return Err("Hostname hanya boleh huruf, angka, dan -".to_string());
    }
    Ok(())
}

pub fn validate_ipv4(ip: &str) -> Result<(), String> {
    ip.parse::<Ipv4Addr>().map(|_| ()).map_err(|_| "IP tidak valid".to_string())
}

pub fn should_rename(client: &ClientConfig, mode: &str) -> bool {
    client.rename_boot || mode.eq_ignore_ascii_case("rename")
}

pub fn render_boot_script() -> String {
    r#"#!ipxe
echo [CCBoot] Target IQN : ${169:string}
echo [CCBoot] GameDisk   : ${170:string}
echo [CCBoot] Hostname   : ${net0/hostname}
echo [CCBoot] Root-Path  : ${root-path}
isset ${170:string} && sanhook --drive 0x81 ${170:string} || echo [CCBoot] GameDisk tidak tersedia
isset ${root-path} && sanboot --drive 0x80 ${root-path} ||
isset ${169:string} && sanboot --drive 0x80 iscsi:${168:string}::3260::${169:string} ||
shell
"#.to_string()
}

const RENAME_TEMPLATE: &str = r#"#!ipxe
console
echo ==========================================
echo         RENAME IN BOOTING
echo ==========================================
echo Hostname lama : ${net0/hostname}
echo MAC           : ${net0/mac}
echo
set hostname @HOSTNAME@
echo Masukkan hostname baru (1-15 karakter):
read hostname
set newip @IP@
echo Masukkan IP baru:
read newip
echo Menyimpan rename ke server...
chain http://${next-server}:@PORT@/rename?mac=${net0/mac}&name=${hostname}&ip=${newip} || shell
"#;

pub fn render_rename_script(client: &ClientConfig, port: u16) -> String {
    RENAME_TEMPLATE
        .replace("@PORT@", &port.to_string())
        .replace("@HOSTNAME@", client.hostname.as_deref().unwrap_or("PC-01"))
        .replace("@IP@", &client.ip)
}

pub fn render_rename_result(name: &str, ip: &str) -> String {
    format!(
        "#!ipxe\necho Rename tersimpan: {} / {}\necho Menunggu server menerapkan konfigurasi...\nsleep 10\nreboot\n",
        name, ip
    )
}

pub fn render_error_script(message: &str, mac: &str, port: u16) -> String {
    let msg = message.replace('\n', " ");
    let next = if mac.trim().is_empty() {
        "shell\n".to_string()
    } else {
        format!(
            "chain http://${{next-server}}:{}/pxe?mac={} || shell\n",
            port, mac
        )
    };
    format!("#!ipxe\necho Gagal: {}\nsleep 3\n{}", msg, next)
}

fn endpoint_script(found: Option<&ClientConfig>, mode: &str, port: u16) -> String {
    match found {
        Some(client) if should_rename(client, mode) => render_rename_script(client, port),
        _ => render_boot_script(),
    }
}

pub fn handle_pxe_get(query: &str, clients_path: &str, port: u16) -> String {
    let q = parse_query(query);
    let mac = normalize_mac(q.get("mac").map(String::as_str).unwrap_or(""));
    let mode = q.get("mode").map(String::as_str).unwrap_or("");
    let clients = load_clients(clients_path).unwrap_or_default();
    let client = clients.iter().find(|(k, _)| normalize_mac(k) == mac).map(|(_, c)| c);
    endpoint_script(client, mode, port)
}

pub fn handle_rename_get(query: &str, clients_path: &str, port: u16) -> String {
    let q = parse_query(query);
    let mac = normalize_mac(q.get("mac").map(String::as_str).unwrap_or(""));
    let name = q.get("name").map(String::as_str).unwrap_or("").trim();
    let ip = q.get("ip").map(String::as_str).unwrap_or("").trim();
    if let Err(e) = validate_hostname(name) {
        return render_error_script(&e, &mac, port);
    }
    if let Err(e) = validate_ipv4(ip) {
        return render_error_script(&e, &mac, port);
    }
    let mut clients = match load_clients(clients_path) {
        Ok(c) => c,
        Err(e) => return render_error_script(&format!("Gagal memuat klien: {}", e), &mac, port),
    };
    let key = match clients.keys().find(|k| normalize_mac(k) == mac).cloned() {
        Some(k) => k,
        None => return render_error_script("Klien tidak ditemukan", &mac, port),
    };
    for (other_mac, c) in &clients {
        if normalize_mac(other_mac) == mac {
            continue;
        }
        if c.hostname.as_deref().map(|h| h.eq_ignore_ascii_case(name)).unwrap_or(false) {
            return render_error_script("Hostname sudah dipakai klien lain", &mac, port);
        }
        if c.ip == ip {
            return render_error_script("IP sudah dipakai klien lain", &mac, port);
        }
    }
    let client = clients.get_mut(&key).unwrap();
    client.hostname = Some(name.to_string());
    client.ip = ip.to_string();
    client.rename_boot = false;
    if let Err(e) = save_clients(clients_path, &clients) {
        return render_error_script(&format!("Gagal menyimpan: {}", e), &mac, port);
    }
    render_rename_result(name, ip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::BootDriver;

    fn client(mac: &str, ip: &str, name: &str, rename: bool) -> ClientConfig {
        ClientConfig {
            mac: mac.to_string(),
            ip: ip.to_string(),
            hostname: Some(name.to_string()),
            gateway: None,
            dns: None,
            pxe: None,
            bootfile_uefi: None,
            bootfile_legacy: None,
            bootfile_ipxe: None,
            next_server: None,
            image_manager: None,
            driver: BootDriver::Native,
            cache_enabled: false,
            cache_size_mb: 0,
            rename_boot: rename,
        }
    }

    fn temp_clients(clients: &[ClientConfig]) -> String {
        let path = std::env::temp_dir().join(format!("pxe_rename_{}.toml", uuid::Uuid::new_v4()));
        let p = path.to_str().unwrap().to_string();
        let map = clients.iter().map(|c| (c.mac.clone(), c.clone())).collect();
        save_clients(&p, &map).unwrap();
        p
    }

    #[test]
    fn parses_mac_and_validates_fields() {
        let q = parse_query("mac=aa%3Abb%3Acc%3Add%3Aee%3Aff&name=PC-01");
        assert_eq!(normalize_mac(&q["mac"]), "AA:BB:CC:DD:EE:FF");
        assert_eq!(q["name"], "PC-01");
        assert!(validate_hostname("PC-01").is_ok());
        assert!(validate_hostname("-PC").is_err());
        assert!(validate_hostname("PC 01").is_err());
        assert!(validate_hostname("abcdefghijklmnop").is_err());
        assert!(validate_ipv4("10.10.10.25").is_ok());
        assert!(validate_ipv4("999.1.1.1").is_err());
    }

    #[test]
    fn scripts_keep_boot_and_rename_flow() {
        let boot = render_boot_script();
        assert!(boot.contains("sanhook --drive 0x81 ${170:string}"));
        assert!(boot.contains("sanboot --drive 0x80 ${root-path}"));
        let c = client("AA:BB:CC:DD:EE:FF", "10.0.0.10", "PC-01", true);
        let script = render_rename_script(&c, 9091);
        assert!(script.contains("set hostname PC-01"));
        assert!(script.contains("set newip 10.0.0.10"));
        assert!(script.contains("read hostname"));
        assert!(script.contains("read newip"));
        assert!(script.contains("http://${next-server}:9091/rename?mac=${net0/mac}&name=${hostname}&ip=${newip}"));
        assert!(!script.contains("clear"));
        let result = render_rename_result("PC-20", "10.0.0.20");
        assert!(result.contains("sleep 10"));
        assert!(result.contains("reboot"));
    }

    #[test]
    fn pxe_get_respects_flag_and_mode() {
        let path = temp_clients(&[
            client("AA:BB:CC:DD:EE:FF", "10.0.0.10", "PC-01", true),
            client("11:22:33:44:55:66", "10.0.0.11", "PC-02", false),
        ]);
        let on = handle_pxe_get("mac=aa%3Abb%3Acc%3Add%3Aee%3Aff", &path, 8081);
        assert!(on.contains("RENAME IN BOOTING"));
        let off = handle_pxe_get("mac=11%3A22%3A33%3A44%3A55%3A66", &path, 8081);
        assert!(!off.contains("RENAME IN BOOTING"));
        let forced = handle_pxe_get("mac=11%3A22%3A33%3A44%3A55%3A66&mode=rename", &path, 8081);
        assert!(forced.contains("RENAME IN BOOTING"));
        let unknown = handle_pxe_get("mac=00%3A00%3A00%3A00%3A00%3A01", &path, 8081);
        assert!(unknown.starts_with("#!ipxe\n"));
        assert!(!unknown.contains("RENAME IN BOOTING"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rename_saves_and_rejects_invalid_or_duplicate() {
        let path = temp_clients(&[
            client("AA:BB:CC:DD:EE:FF", "10.0.0.10", "PC-01", true),
            client("11:22:33:44:55:66", "10.0.0.11", "PC-02", true),
        ]);
        let ok = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-20&ip=10.0.0.20", &path, 8081);
        assert!(ok.contains("Rename tersimpan: PC-20 / 10.0.0.20"));
        let saved = load_clients(&path).unwrap();
        let c = &saved["AA:BB:CC:DD:EE:FF"];
        assert_eq!(c.hostname.as_deref(), Some("PC-20"));
        assert_eq!(c.ip, "10.0.0.20");
        assert!(!c.rename_boot);
        let bad_ip = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-21&ip=999.1.1.1", &path, 8081);
        assert!(bad_ip.contains("Gagal: IP tidak valid"));
        let dup_ip = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=PC-21&ip=10.0.0.11", &path, 8081);
        assert!(dup_ip.contains("IP sudah dipakai"));
        let dup_name = handle_rename_get("mac=AA%3ABB%3ACC%3ADD%3AEE%3AFF&name=pc-02&ip=10.0.0.21", &path, 8081);
        assert!(dup_name.contains("Hostname sudah dipakai"));
        let unchanged = load_clients(&path).unwrap();
        assert_eq!(unchanged["AA:BB:CC:DD:EE:FF"].hostname.as_deref(), Some("PC-20"));
        let _ = std::fs::remove_file(path);
    }
}
