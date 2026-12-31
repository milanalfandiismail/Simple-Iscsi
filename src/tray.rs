use std::sync::Arc;
use tracing::{info, error};
use crate::service_manager::ServiceManager;
#[cfg(windows)]
use win32_api::{win32, TrayAppState, TRAY_STATE};
#[cfg(windows)]
use win32_window::{create_notify_icon_data, remove_tray_icon, to_wide_str, wnd_proc};
#[cfg(windows)]
mod win32_api;
#[cfg(windows)]
mod win32_window;
#[cfg(windows)]
mod win32_menu;

pub fn open_browser(url: &str) {
    info!("Membuka browser ke: {}", url);
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", url])
        .spawn();
}


#[cfg(windows)]
pub fn run_tray(
    service_manager: Arc<ServiceManager>,
    dashboard_url: String,
    runtime_handle: tokio::runtime::Handle,
) -> Result<(), Box<dyn std::error::Error>> {
    info!("Menginisialisasi Windows System Tray GUI secara native...");

    let _ = TRAY_STATE.set(TrayAppState {
        service_manager,
        dashboard_url,
        runtime_handle,
    });

    unsafe {
        let hinstance = win32::GetModuleHandleW(std::ptr::null());
        let class_name = to_wide_str("SimpleIscsiTrayWindowClass");

        let mut wc: win32::WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinstance;
        wc.lpszClassName = class_name.as_ptr();

        win32::RegisterClassW(&wc);

        let window_title = to_wide_str("Simple-iSCSI Tray Helper");
        let hwnd = win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            hinstance,
            std::ptr::null_mut(),
        );

        if hwnd == 0 {
            error!("Gagal membuat hidden window untuk System Tray");
            return Err("Gagal membuat window tray".into());
        }

        let nid = create_notify_icon_data(hwnd);
        let res = win32::Shell_NotifyIconW(win32::NIM_ADD, &nid);
        if res == 0 {
            error!("Gagal menambahkan ikon ke System Tray (Shell_NotifyIconW gagal)");
            return Err("Shell_NotifyIconW gagal".into());
        }

        info!("✅ Windows System Tray aktif di area notifikasi taskbar (Native Win32).");

        // Windows Message Pump Loop
        let mut msg: win32::MSG = std::mem::zeroed();
        while win32::GetMessageW(&mut msg, 0, 0, 0) > 0 {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }

        remove_tray_icon(hwnd);
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn run_tray(
    _service_manager: Arc<ServiceManager>,
    _dashboard_url: String,
    _runtime_handle: tokio::runtime::Handle,
) -> Result<(), Box<dyn std::error::Error>> {
    info!("System Tray hanya aktif di platform Windows.");
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
