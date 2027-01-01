#![allow(non_snake_case)]
use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type BOOL = i32;
pub type DWORD = u32;
pub type ULONG = u32;
pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Guid { pub data1: u32, pub data2: u16, pub data3: u16, pub data4: [u8; 8] }

#[repr(C)]
pub struct VirtualStorageType { pub device_id: u32, pub vendor_id: Guid }

#[repr(C)]
pub struct OpenVirtualDiskParameters { pub version: u32, pub rw_depth: u32 }

#[repr(C)]
pub struct AttachVirtualDiskParameters { pub version: u32, pub reserved: u32 }

pub fn vhd_storage_type() -> VirtualStorageType {
    VirtualStorageType {
        device_id: 2,
        vendor_id: Guid { data1: 0xEC98_4AEC, data2: 0xA0F9, data3: 0x47E9, data4: [0x96, 0x71, 0x71, 0x45, 0xC7, 0x09, 0xBA, 0x7A] },
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[link(name = "virtdisk")]
unsafe extern "system" {
    pub fn OpenVirtualDisk(
        virtual_storage_type: *const VirtualStorageType,
        path: *const u16,
        virtual_disk_access_mask: u32,
        open_virtual_disk_flags: u32,
        parameters: *const OpenVirtualDiskParameters,
        virtual_disk_handle: *mut HANDLE,
    ) -> DWORD;
    pub fn AttachVirtualDisk(
        virtual_disk_handle: HANDLE,
        security_descriptor: *const c_void,
        attach_virtual_disk_flags: u32,
        provider_specific_flags: u32,
        parameters: *const AttachVirtualDiskParameters,
        overlapped: *const c_void,
    ) -> DWORD;
    pub fn DetachVirtualDisk(virtual_disk_handle: HANDLE, flags: u32, provider_specific_flags: u32) -> DWORD;
    pub fn GetVirtualDiskPhysicalPath(virtual_disk_handle: HANDLE, disk_path_size_in_bytes: *mut u32, disk_path: *mut u16) -> DWORD;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn FindFirstVolumeW(volume_name: *mut u16, buffer_length: u32) -> HANDLE;
    pub fn FindNextVolumeW(find_volume: HANDLE, volume_name: *mut u16, buffer_length: u32) -> BOOL;
    pub fn FindVolumeClose(find_volume: HANDLE) -> BOOL;
    pub fn CreateFileW(
        file_name: *const u16,
        desired_access: u32,
        share_mode: u32,
        security_attributes: *const c_void,
        creation_disposition: u32,
        flags_and_attributes: u32,
        template_file: HANDLE,
    ) -> HANDLE;
    pub fn DeviceIoControl(
        device: HANDLE,
        io_control_code: u32,
        in_buffer: *const c_void,
        in_buffer_size: u32,
        out_buffer: *mut c_void,
        out_buffer_size: u32,
        bytes_returned: *mut u32,
        overlapped: *const c_void,
    ) -> BOOL;
    pub fn SetVolumeMountPointW(volume_mount_point: *const u16, volume_name: *const u16) -> BOOL;
    pub fn DeleteVolumeMountPointW(volume_mount_point: *const u16) -> BOOL;
    pub fn GetVolumeNameForVolumeMountPointW(volume_mount_point: *const u16, volume_name: *mut u16, buffer_length: u32) -> BOOL;
    pub fn GetVolumeInformationW(
        root_path_name: *const u16,
        volume_name_buffer: *mut u16,
        volume_name_size: u32,
        volume_serial_number: *mut u32,
        maximum_component_length: *mut u32,
        file_system_flags: *mut u32,
        file_system_name_buffer: *mut u16,
        file_system_name_size: u32,
    ) -> BOOL;
    pub fn CloseHandle(object: HANDLE) -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn LoadLibraryW(path: *const u16) -> HANDLE;
    pub fn GetProcAddress(module: HANDLE, name: *const u8) -> *const std::ffi::c_void;
    pub fn FreeLibrary(module: HANDLE) -> i32;
}

pub fn last_error() -> u32 { unsafe { GetLastError() } }
