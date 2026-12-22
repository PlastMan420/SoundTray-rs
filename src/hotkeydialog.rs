use std::io;
use std::os::windows::ffi::OsStrExt;

use windows::core::{w, Error, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::WindowsProgramming::WritePrivateProfileStringW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_CONTROL, MOD_SHIFT, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, SetFocus};

use crate::{
    C_MAIN_WINDOW, ID_HOTKEY_EXPAND,
    config::{get_ini_path, vk_to_hotkey_string, INI_KEY, INI_SECTION},
    show_ui_error,
};

const HOTKEY_WINDOW_CLASS: PCWSTR = w!("soundtray__HotkeyWindow");
pub fn register_hotkey_window_class(instance: HINSTANCE) -> windows::core::Result<u16> {
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let window_class = WNDCLASSW {
      lpfnWndProc: Some(hotkey_window_proc),
      hInstance: instance,
      hCursor: cursor,
      lpszClassName: HOTKEY_WINDOW_CLASS,
      ..Default::default()
    };

    let atom = unsafe { RegisterClassW(&window_class) };
    if atom == 0 {
      Err(Error::from_thread())
    } else {
      Ok(atom)
    }
}

pub fn create_hotkey_window(instance: HINSTANCE) -> windows::core::Result<HWND> {
    let window = unsafe {
      CreateWindowExW(
        WS_EX_TOPMOST,
        HOTKEY_WINDOW_CLASS,
        w!("Set Hotkey"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        300,
        120,
        None,
        None,
        Some(instance),
        None,
      )?
    };

    let modifier_label = unsafe {
        CreateWindowExW(
          WINDOW_EX_STYLE::default(),
          w!("STATIC"),
          w!("CTRL + SHIFT +"),
          WS_CHILD | WS_VISIBLE,
          10,
          10,
          100,
          12,
          Some(window),
          None,
          Some(instance),
          None,
        )
    };
    let _modifier_label = match modifier_label {
        Ok(label) => label,
        Err(error) => {
          unsafe { DestroyWindow(window) };
          return Err(error);
        }
    };

    let prompt_label = unsafe {
      CreateWindowExW(
        WINDOW_EX_STYLE::default(),
        w!("STATIC"),
        w!("Press a key..."),
        WS_CHILD | WS_VISIBLE,
        10,
        30,
        150,
        12,
        Some(window),
        None,
        Some(instance),
        None,
      )
    };
    if let Err(error) = prompt_label {
      unsafe { DestroyWindow(window) };
      return Err(error);
    }

  unsafe {
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    SetFocus(Some(window));
  }

  Ok(window)
}

pub fn register_popup_tray_hotkey(window: HWND, key: u32) -> windows::core::Result<()> {
    unsafe { RegisterHotKey(Some(window), ID_HOTKEY_EXPAND as i32, MOD_CONTROL | MOD_SHIFT, key) }
}

pub fn unregister_popup_tray_hotkey(window: HWND) -> windows::core::Result<()> {
    unsafe { UnregisterHotKey(Some(window), ID_HOTKEY_EXPAND as i32) }
}

pub fn update_popup_tray_hotkey(window: HWND, key: u32) -> io::Result<()> {
    let _ = unregister_popup_tray_hotkey(window);
    register_popup_tray_hotkey(window, key).map_err(io::Error::other)?;

    let path = get_ini_path()?;
    let path_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let section_wide: Vec<u16> = INI_SECTION.encode_utf16().chain(Some(0)).collect();
    let key_wide: Vec<u16> = INI_KEY.encode_utf16().chain(Some(0)).collect();
    let hotkey = vk_to_hotkey_string(key);
    let hotkey_wide: Vec<u16> = hotkey.encode_utf16().chain(Some(0)).collect();

    unsafe {
        WritePrivateProfileStringW(
            PCWSTR(section_wide.as_ptr()),
            PCWSTR(key_wide.as_ptr()),
            PCWSTR(hotkey_wide.as_ptr()),
            PCWSTR(path_wide.as_ptr()),
        )
    }
    .map_err(io::Error::other)
}

unsafe extern "system" fn hotkey_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            unsafe { SetFocus(Some(window)) };
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let key = wparam.0 as u32;
            if key == VK_CONTROL.0 as u32 || key == VK_SHIFT.0 as u32 || key == VK_MENU.0 as u32 {
                return LRESULT(0);
            }

            let main_window = C_MAIN_WINDOW.with(|main| main.get());
            match update_popup_tray_hotkey(main_window, key) {
                Ok(()) => {
                    let _ = unsafe { DestroyWindow(window) };
                }
                Err(error) => {
                    log::error!("Updating the hotkey failed: {error}");
                    show_ui_error(w!("Could not assign the hotkey. See the application log for details."));
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(window) };
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
