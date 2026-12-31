use super::*;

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

pub(super) fn endpoint_script(found: Option<&ClientConfig>, mode: &str, port: u16) -> String {
    match found {
        Some(client) if should_rename(client, mode) => render_rename_script(client, port),
        _ => render_boot_script(),
    }
}

