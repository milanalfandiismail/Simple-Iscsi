use super::mount::VhdMounter;
use super::win_ffi::*;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const VIRTUAL_DISK_ACCESS_ALL: u32 = 0x003F_0000;
const ATTACH_VIRTUAL_DISK_FLAG_NO_DRIVE_LETTER: u32 = 0x0000_0002;
const OPEN_EXISTING: u32 = 3;
const GENERIC_READ: u32 = 0x8000_0000;
const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;

pub struct NativeMounter {
    mounts: Mutex<HashMap<PathBuf, (PathBuf, usize)>>,
}

impl NativeMounter {
    pub fn new() -> Self { Self { mounts: Mutex::new(HashMap::new()) } }
}

fn open_vhd(vhd: &Path) -> Result<HANDLE, String> {
    let path = to_wide(&vhd.to_string_lossy());
    let storage = vhd_storage_type();
    let params = OpenVirtualDiskParameters { version: 1, rw_depth: 2 };
    let mut handle: HANDLE = std::ptr::null_mut();
    let rc = unsafe { OpenVirtualDisk(&storage, path.as_ptr(), VIRTUAL_DISK_ACCESS_ALL, 0, &params, &mut handle) };
    if rc != 0 {
        return Err(format!("OpenVirtualDisk gagal (kode {}): {}", rc, vhd.display()));
    }
    Ok(handle)
}

