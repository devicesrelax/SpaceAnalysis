use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::UI::Shell::{
    SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
    SHFILEOPSTRUCTW,
};

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub letter: char,
    pub root: String,
    pub label: String,
    pub fs_name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub drive_type: u32,
}

impl DriveInfo {
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.free_bytes)
    }

    pub fn type_label(&self) -> &'static str {
        match self.drive_type {
            2 => "Removable",
            3 => "Local Disk",
            4 => "Network",
            5 => "CD-ROM",
            6 => "RAM Disk",
            _ => "Drive",
        }
    }
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn list_drives() -> Vec<DriveInfo> {
    let mut drives = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let wide_root = to_wide_null(&root);

        let drive_type = unsafe { GetDriveTypeW(wide_root.as_ptr()) };
        if drive_type <= 1 {
            continue;
        }

        let mut free_avail = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        let ok_space = unsafe {
            GetDiskFreeSpaceExW(
                wide_root.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                &mut total_free,
            )
        };

        let mut vol_name = [0u16; 260];
        let mut fs_name = [0u16; 64];
        let ok_vol = unsafe {
            GetVolumeInformationW(
                wide_root.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };

        let label = if ok_vol != 0 {
            let len = vol_name.iter().position(|&c| c == 0).unwrap_or(0);
            String::from_utf16_lossy(&vol_name[..len])
        } else {
            String::new()
        };

        let fs = if ok_vol != 0 {
            let len = fs_name.iter().position(|&c| c == 0).unwrap_or(0);
            String::from_utf16_lossy(&fs_name[..len])
        } else {
            String::new()
        };

        if ok_space != 0 || drive_type == 3 {
            drives.push(DriveInfo {
                letter,
                root,
                label,
                fs_name: fs,
                total_bytes,
                free_bytes: total_free,
                drive_type,
            });
        }
    }
    drives
}

pub fn open_in_explorer(path: &str) {
    let p = Path::new(path);
    if p.exists() {
        let _ = Command::new("explorer.exe")
            .arg(format!("/select,{}", path))
            .spawn();
    } else if let Some(parent) = p.parent() {
        let _ = Command::new("explorer.exe").arg(parent).spawn();
    }
}

pub fn move_to_recycle_bin(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err("Path does not exist".to_string());
    }
    // SHFileOperationW requires double-null-terminated string
    let mut wide: Vec<u16> = OsStr::new(path).encode_wide().collect();
    wide.push(0);
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: wide.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };

    let res = unsafe { SHFileOperationW(&mut op) };
    if res == 0 && op.fAnyOperationsAborted == 0 {
        Ok(())
    } else {
        Err(format!("SHFileOperationW failed with code {}", res))
    }
}
