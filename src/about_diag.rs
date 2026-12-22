use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            DialogBoxParamW, EndDialog, WM_CLOSE, WM_COMMAND, WM_INITDIALOG,
        },
    },
    core::{Error, PCWSTR},
};

use crate::{IDD_ABOUTBOX, IDCANCEL_ID, IDOK_ID, LowordExt};

pub fn show_about_dialog(instance: HINSTANCE) -> windows::core::Result<()> {
    let result = unsafe {
        DialogBoxParamW(
            Some(instance),
            PCWSTR(IDD_ABOUTBOX as usize as *const u16),
            None,
            Some(about_dialog_proc),
            LPARAM(0),
        )
    };

    if result == -1 {
        Err(Error::from_thread())
    } else {
        Ok(())
    }
}

unsafe extern "system" fn about_dialog_proc(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
) -> isize {
    match message {
        WM_INITDIALOG => 1,
        WM_COMMAND => {
            let command_id = wparam.0.loword() as usize;
            if matches!(command_id, IDOK_ID | IDCANCEL_ID) {
                let _ = unsafe { EndDialog(dialog, command_id as isize) };
                1
            } else {
                0
            }
        }
        WM_CLOSE => {
            let _ = unsafe { EndDialog(dialog, IDCANCEL_ID as isize) };
            1
        }
        _ => 0,
    }
}