fn disk_number_from_vhd(handle: HANDLE) -> Result<u32, String> {
    let mut buf = vec![0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let rc = unsafe { GetVirtualDiskPhysicalPath(handle, &mut bytes, buf.as_mut_ptr()) };
    if rc != 0 {
        return Err(format!("GetVirtualDiskPhysicalPath gagal (kode {})", rc));
    }
    let path = wide_to_string(&buf);
    let digits: String = path.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().map_err(|_| format!("path disk tidak dikenali: {}", path))
}

fn volume_for_disk(disk_number: u32) -> Result<String, String> {
    let start = Instant::now();
    loop {
        let mut name = vec![0u16; 1024];
        let find = unsafe { FindFirstVolumeW(name.as_mut_ptr(), name.len() as u32) };
        if find == INVALID_HANDLE_VALUE {
            if start.elapsed() > Duration::from_secs(8) {
                return Err("volume VHD tidak ditemukan".into());
            }
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        loop {
            let volume = wide_to_string(&name);
            if let Ok(extents) = volume_extents(&volume) {
                if extents.iter().any(|&d| d == disk_number) {
                    unsafe { FindVolumeClose(find) };
                    return Ok(volume);
                }
            }
            let mut next = vec![0u16; 1024];
            let ok = unsafe { FindNextVolumeW(find, next.as_mut_ptr(), next.len() as u32) };
            if ok == 0 { break; }
            name = next;
        }
        unsafe { FindVolumeClose(find) };
        if start.elapsed() > Duration::from_secs(8) {
            return Err(format!("volume untuk PhysicalDrive{} tidak ditemukan", disk_number));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn volume_extents(volume: &str) -> Result<Vec<u32>, String> {
    let path = to_wide(volume.trim_end_matches('\\'));
    let handle = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ, SHARE_READ_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
    if handle == INVALID_HANDLE_VALUE { return Err(format!("gagal membuka volume (kode {})", last_error())); }
    let mut out = vec![0u8; 1024];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(handle, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, std::ptr::null(), 0,
            out.as_mut_ptr() as *mut c_void, out.len() as u32, &mut returned, std::ptr::null())
    };
    unsafe { CloseHandle(handle); }
    if ok == 0 { return Err("IOCTL volume extents gagal".into()); }
    let count = u32::from_le_bytes(out[0..4].try_into().unwrap()) as usize;
    if (returned as usize) < 8 + count * 24 { return Err("extents tidak lengkap".into()); }
    let mut disks = Vec::with_capacity(count);
    for i in 0..count {
        let off = 8 + i * 24;
        disks.push(u32::from_le_bytes(out[off..off + 4].try_into().unwrap()));
    }
    Ok(disks)
}

pub fn attach_vhd(vhd: &Path, mount_point: &Path) -> Result<(), String> {
    let volume = attach_and_get_volume(vhd, mount_point)?;
    let _ = volume;
    Ok(())
}

pub fn attach_and_get_volume(vhd: &Path, mount_point: &Path) -> Result<(String, HANDLE), String> {
    std::fs::create_dir_all(mount_point).map_err(|e| format!("gagal membuat mount point: {}", e))?;
    let handle = open_vhd(vhd)?;
    let params = AttachVirtualDiskParameters { version: 1, reserved: 0 };
    let rc = unsafe { AttachVirtualDisk(handle, std::ptr::null(), ATTACH_VIRTUAL_DISK_FLAG_NO_DRIVE_LETTER, 0, &params, std::ptr::null()) };
    if rc != 0 {
        unsafe { CloseHandle(handle) };
        return Err(format!("AttachVirtualDisk gagal (kode {})", rc));
    }
    let attach_result = (|| -> Result<String, String> {
        let disk = disk_number_from_vhd(handle)?;
        let volume = volume_for_disk(disk)?;
        let mount = format!("{}\\", mount_point.to_string_lossy().trim_end_matches('\\'));
        let volume_w = to_wide(&volume);
        let mount_w = to_wide(&mount);
        let ok = unsafe { SetVolumeMountPointW(mount_w.as_ptr(), volume_w.as_ptr()) };
        if ok == 0 { return Err(format!("SetVolumeMountPointW gagal (kode {})", last_error())); }
        Ok(volume)
    })();
    match attach_result {
        Ok(volume) => Ok((volume, handle)),
        Err(e) => {
            let mount = format!("{}\\", mount_point.to_string_lossy().trim_end_matches('\\'));
            unsafe { DeleteVolumeMountPointW(to_wide(&mount).as_ptr()) };
            unsafe { DetachVirtualDisk(handle, 0, 0); CloseHandle(handle); }
            Err(e)
        }
    }
}

pub fn detach_handle(mount_point: Option<&Path>, handle: HANDLE) -> Result<(), String> {
    if let Some(m) = mount_point {
        let mount = to_wide(&format!("{}\\", m.to_string_lossy().trim_end_matches('\\')));
        unsafe { DeleteVolumeMountPointW(mount.as_ptr()) };
    }
    let rc = unsafe { DetachVirtualDisk(handle, 0, 0) };
    unsafe { CloseHandle(handle) };
    if rc != 0 { return Err(format!("DetachVirtualDisk gagal (kode {})", rc)); }
    Ok(())
}

pub fn detach_vhd(vhd: &Path, mount_point: Option<&Path>) -> Result<(), String> {
    if let Some(m) = mount_point {
        let mount = to_wide(&format!("{}\\", m.to_string_lossy().trim_end_matches('\\')));
        unsafe { DeleteVolumeMountPointW(mount.as_ptr()) };
    }
    let handle = open_vhd(vhd)?;
    detach_handle(None, handle)
}

impl VhdMounter for NativeMounter {
    fn attach(&self, vhd: &Path, mount_point: &Path) -> Result<(), String> {
        let (_, handle) = attach_and_get_volume(vhd, mount_point)?;
        self.mounts.lock().unwrap().insert(vhd.to_path_buf(), (mount_point.to_path_buf(), handle as usize));
        Ok(())
    }

    fn detach(&self, vhd: &Path) -> Result<(), String> {
        let entry = self.mounts.lock().unwrap().remove(vhd);
        match entry {
            Some((mount, handle)) => detach_handle(Some(&mount), handle as HANDLE),
            None => detach_vhd(vhd, None),
        }
    }

    fn create_and_format(&self, vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<(), String> {
        let handle = super::native_format::create_and_format_vhd(vhd, size_gb, mount_point)?;
        self.mounts.lock().unwrap().insert(vhd.to_path_buf(), (mount_point.to_path_buf(), handle));
        Ok(())
    }
}
