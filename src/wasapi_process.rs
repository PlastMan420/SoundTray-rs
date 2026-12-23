use std::{fmt, os::windows::raw::HANDLE};
use windows::{
    core::{Owned, BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, MAX_PATH, STILL_ACTIVE},
        Media::Audio::ISimpleAudioVolume,
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::Threading::{
            GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::{
            Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_DISPLAYNAME, SHGFI_ICON, SHGFI_SMALLICON},
            WindowsAndMessaging::{DestroyIcon, HICON},
        },
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessManagerError {
    pub message: &'static str,
}

impl fmt::Display for ProcessManagerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for ProcessManagerError {}

pub trait ProcessState {
    fn is_running(&mut self, process_id: u32) -> bool;
    fn get_process_info(&mut self, process_id: u32) -> ProcessInfo;
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    pub process_name: String,
    pub process_icon: HICON,
}

impl Drop for ProcessInfo {
    fn drop(&mut self) {
        if !self.process_icon.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.process_icon);
            }
        }
    }
}

#[derive(Debug)]
pub enum ProcessInfoError {
    OpenProcess(windows::core::Error),
    QueryImageName(windows::core::Error),
    ShellInfo, // SHGetFileInfoW returned 0 (it has no GetLastError)
}

impl fmt::Display for ProcessInfoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenProcess(e) => write!(f, "OpenProcess failed: {e}"),
            Self::QueryImageName(e) => write!(f, "QueryFullProcessImageNameW failed: {e}"),
            Self::ShellInfo => write!(f, "SHGetFileInfoW failed"),
        }
    }
}

pub struct WasapiProcess {
    pub process_id: u32,
    pub process_info: ProcessInfo,
    pub volume_control: ISimpleAudioVolume,
}

impl WasapiProcess {
    pub fn new(process_id: u32, process_info: ProcessInfo, volume_control: ISimpleAudioVolume) -> Self {
        Self {
            process_id,
            process_info,
            volume_control: volume_control,
        }
    }

    pub fn set_master_volume(&self, volume: f32) -> Result<(), windows::core::Error> {
        unsafe { self.volume_control.SetMasterVolume(volume, std::ptr::null()) }
    }
    pub unsafe fn get_master_volume(&self) -> Result<f32, windows::core::Error> {
        self.volume_control.GetMasterVolume()
    }
    pub unsafe fn set_mute(&self, muted: bool) -> Result<(), windows::core::Error> {
        self.volume_control.SetMute(muted, std::ptr::null())
    }
    pub unsafe fn get_mute(&self) -> Result<BOOL, windows::core::Error> {
        self.volume_control.GetMute()
    }
}

pub unsafe fn is_process_running_by_pid(process_id: u32) -> bool {
    // 1. Open a handle with specific access rights
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).expect("Failed to open process.");
    // 2. Check the execution status
    let mut exit_code: u32 = 0;
    let is_running =
        unsafe { GetExitCodeProcess(handle, &mut exit_code) }.is_ok() && exit_code == STILL_ACTIVE.0 as u32;

    // 3. Always clean up the handle
    unsafe {
        let _ = CloseHandle(handle);
    }

    is_running
}

pub unsafe fn get_process_info(pid: u32) -> Result<ProcessInfo, ProcessInfoError> {
    let process =
        Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(ProcessInfoError::OpenProcess)?);

    let mut path = [0u16; MAX_PATH as usize];
    let mut size = MAX_PATH;
    unsafe {
        QueryFullProcessImageNameW(
            *process, // Owned<HANDLE> derefs to HANDLE
            PROCESS_NAME_FORMAT(0),
            PWSTR(path.as_mut_ptr()),
            &mut size,
        )
    }
    .map_err(ProcessInfoError::QueryImageName)?;

    let mut file_info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut file_info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME | SHGFI_ICON | SHGFI_SMALLICON,
        )
    };
    if result == 0 {
        return Err(ProcessInfoError::ShellInfo);
    }

    let len = file_info
        .szDisplayName
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_info.szDisplayName.len());

    Ok(ProcessInfo {
        process_name: String::from_utf16_lossy(&file_info.szDisplayName[..len]),
        process_icon: file_info.hIcon,
    })
    // `process` drops here -> CloseHandle
}
