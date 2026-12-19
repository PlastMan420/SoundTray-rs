#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
      Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM}, Graphics::Gdi::{BeginPaint, COLOR_WINDOW, EndPaint, GetSysColorBrush, PAINTSTRUCT},
      System::LibraryLoader::GetModuleHandleW,
      UI::WindowsAndMessaging::{CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DialogBoxParamW, DispatchMessageW, EndDialog, GetClientRect, GetMessageW, HACCEL, HICON, HWND_MESSAGE, IDC_ARROW, LoadAcceleratorsW, LoadCursorW, LoadIconW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostQuitMessage, RegisterClassExW, SWP_NOZORDER, SendMessageW, SetWindowPos, TranslateAcceleratorW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_INITDIALOG, WM_LBUTTONUP, WM_PAINT, WM_SIZE, WM_USER, WM_VSCROLL, WNDCLASSEXW, WNDPROC, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP},
    }, core::{Error, GUID, PCWSTR, w},
};
use windows::Win32::System::Com::{CoUninitialize};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIN_SELECT, NIIF_LARGE_ICON, NIIF_USER,
    NIM_ADD, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};

mod wasapi_process;
mod processmgr;
mod audiocontrol;
mod config;
mod hotkeydialog;
mod logger;

use processmgr::ProcessManager;
use hotkeydialog:: create_hotkey_window;

const MAIN_WINDOW_CLASS: PCWSTR = w!("soundtray__mainwindow");
const TRAY_WINDOW_CLASS: PCWSTR = w!("soundtray__childwindow");
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;

const IDI_SOUNDTRAY: u16 = 107;
const IDI_SMALL: u16 = 108;
const IDC_SOUNDTRAY: u16 = 109;
const IDD_ABOUTBOX: u16 = 103;
const IDM_ABOUT: u16 = 104;
const IDM_EXIT: u16 = 105;
const IDM_HOTKEY: u16 = 115;
const ID_HOTKEY_EXPAND: usize = 201;
const IDCANCEL_ID: usize = 2;
const IDOK_ID: usize = 1;
const TRAY_GUID: GUID = GUID::from_values(
    0x12345678,
    0x1234,
    0x5678,
    [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0],
);

thread_local! {
  static C_PROCESS_MANAGER: RefCell<Option<ProcessManager>> = const { RefCell::new(None) };
  static C_INSTANCE: Cell<HINSTANCE> = Cell::new(HINSTANCE::default());
  static C_MAIN_WINDOW: Cell<HWND> = Cell::new(HWND::default());
  static C_TRAY_POPUP: Cell<HWND> = Cell::new(HWND::default());
  static C_TRAY_CONTENT: Cell<HWND> = Cell::new(HWND::default());
}

fn main() -> windows::core::Result<()> {
    unsafe {
      let h_instance = GetModuleHandleW(None)?;

      register_main_window_class(h_instance.into(), Some(wnd_proc))?;
      register_tray_window_class(h_instance.into(), Some(popup_wnd_proc))?;
      hotkeydialog::register_hotkey_window_class(h_instance.into())?;

      let h_main_window = create_main_window(h_instance.into())?;
      let h_tray_window = create_tray_window(h_instance.into(), h_main_window)?;
      init_tray_icon(h_main_window, h_instance.into());

      C_INSTANCE.with(|instance| instance.set(h_instance.into()));
      C_MAIN_WINDOW.with(|window| window.set(h_main_window));
      C_TRAY_POPUP.with(|window| window.set(h_tray_window));

      init_process_manager(h_tray_window);

      // event loop
      let mut msg = MSG::default();
      let h_accel_table: HACCEL =
          LoadAcceleratorsW(Some(h_instance.into()), PCWSTR(IDC_SOUNDTRAY as *const u16))?;

      while GetMessageW(&mut msg, Some(HWND::default()), 0, 0).as_bool() {
          if TranslateAcceleratorW(msg.hwnd, h_accel_table, &msg) == 0 {
              let _ = TranslateMessage(&msg);
              DispatchMessageW(&msg);
          }
      }

      CoUninitialize();
    } // unsafe


    Ok(())
}

/// Accepts tray popup window handle.
pub fn init_process_manager(hwnd: HWND) {
  C_PROCESS_MANAGER.with(|c| *c.borrow_mut() = Some(ProcessManager::new(hwnd)));
}

pub fn register_main_window_class(
    instance: HINSTANCE,
    window_proc: WNDPROC,
) -> windows::core::Result<u16> {
    let window_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: window_proc,
        hInstance: instance,
        hIcon: load_resource_icon(instance, IDI_SOUNDTRAY)?,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
        lpszMenuName: resource_name(IDC_SOUNDTRAY),
        lpszClassName: MAIN_WINDOW_CLASS,
        hIconSm: load_resource_icon(instance, IDI_SMALL)?,
        ..Default::default()
    };

    register_window_class(&window_class)
}

pub fn register_tray_window_class(
    instance: HINSTANCE,
    window_proc: WNDPROC,
) -> windows::core::Result<u16> {
    let window_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: window_proc,
        hInstance: instance,
        hIcon: load_resource_icon(instance, IDI_SOUNDTRAY)?,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
        lpszMenuName: resource_name(IDC_SOUNDTRAY),
        lpszClassName: TRAY_WINDOW_CLASS,
        hIconSm: load_resource_icon(instance, IDI_SMALL)?,
        ..Default::default()
    };

    register_window_class(&window_class)
}

