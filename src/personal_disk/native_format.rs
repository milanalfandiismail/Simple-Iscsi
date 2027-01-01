use super::gpt::write_gpt_partition;
use super::native_disk::{attach_and_get_volume, detach_handle};
use super::win_ffi::*;
use crate::vhd::VhdBackend;
use std::path::Path;
use std::time::{Duration, Instant};

const MEDIA_TYPE_FIXED: u32 = 12;

pub fn format_ntfs(volume_root: &str, label: &str) -> Result<(), String> {
    let root_w = to_wide(volume_root);
    let fs_w = to_wide("NTFS");
    let label_w = to_wide(label);
    unsafe extern "system" fn format_callback(_cmd: u32, _sub: u32, _info: *mut std::ffi::c_void) -> i32 { 1 }
    type FormatExFn = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u8, u32, unsafe extern "system" fn(u32, u32, *mut std::ffi::c_void) -> i32, *const std::ffi::c_void);
    unsafe {
        let dll = to_wide("fmifs.dll");
        let lib = LoadLibraryW(dll.as_ptr());
        if lib.is_null() { return Err(format!("fmifs.dll gagal dimuat (kode {})", last_error())); }
        let proc = GetProcAddress(lib, b"FormatEx\0".as_ptr());
        if proc.is_null() { FreeLibrary(lib); return Err("FormatEx tidak ditemukan".into()); }
        let f: FormatExFn = std::mem::transmute(proc);
        f(root_w.as_ptr(), MEDIA_TYPE_FIXED, fs_w.as_ptr(), label_w.as_ptr(), 1, 4096, format_callback, std::ptr::null());
        FreeLibrary(lib);
    }
    let start = Instant::now();
    loop {
        if volume_matches(volume_root, label) { return Ok(()); }
        if start.elapsed() > Duration::from_secs(30) {
            return Err(format!("volume belum menjadi NTFS berlabel {}", label));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub fn volume_matches(volume_root: &str, label: &str) -> bool {
    let root_w = to_wide(volume_root);
    let mut vol_name = vec![0u16; 261];
    let mut fs_name = vec![0u16; 261];
    let mut serial = 0u32;
    let mut max_comp = 0u32;
    let mut flags = 0u32;
    let ok = unsafe {
        GetVolumeInformationW(root_w.as_ptr(), vol_name.as_mut_ptr(), vol_name.len() as u32,
            &mut serial, &mut max_comp, &mut flags, fs_name.as_mut_ptr(), fs_name.len() as u32)
    };
    if ok == 0 { return false; }
    wide_to_string(&fs_name).eq_ignore_ascii_case("NTFS") && wide_to_string(&vol_name).eq_ignore_ascii_case(label)
}

pub fn create_and_format_vhd(vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<usize, String> {
    if vhd.exists() {
        std::fs::remove_file(vhd).map_err(|e| format!("gagal menghapus VHD lama: {}", e))?;
    }
    if let Some(parent) = vhd.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("gagal membuat folder VHD: {}", e))?;
    }
    let size = size_gb.checked_mul(1024 * 1024 * 1024).ok_or_else(|| "ukuran Personal Disk terlalu besar".to_string())?;
    VhdBackend::create_dynamic_mountable(&vhd.to_string_lossy(), size).map_err(|e| format!("gagal membuat VHD: {}", e))?;
    if let Err(e) = write_gpt_partition(&vhd.to_string_lossy(), size, "PERSONAL") {
        let _ = std::fs::remove_file(vhd);
        return Err(format!("gagal menulis GPT: {}", e));
    }
    let (volume, handle) = match attach_and_get_volume(vhd, mount_point) {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(vhd);
            return Err(e);
        }
    };
    let mount = format!("{}\\", mount_point.to_string_lossy().trim_end_matches('\\'));
    let result = (|| -> Result<(), String> {
        let drive = (b'M'..=b'Z').rev().map(|c| format!("{}:\\", c as char))
            .find(|d| !Path::new(d).exists()).ok_or_else(|| "tidak ada huruf drive kosong untuk format".to_string())?;
        let ok = unsafe { SetVolumeMountPointW(to_wide(&drive).as_ptr(), to_wide(&volume).as_ptr()) };
        if ok == 0 { return Err(format!("SetVolumeMountPointW drive gagal (kode {})", last_error())); }
        let fmt = format_ntfs(&drive, "PERSONAL");
        unsafe { DeleteVolumeMountPointW(to_wide(&drive).as_ptr()) };
        fmt?;
        if !volume_matches(&volume, "PERSONAL") {
            return Err("verifikasi NTFS gagal".into());
        }
        let _ = unsafe { SetVolumeMountPointW(to_wide(&mount).as_ptr(), to_wide(&volume).as_ptr()) };
        Ok(())
    })();
    if let Err(e) = result {
        let _ = detach_handle(Some(mount_point), handle as HANDLE);
        let _ = std::fs::remove_dir_all(mount_point);
        let _ = std::fs::remove_file(vhd);
        return Err(e);
    }
    Ok(handle as usize)
}
