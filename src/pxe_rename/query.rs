use super::*;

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