pub unsafe extern "system" fn wnd_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TRAY_CALLBACK => {
            let event = loword(lparam.0 as usize) as u32;
            if matches!(event, WM_LBUTTONUP | NIN_SELECT) {
              C_PROCESS_MANAGER.with(|pm| {
                  if let Ok(mut guard) = pm.try_borrow_mut() {
                      if let Some(pm) = guard.as_mut() {
                          pm.show_tray_popup();
                      }
                  }
              });
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
          C_PROCESS_MANAGER.with(|pm| {
              if let Ok(mut guard) = pm.try_borrow_mut() {
                  if let Some(pm) = guard.as_mut() {
                      pm.show_tray_popup();
                  }
              }
          });
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(window, &mut paint);
                let _ = EndPaint(window, &paint);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

pub unsafe extern "system" fn popup_wnd_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ACTIVATE => {
          C_TRAY_POPUP.with(|popup| {
              C_PROCESS_MANAGER.with(|pm| {
                  if let Ok(mut guard) = pm.try_borrow_mut() {
                      if let Some(pm) = guard.as_mut() {
                        pm.update_audio_processes_list(popup.get())
                      }
                  }
              });
          });
          unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_SIZE => {
            C_TRAY_CONTENT.with(|content| {
                let content = content.get();
                if !content.0.is_null() {
                    let mut client = RECT::default();
                    if unsafe { GetClientRect(window, &mut client) }.is_ok() {
                        let width = client.right - client.left;
                        let height = (client.bottom - client.top - 40).max(0);
                        let _ = unsafe {
                            SetWindowPos(content, None, 0, 40, width, height, SWP_NOZORDER)
                        };
                    }
                }
            });
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(window, &mut paint);
                let _ = EndPaint(window, &paint);
                DefWindowProcW(window, message, wparam, lparam)
            }
        }
        WM_VSCROLL => {
          let slider = HWND(lparam.0 as _);
          if !slider.0.is_null() {
            let position = unsafe { SendMessageW(slider, WM_USER, None, None) }.0 as i32;
              C_PROCESS_MANAGER.with(|pm| {
                  if let Ok(mut guard) = pm.try_borrow_mut() {
                      if let Some(pm) = guard.as_mut() {
                          pm.show_tray_popup();
                      }
                  }
              });
          }
          LRESULT(0)
        }
        WM_COMMAND => {
            match loword(wparam.0) {
                IDM_ABOUT => {
                    C_INSTANCE.with(|instance| {
                        let result = unsafe {
                            DialogBoxParamW(
                                Some(instance.get()),
                                resource_name(IDD_ABOUTBOX),
                                Some(window),
                                Some(about_dialog_proc),
                                LPARAM(0),
                            )
                        };
                        if result == -1 {
                            show_ui_error(w!("Could not open the About dialog."));
                        }
                    });
                }
                IDM_HOTKEY => {
                    let result = C_INSTANCE.with(|instance| {
                        C_MAIN_WINDOW.with(|main| create_hotkey_window(instance.get(), Some(main.get())))
                    });
                    if result.is_err() {
                        show_ui_error(w!("Could not open the hotkey dialog."));
                    }
                }
                IDM_EXIT => {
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

unsafe extern "system" fn about_dialog_proc(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
) -> isize {
    match message {
        WM_INITDIALOG => 1,
        WM_COMMAND if matches!(loword(wparam.0) as usize, IDOK_ID | IDCANCEL_ID) => {
            let _ = unsafe { EndDialog(dialog, loword(wparam.0) as isize) };
            1
        }
        _ => 0,
    }
}

pub fn init_tray_icon(hwnd: HWND, h_instance: HINSTANCE) {
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_GUID,
            uCallbackMessage: WM_TRAY_CALLBACK,
            guidItem: TRAY_GUID,
            dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON,
            hIcon: LoadIconW(Some(h_instance), PCWSTR(IDI_SOUNDTRAY as *const u16))
                .expect("Failed to load tray icon resource"),
            ..Default::default()
        };

        let tip: Vec<u16> = "My Application".encode_utf16().chain(Some(0)).collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);

        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
    }
}

fn loword(value: usize) -> u16 {
    value as u16
}

fn show_ui_error(message: PCWSTR) {
    unsafe {
        MessageBoxW(None, message, w!("SoundTray"), MB_OK | MB_ICONERROR);
    }
}

fn load_resource_icon(instance: HINSTANCE, resource_id: u16) -> windows::core::Result<HICON> {
    unsafe { LoadIconW(Some(instance), resource_name(resource_id)) }
}

fn resource_name(resource_id: u16) -> PCWSTR {
    PCWSTR(resource_id as usize as *const u16)
}

pub fn create_main_window(instance: HINSTANCE) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            MAIN_WINDOW_CLASS,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )
    }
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

pub fn set_tray_content_window(window: HWND) {
    C_TRAY_CONTENT.with(|content| content.set(window));
}

fn register_window_class(window_class: &WNDCLASSEXW) -> windows::core::Result<u16> {
    let atom = unsafe { RegisterClassExW(window_class) };
    if atom == 0 {
        Err(Error::from_thread())
    } else {
        Ok(atom)
    }
}
