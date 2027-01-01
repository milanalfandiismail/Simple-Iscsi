use std::path::Path;

#[cfg(windows)]
pub fn create_junction(link: &Path, target: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type HANDLE = *mut c_void;
    type BOOL = i32;
    type DWORD = u32;
    type LPVOID = *mut c_void;

    unsafe extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: DWORD,
            dwShareMode: DWORD,
            lpSecurityAttributes: LPVOID,
            dwCreationDisposition: DWORD,
            dwFlagsAndAttributes: DWORD,
            hTemplateFile: HANDLE,
        ) -> HANDLE;
        fn DeviceIoControl(
            hDevice: HANDLE,
            dwIoControlCode: DWORD,
            lpInBuffer: LPVOID,
            nInBufferSize: DWORD,
            lpOutBuffer: LPVOID,
            nOutBufferSize: DWORD,
            lpBytesReturned: *mut DWORD,
            lpOverlapped: LPVOID,
        ) -> BOOL;
        fn CloseHandle(hObject: HANDLE) -> BOOL;
    }

    const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
    const GENERIC_WRITE: DWORD = 0x4000_0000;
    const SHARE_ALL: DWORD = 0x7;
    const OPEN_EXISTING: DWORD = 3;
    const BACKUP_SEMANTICS: DWORD = 0x0200_0000;
    const OPEN_REPARSE_POINT: DWORD = 0x0020_0000;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    const FSCTL_SET_REPARSE_POINT: DWORD = 0x0009_00A4;

    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("gagal membuat parent {}: {}", parent.display(), e))?;
    }
    if std::fs::symlink_metadata(link).is_ok() {
        super::inject::remove_path_no_follow(link)?;
    }
    std::fs::create_dir(link).map_err(|e| format!("gagal membuat folder junction {}: {}", link.display(), e))?;

    let wide: Vec<u16> = link.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_WRITE,
            SHARE_ALL,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            BACKUP_SEMANTICS | OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        let e = std::io::Error::last_os_error();
        let _ = std::fs::remove_dir(link);
        return Err(format!("gagal membuka {}: {}", link.display(), e));
    }

    let substitute = format!("\\??\\{}", target);
    let subst: Vec<u16> = substitute.encode_utf16().collect();
    let print: Vec<u16> = target.encode_utf16().collect();
    let subst_bytes = (subst.len() * 2) as u16;
    let print_bytes = (print.len() * 2) as u16;
    let path_buffer_bytes = (subst.len() + 1 + print.len() + 1) * 2;
    let reparse_data_len = (8 + path_buffer_bytes) as u16;
    let mut buf = vec![0u8; 8 + reparse_data_len as usize];
    buf[0..4].copy_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf[4..6].copy_from_slice(&reparse_data_len.to_le_bytes());
    buf[8..10].copy_from_slice(&0u16.to_le_bytes());
    buf[10..12].copy_from_slice(&subst_bytes.to_le_bytes());
    buf[12..14].copy_from_slice(&(subst_bytes + 2).to_le_bytes());
    buf[14..16].copy_from_slice(&print_bytes.to_le_bytes());
    let mut off = 16;
    for c in subst.iter().copied().chain(Some(0)).chain(print.iter().copied()).chain(Some(0)) {
        buf[off..off + 2].copy_from_slice(&c.to_le_bytes());
        off += 2;
    }

    let mut returned: DWORD = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_REPARSE_POINT,
            buf.as_mut_ptr() as LPVOID,
            buf.len() as DWORD,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 {
        let e = std::io::Error::last_os_error();
        let _ = std::fs::remove_dir(link);
        return Err(format!("gagal membuat junction {} -> {}: {}", link.display(), target, e));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn create_junction(_link: &Path, _target: &str) -> Result<(), String> {
    Err("junction hanya didukung di Windows".into())
}
