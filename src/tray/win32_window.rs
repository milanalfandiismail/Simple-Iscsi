use super::*;
use super::win32_api::*;
use super::win32_menu::{open_terminal, show_tray_menu};

pub(super) fn to_wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub(super) unsafe fn create_notify_icon_data(hwnd: win32::HWND) -> win32::NOTIFYICONDATAW {
    let mut nid: win32::NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<win32::NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = win32::NIF_MESSAGE | win32::NIF_ICON | win32::NIF_TIP;
    nid.uCallbackMessage = win32::WM_TRAY_CALLBACK;
    
    // Load standard application icon directly from Windows without requiring .rc resource
    nid.hIcon = win32::LoadIconW(0, win32::IDI_APPLICATION as *const u16);
    
    let tip = "Simple-iSCSI Diskless Server".encode_utf16().collect::<Vec<u16>>();
    for (i, &c) in tip.iter().enumerate().take(127) {
        nid.szTip[i] = c;
    }
    nid
}

#[cfg(windows)]
pub(super) unsafe fn remove_tray_icon(hwnd: win32::HWND) {
    let mut nid: win32::NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<win32::NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    win32::Shell_NotifyIconW(win32::NIM_DELETE, &nid);
}


#[cfg(windows)]
pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: win32::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        win32::WM_TRAY_CALLBACK => {
            let event = lparam as u32;
            if event == win32::WM_RBUTTONUP || event == win32::WM_CONTEXTMENU {
                show_tray_menu(hwnd);
            } else if event == win32::WM_LBUTTONDBLCLK {
                if let Some(state) = TRAY_STATE.get() {
                    open_browser(&state.dashboard_url);
                }
            }
            0
        }
        win32::WM_COMMAND => {
            let id = wparam & 0xFFFF;
            if let Some(state) = TRAY_STATE.get() {
                match id {
                    ID_DASHBOARD => {
                        open_browser(&state.dashboard_url);
                    }
                    ID_START_ALL => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.start_all().await;
                        });
                    }
                    ID_STOP_ALL => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.stop_all().await;
                        });
                    }
                    ID_RESTART_ALL => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.restart_all().await;
                        });
                    }
                    ID_START_DHCP => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.start_dhcp().await;
                        });
                    }
                    ID_STOP_DHCP => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.stop_dhcp().await;
                        });
                    }
                    ID_RESTART_DHCP => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.restart_dhcp().await;
                        });
                    }
                    ID_START_TFTP => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.start_tftp().await;
                        });
                    }
                    ID_STOP_TFTP => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.stop_tftp().await;
                        });
                    }
                    ID_RESTART_TFTP => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.restart_tftp().await;
                        });
                    }
                    ID_START_ISCSI => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.start_iscsi().await;
                        });
                    }
                    ID_STOP_ISCSI => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.stop_iscsi().await;
                        });
                    }
                    ID_RESTART_ISCSI => {
                        let sm = state.service_manager.clone();
                        state.runtime_handle.spawn(async move {
                            sm.restart_iscsi().await;
                        });
                    }
                    ID_OPEN_LOG => {
                        if let Some(state) = TRAY_STATE.get() {
                            open_browser(&format!("{}/#logs", state.dashboard_url));
                        }
                    }
                    ID_OPEN_TERMINAL => {
                        open_terminal();
                    }
                    ID_EXIT => {
                        info!("Menutup aplikasi Simple-Iscsi dari System Tray.");
                        remove_tray_icon(hwnd);
                        std::process::exit(0);
                    }
                    _ => {}
                }
            }
            0
        }
        win32::WM_DESTROY => {
            remove_tray_icon(hwnd);
            win32::PostQuitMessage(0);
            0
        }
        _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

