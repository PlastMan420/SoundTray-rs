use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, CreateSolidBrush, EndPaint, PAINTSTRUCT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD,
                NIM_DELETE, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, LoadCursorW, LoadIconW, PostQuitMessage,
                SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, IDC_ARROW, SWP_NOZORDER, SW_HIDE, WM_ACTIVATE,
                WM_COMMAND, WM_DESTROY, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
};

use crate::{
    about_diag::show_about_dialog, hotkeydialog::create_hotkey_window, load_resource_icon, register_window_class,
    resource_name, show_ui_error, LowordExt, C_PROCESS_MANAGER, C_TRAY, IDC_SOUNDTRAY, IDI_SMALL, IDI_SOUNDTRAY,
    IDM_ABOUT, IDM_EXIT, IDM_HOTKEY, TRAY_GUID, TRAY_WINDOW_CLASS, WM_TRAY_CALLBACK,
};

pub struct TrayWindow {
    pub h_tray_window: HWND,
    pub h_content_window: HWND,
    pub s_tray_icon: NOTIFYICONDATAW,
}

impl Drop for TrayWindow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.h_tray_window);
            Shell_NotifyIconW(NIM_DELETE, &self.s_tray_icon);
        }
    }
}

pub fn create_tray(h_main_window: HWND) -> windows::core::Result<TrayWindow> {
    let h_instance = unsafe { GetModuleHandleW(None)? };
    let h_tray_window = create_tray_window(h_instance.into(), h_main_window)?;
    let s_tray_icon = unsafe { init_tray_icon(h_main_window, h_instance.into())? };

    Ok(TrayWindow {
        h_tray_window,
        h_content_window: HWND::default(),
        s_tray_icon,
    })
}

pub fn create_tray_window(instance: HINSTANCE, owner: HWND) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            TRAY_WINDOW_CLASS,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            500,
            300,
            Some(owner),
            None,
            Some(instance),
            None,
        )
    }
}

pub unsafe fn init_tray_icon(hwnd: HWND, h_instance: HINSTANCE) -> windows::core::Result<NOTIFYICONDATAW> {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_GUID,
        uCallbackMessage: WM_TRAY_CALLBACK,
        guidItem: TRAY_GUID,
        dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON,
        hIcon: LoadIconW(Some(h_instance), PCWSTR(IDI_SOUNDTRAY as *const u16))?,
        ..Default::default()
    };

    let tip: Vec<u16> = "My Application".encode_utf16().chain(Some(0)).collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);

    if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
        log::error!("Failed to add the tray icon");
    }

    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;

    if !Shell_NotifyIconW(NIM_SETVERSION, &nid).as_bool() {
        log::warn!("Failed to set the tray icon version");
    }

    Ok(nid)
}

pub fn register_tray_window_class(instance: HINSTANCE) -> windows::core::Result<u16> {
    let window_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(popup_wnd_proc),
        hInstance: instance,
        hIcon: unsafe { load_resource_icon(instance, IDI_SOUNDTRAY) }?,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        hbrBackground: unsafe { CreateSolidBrush(COLORREF(0x00FFFFFF)) },
        lpszMenuName: resource_name(IDC_SOUNDTRAY),
        lpszClassName: TRAY_WINDOW_CLASS,
        hIconSm: unsafe { load_resource_icon(instance, IDI_SMALL) }?,
        ..Default::default()
    };

    register_window_class(&window_class)
}

fn update_audio_processes() {
    let Some(hwnd) = C_TRAY.with(|tray| tray.try_borrow().ok()?.as_ref().map(|tray| tray.h_tray_window)) else {
        return;
    };

    C_PROCESS_MANAGER.with(|pm| {
        let Ok(mut guard) = pm.try_borrow_mut() else {
            return;
        };

        let Some(pm) = guard.as_mut() else {
            return;
        };

        pm.update_audio_processes_list(hwnd);
    });
}

pub unsafe extern "system" fn popup_wnd_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ACTIVATE => {
            let activated = (wparam.0 & 0xFFFF) != 0; // WA_INACTIVE is 0
            if activated {
                update_audio_processes();
            } else {
                let _ = unsafe { ShowWindow(window, SW_HIDE) };
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_SIZE => {
            let hwnd_content = C_TRAY.with(|tray| {
                tray.try_borrow()
                    .ok()
                    .and_then(|tray| tray.as_ref().map(|tray| tray.h_content_window))
                    .unwrap_or_default()
            });

            if !hwnd_content.is_invalid() {
                let mut rect = RECT::default();

                unsafe {
                    GetClientRect(window, &mut rect);

                    let width = rect.right - rect.left;
                    let height = rect.bottom - rect.top;

                    SetWindowPos(hwnd_content, None, 0, 40, width, (height - 40).max(0), SWP_NOZORDER);
                }
                update_audio_processes();
            }

            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(window, &mut paint);
                let _ = EndPaint(window, &paint);
                DefWindowProcW(window, message, wparam, lparam)
            }
        }
        WM_COMMAND => {
            match wparam.0.loword() {
                id if id == IDM_ABOUT as u32 => {
                    let result =
                        unsafe { GetModuleHandleW(None) }.and_then(|instance| show_about_dialog(instance.into()));
                    if let Err(error) = result {
                        log::error!("Could not open the About dialog: {error}");
                        show_ui_error(w!("Could not open the About dialog."));
                    }
                }
                id if id == IDM_HOTKEY as u32 => {
                    let result =
                        unsafe { GetModuleHandleW(None) }.and_then(|instance| create_hotkey_window(instance.into()));
                    if let Err(error) = result {
                        log::error!("Could not open the hotkey dialog: {error}");
                        show_ui_error(w!("Could not open the hotkey dialog."));
                    }
                }
                id if id == IDM_EXIT as u32 => {
                    let _ = unsafe { DestroyWindow(window) };
                }
                _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
