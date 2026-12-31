use super::*;

pub(super) fn get_windows_drive_size(file: &std::fs::File) -> std::io::Result<u64> {
    use std::os::windows::io::AsRawHandle;

    type HANDLE = *mut std::ffi::c_void;
    type BOOL = std::ffi::c_int;
    type DWORD = std::ffi::c_ulong;
    type LPOVERLAPPED = *mut std::ffi::c_void;
    type LPVOID = *mut std::ffi::c_void;

    extern "system" {
        fn DeviceIoControl(
            hDevice: HANDLE,
            dwIoControlCode: DWORD,
            lpInBuffer: LPVOID,
            nInBufferSize: DWORD,
            lpOutBuffer: LPVOID,
            nOutBufferSize: DWORD,
            lpBytesReturned: *mut DWORD,
            lpOverlapped: LPOVERLAPPED,
        ) -> BOOL;
    }

    const IOCTL_DISK_GET_LENGTH_INFO: DWORD = 0x0007405C;

    let handle = file.as_raw_handle() as HANDLE;
    let mut length: u64 = 0;
    let mut bytes_returned: DWORD = 0;

    let success = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_LENGTH_INFO,
            std::ptr::null_mut(),
            0,
            &mut length as *mut u64 as LPVOID,
            std::mem::size_of::<u64>() as DWORD,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };

    if success != 0 {
        Ok(length)
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(windows)]
pub fn resolve_volume_physical_path(volume_path: &str) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    type HANDLE = *mut std::ffi::c_void;
    type BOOL = std::ffi::c_int;
    type DWORD = std::ffi::c_ulong;
    type LPOVERLAPPED = *mut std::ffi::c_void;
    type LPVOID = *mut std::ffi::c_void;
    extern "system" {
        fn DeviceIoControl(hDevice: HANDLE, dwIoControlCode: DWORD, lpInBuffer: LPVOID, nInBufferSize: DWORD, lpOutBuffer: LPVOID, nOutBufferSize: DWORD, lpBytesReturned: *mut DWORD, lpOverlapped: LPOVERLAPPED) -> BOOL;
    }
    const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: DWORD = 0x00560000;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    use std::os::windows::fs::OpenOptionsExt;
    options.share_mode(1 | 2);
    let file = options.open(volume_path).ok()?;
    let mut buf = [0u64; 128];
    let mut returned: DWORD = 0;
    let ok = unsafe {
        DeviceIoControl(file.as_raw_handle() as HANDLE, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, std::ptr::null_mut(), 0, buf.as_mut_ptr() as LPVOID, (buf.len() * 8) as DWORD, &mut returned, std::ptr::null_mut())
    };
    if ok == 0 || returned < 32 { return None; }
    let disk_number = u32::from_ne_bytes(buf[1].to_ne_bytes()[..4].try_into().ok()?);
    Some(format!("\\\\.\\PhysicalDrive{}", disk_number))
}

#[cfg(not(windows))]
pub fn resolve_volume_physical_path(_volume_path: &str) -> Option<String> { None }
