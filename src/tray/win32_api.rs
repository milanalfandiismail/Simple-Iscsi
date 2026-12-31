use std::sync::{Arc, OnceLock};
use crate::service_manager::ServiceManager;

pub(super) mod win32 {
    pub type HWND = isize;
    pub type HMENU = isize;
    pub type HICON = isize;
    pub type HINSTANCE = isize;
    pub type HCURSOR = isize;
    pub type HBRUSH = isize;
    pub type BOOL = i32;

    pub const WM_APP: u32 = 0x8000;
    pub const WM_TRAY_CALLBACK: u32 = WM_APP + 100;
    pub const WM_COMMAND: u32 = 0x0111;
    pub const WM_RBUTTONUP: u32 = 0x0205;
    pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
    pub const WM_CONTEXTMENU: u32 = 0x007B;
    pub const WM_DESTROY: u32 = 0x0002;
    pub const WM_NULL: u32 = 0x0000;

    pub const NIM_ADD: u32 = 0x00000000;
    pub const NIM_MODIFY: u32 = 0x00000001;
    pub const NIM_DELETE: u32 = 0x00000002;

    pub const NIF_MESSAGE: u32 = 0x00000001;
    pub const NIF_ICON: u32 = 0x00000002;
    pub const NIF_TIP: u32 = 0x00000004;

    pub const MF_STRING: u32 = 0x00000000;
    pub const MF_GRAYED: u32 = 0x00000001;
    pub const MF_CHECKED: u32 = 0x00000008;
    pub const MF_POPUP: u32 = 0x00000010;
    pub const MF_SEPARATOR: u32 = 0x00000800;

    pub const TPM_LEFTALIGN: u32 = 0x0000;
    pub const TPM_BOTTOMALIGN: u32 = 0x0020;
    pub const TPM_RIGHTBUTTON: u32 = 0x0002;

    pub const IDI_APPLICATION: usize = 32512;

    #[repr(C)]
    pub struct POINT {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    pub struct MSG {
        pub hwnd: HWND,
        pub message: u32,
        pub wParam: usize,
        pub lParam: isize,
        pub time: u32,
        pub pt: POINT,
    }

    #[repr(C)]
    pub struct WNDCLASSW {
        pub style: u32,
        pub lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
        pub cbClsExtra: i32,
        pub cbWndExtra: i32,
        pub hInstance: HINSTANCE,
        pub hIcon: HICON,
        pub hCursor: HCURSOR,
        pub hbrBackground: HBRUSH,
        pub lpszMenuName: *const u16,
        pub lpszClassName: *const u16,
    }

    #[repr(C)]
    pub struct NOTIFYICONDATAW {
        pub cbSize: u32,
        pub hWnd: HWND,
        pub uID: u32,
        pub uFlags: u32,
        pub uCallbackMessage: u32,
        pub hIcon: HICON,
        pub szTip: [u16; 128],
        pub dwState: u32,
        pub dwStateMask: u32,
        pub szInfo: [u16; 256],
        pub uTimeoutOrVersion: u32,
        pub szInfoTitle: [u16; 64],
        pub dwInfoFlags: u32,
        pub guidItem: [u8; 16],
        pub hBalloonIcon: HICON,
    }

    #[link(name = "user32")]
    #[link(name = "kernel32")]
    #[link(name = "shell32")]
    extern "system" {
        pub fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
        pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
        pub fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            X: i32,
            Y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: HWND,
            hMenu: HMENU,
            hInstance: HINSTANCE,
            lpParam: *mut std::ffi::c_void,
        ) -> HWND;
        pub fn DefWindowProcW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
        pub fn PostQuitMessage(nExitCode: i32);
        pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> BOOL;
        pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
        pub fn DispatchMessageW(lpMsg: *const MSG) -> isize;
        pub fn CreatePopupMenu() -> HMENU;
        pub fn AppendMenuW(hMenu: HMENU, uFlags: u32, uIDNewItem: usize, lpNewItem: *const u16) -> BOOL;
        pub fn DestroyMenu(hMenu: HMENU) -> BOOL;
        pub fn TrackPopupMenu(
            hMenu: HMENU,
            uFlags: u32,
            x: i32,
            y: i32,
            nReserved: i32,
            hWnd: HWND,
            prcRect: *const std::ffi::c_void,
        ) -> BOOL;
        pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
        pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
        pub fn PostMessageW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> BOOL;
        pub fn LoadIconW(hInstance: HINSTANCE, lpIconName: *const u16) -> HICON;
        pub fn Shell_NotifyIconW(dwMessage: u32, lpData: *const NOTIFYICONDATAW) -> BOOL;
    }
}

#[cfg(windows)]
pub(super) struct TrayAppState {
    pub(super) service_manager: Arc<ServiceManager>,
    pub(super) dashboard_url: String,
    pub(super) runtime_handle: tokio::runtime::Handle,
}

#[cfg(windows)]
pub(super) static TRAY_STATE: OnceLock<TrayAppState> = OnceLock::new();

pub(super) const ID_DASHBOARD: usize = 1001;

pub(super) const ID_START_ALL: usize = 1002;
pub(super) const ID_STOP_ALL: usize = 1003;
pub(super) const ID_RESTART_ALL: usize = 1004;

pub(super) const ID_START_DHCP: usize = 1011;
pub(super) const ID_STOP_DHCP: usize = 1012;
pub(super) const ID_RESTART_DHCP: usize = 1013;

pub(super) const ID_START_TFTP: usize = 1021;
pub(super) const ID_STOP_TFTP: usize = 1022;
pub(super) const ID_RESTART_TFTP: usize = 1023;

pub(super) const ID_START_ISCSI: usize = 1031;
pub(super) const ID_STOP_ISCSI: usize = 1032;
pub(super) const ID_RESTART_ISCSI: usize = 1033;

pub(super) const ID_OPEN_LOG: usize = 1042;
pub(super) const ID_OPEN_TERMINAL: usize = 1043;
pub(super) const ID_EXIT: usize = 1041;

