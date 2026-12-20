use windows::{Win32::{Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM}, Graphics::Gdi::{BeginPaint, COLOR_WINDOW, EndPaint, GetSysColorBrush, PAINTSTRUCT}, System::LibraryLoader::GetModuleHandleW, UI::{Shell::{NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW}, WindowsAndMessaging::{CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DialogBoxParamW, GetClientRect, IDC_ARROW, LoadCursorW, LoadIconW, PostQuitMessage, SWP_NOZORDER, SendMessageW, SetWindowPos, WM_USER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP}}}, core::{PCWSTR, w}};

use crate::{C_INSTANCE, C_MAIN_WINDOW, C_PROCESS_MANAGER, C_TRAY_CONTENT, C_TRAY_POPUP, IDC_SOUNDTRAY, IDD_ABOUTBOX, IDI_SMALL, IDI_SOUNDTRAY, LowordExt, TRAY_GUID, TRAY_WINDOW_CLASS, WM_TRAY_CALLBACK, hotkeydialog::create_hotkey_window, load_resource_icon, register_window_class, resource_name, show_ui_error};

pub fn init_tray(h_main_window: HWND) -> HWND {
  let h_instance = unsafe { GetModuleHandleW(None).expect("Failed to get program instance") };
  let h_tray_window = create_tray_window(h_instance.into(), h_main_window).expect("Failed to create tray window");
  init_tray_icon(h_main_window, h_instance.into());

  h_tray_window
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

pub fn register_tray_window_class(
    instance: HINSTANCE
) -> windows::core::Result<u16> {
  let window_class = WNDCLASSEXW {
      cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
      style: CS_HREDRAW | CS_VREDRAW,
      lpfnWndProc: Some(popup_wnd_proc),
      hInstance: instance,
      hIcon: unsafe { load_resource_icon(instance, IDI_SOUNDTRAY) }?,
      hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
      hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
      lpszMenuName: resource_name(IDC_SOUNDTRAY),
      lpszClassName: TRAY_WINDOW_CLASS,
      hIconSm: unsafe { load_resource_icon(instance, IDI_SMALL) }?,
      ..Default::default()
  };

  register_window_class(&window_class)
}

pub unsafe extern "system" fn popup_wnd_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
      WM_ACTIVATE => {
          let activated = (wparam.0 & 0xFFFF) != 0; // WA_INACTIVE is 0
          if activated {
              C_TRAY_POPUP.with(|popup| {
                  C_PROCESS_MANAGER.with(|pm| {
                      if let Ok(mut guard) = pm.try_borrow_mut() {
                          if let Some(pm) = guard.as_mut() {
                              pm.update_audio_processes_list(popup.get());
                          }
                      }
                  });
              });
          }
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
            match wparam.0.loword() {
                // IDM_ABOUT => {
                //     C_INSTANCE.with(|instance| {
                //         let result = unsafe {
                //             DialogBoxParamW(
                //                 Some(instance.get()),
                //                 resource_name(IDD_ABOUTBOX),
                //                 Some(window),
                //                 Some(about_dialog_proc),
                //                 LPARAM(0),
                //             )
                //         };
                //         if result == -1 {
                //             show_ui_error(w!("Could not open the About dialog."));
                //         }
                //     });
                // }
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
