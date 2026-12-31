use super::*;
use super::win32_api::*;
use super::win32_window::to_wide_str;
#[cfg(windows)]
use std::process::Command;

#[cfg(windows)]
pub(super) unsafe fn show_tray_menu(hwnd: win32::HWND) {
    let state = match TRAY_STATE.get() {
        Some(s) => s,
        None => return,
    };

    let status = state.service_manager.get_status();

    let hmenu_root = win32::CreatePopupMenu();
    if hmenu_root == 0 {
        return;
    }

    let title = to_wide_str("=== Simple-iSCSI Server ===");
    let m_dash = to_wide_str("🌐 Buka Web Dashboard");
    let m_exit = to_wide_str("❌ Keluar Aplikasi");

    // Header & Dashboard
    win32::AppendMenuW(hmenu_root, win32::MF_STRING | win32::MF_GRAYED, 0, title.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_SEPARATOR, 0, std::ptr::null());
    win32::AppendMenuW(hmenu_root, win32::MF_STRING, ID_DASHBOARD, m_dash.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_SEPARATOR, 0, std::ptr::null());

    // 1. Submenu Semua Layanan
    let hmenu_all = win32::CreatePopupMenu();
    let m_all_title = to_wide_str("⚡ Kontrol Semua Layanan");
    let m_all_start = to_wide_str("▶️ Jalankan Semua Layanan (Enable All)");
    let m_all_stop = to_wide_str("⏹️ Hentikan Semua Layanan (Disable All)");
    let m_all_restart = to_wide_str("🔄 Restart Semua Layanan");
    win32::AppendMenuW(hmenu_all, win32::MF_STRING, ID_START_ALL, m_all_start.as_ptr());
    win32::AppendMenuW(hmenu_all, win32::MF_STRING, ID_STOP_ALL, m_all_stop.as_ptr());
    win32::AppendMenuW(hmenu_all, win32::MF_STRING, ID_RESTART_ALL, m_all_restart.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_POPUP, hmenu_all as usize, m_all_title.as_ptr());

    win32::AppendMenuW(hmenu_root, win32::MF_SEPARATOR, 0, std::ptr::null());

    // 2. Submenu DHCP Server
    let dhcp_icon = match status.dhcp {
        crate::service_manager::ServiceState::Running => "🟢",
        crate::service_manager::ServiceState::Stopped => "🔴",
        crate::service_manager::ServiceState::Restarting => "🟡",
        crate::service_manager::ServiceState::Error => "❌",
    };
    let dhcp_title_str = format!("{} DHCP Server (Port 67)", dhcp_icon);
    let m_dhcp_title = to_wide_str(&dhcp_title_str);
    let hmenu_dhcp = win32::CreatePopupMenu();
    let m_dhcp_start = to_wide_str("▶️ Aktifkan (Enable)");
    let m_dhcp_stop = to_wide_str("⏹️ Matikan (Disable)");
    let m_dhcp_restart = to_wide_str("🔄 Restart Layanan");
    win32::AppendMenuW(hmenu_dhcp, win32::MF_STRING, ID_START_DHCP, m_dhcp_start.as_ptr());
    win32::AppendMenuW(hmenu_dhcp, win32::MF_STRING, ID_STOP_DHCP, m_dhcp_stop.as_ptr());
    win32::AppendMenuW(hmenu_dhcp, win32::MF_STRING, ID_RESTART_DHCP, m_dhcp_restart.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_POPUP, hmenu_dhcp as usize, m_dhcp_title.as_ptr());

    // 3. Submenu TFTP Server
    let tftp_icon = match status.tftp {
        crate::service_manager::ServiceState::Running => "🟢",
        crate::service_manager::ServiceState::Stopped => "🔴",
        crate::service_manager::ServiceState::Restarting => "🟡",
        crate::service_manager::ServiceState::Error => "❌",
    };
    let tftp_title_str = format!("{} TFTP Server (Port 69)", tftp_icon);
    let m_tftp_title = to_wide_str(&tftp_title_str);
    let hmenu_tftp = win32::CreatePopupMenu();
    let m_tftp_start = to_wide_str("▶️ Aktifkan (Enable)");
    let m_tftp_stop = to_wide_str("⏹️ Matikan (Disable)");
    let m_tftp_restart = to_wide_str("🔄 Restart Layanan");
    win32::AppendMenuW(hmenu_tftp, win32::MF_STRING, ID_START_TFTP, m_tftp_start.as_ptr());
    win32::AppendMenuW(hmenu_tftp, win32::MF_STRING, ID_STOP_TFTP, m_tftp_stop.as_ptr());
    win32::AppendMenuW(hmenu_tftp, win32::MF_STRING, ID_RESTART_TFTP, m_tftp_restart.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_POPUP, hmenu_tftp as usize, m_tftp_title.as_ptr());

    // 4. Submenu iSCSI Listener
    let iscsi_icon = match status.iscsi {
        crate::service_manager::ServiceState::Running => "🟢",
        crate::service_manager::ServiceState::Stopped => "🔴",
        crate::service_manager::ServiceState::Restarting => "🟡",
        crate::service_manager::ServiceState::Error => "❌",
    };
    let iscsi_title_str = format!("{} iSCSI Target (Port 3260)", iscsi_icon);
    let m_iscsi_title = to_wide_str(&iscsi_title_str);
    let hmenu_iscsi = win32::CreatePopupMenu();
    let m_iscsi_start = to_wide_str("▶️ Aktifkan (Enable)");
    let m_iscsi_stop = to_wide_str("⏹️ Matikan (Disable)");
    let m_iscsi_restart = to_wide_str("🔄 Restart Layanan");
    win32::AppendMenuW(hmenu_iscsi, win32::MF_STRING, ID_START_ISCSI, m_iscsi_start.as_ptr());
    win32::AppendMenuW(hmenu_iscsi, win32::MF_STRING, ID_STOP_ISCSI, m_iscsi_stop.as_ptr());
    win32::AppendMenuW(hmenu_iscsi, win32::MF_STRING, ID_RESTART_ISCSI, m_iscsi_restart.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_POPUP, hmenu_iscsi as usize, m_iscsi_title.as_ptr());

    // Log, Terminal & Exit
    let m_log = to_wide_str("Buka Log (Web)");
    let m_terminal = to_wide_str("Buka Terminal");
    win32::AppendMenuW(hmenu_root, win32::MF_STRING, ID_OPEN_LOG, m_log.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_STRING, ID_OPEN_TERMINAL, m_terminal.as_ptr());
    win32::AppendMenuW(hmenu_root, win32::MF_SEPARATOR, 0, std::ptr::null());
    win32::AppendMenuW(hmenu_root, win32::MF_STRING, ID_EXIT, m_exit.as_ptr());

    let mut pt = win32::POINT { x: 0, y: 0 };
    win32::GetCursorPos(&mut pt);
    win32::SetForegroundWindow(hwnd);
    win32::TrackPopupMenu(
        hmenu_root,
        win32::TPM_BOTTOMALIGN | win32::TPM_LEFTALIGN | win32::TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    win32::PostMessageW(hwnd, win32::WM_NULL, 0, 0);
    win32::DestroyMenu(hmenu_root);
}

#[cfg(windows)]
pub(super) fn open_terminal() {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x00000010;
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let _ = Command::new("cmd.exe")
        .arg("/K")
        .current_dir(dir)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn();
}

