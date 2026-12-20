#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
      Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM}, Graphics::Gdi::{BeginPaint, COLOR_WINDOW, EndPaint, GetSysColorBrush, PAINTSTRUCT}, System::{Diagnostics::Debug::OutputDebugStringW, LibraryLoader::GetModuleHandleW}, UI::WindowsAndMessaging::{CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, EndDialog, GetMessageW, HACCEL, HICON, HWND_MESSAGE, IDC_ARROW, LoadAcceleratorsW, LoadCursorW, LoadIconW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostQuitMessage, RegisterClassExW, TranslateAcceleratorW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_INITDIALOG, WM_LBUTTONUP, WM_PAINT, WNDCLASSEXW, WNDPROC},
    }, core::{Error, GUID, HSTRING, PCWSTR, w},
};
use windows::Win32::UI::Shell::NIN_SELECT;

mod wasapi_process;
mod processmgr;
mod audiocontrol;
mod config;
mod hotkeydialog;
mod logger;
mod tray;
mod com;

use processmgr::ProcessManager;
use hotkeydialog:: create_hotkey_window;

use crate::{audiocontrol::register_control_window_class, com::Com, logger::{ApplicationError, initialize_logging}, tray::{init_tray, register_tray_window_class}};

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

fn main() -> Result<(), ApplicationError> {
  std::panic::set_hook(Box::new(|info| {
    let msg = format!("PANIC: {info}\n{}\n", std::backtrace::Backtrace::force_capture());
    unsafe { OutputDebugStringW(&HSTRING::from(msg.as_str())) };
    let _ = std::fs::write("panic.log", msg); // handy if you have no debugger/DebugView
  }));

  unsafe {
    let h_instance = GetModuleHandleW(None)?;

    initialize_logging();
    Com::initialize();

    register_main_window_class(h_instance.into(), Some(wnd_proc))?;
    register_tray_window_class(h_instance.into());
    register_control_window_class(h_instance.into());

    hotkeydialog::register_hotkey_window_class(h_instance.into())?;

    let h_main_window = create_main_window(h_instance.into())?;
    let h_tray_window = init_tray(h_main_window);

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
  } // unsafe
  Ok(())
}

/// Accepts tray popup window handle.
pub fn init_process_manager(hwnd: HWND) -> Result<(), ApplicationError> {
  let manager = ProcessManager::new(hwnd)?;

  C_PROCESS_MANAGER.with(|c| {
      *c.borrow_mut() = Some(manager);
  });

  Ok(())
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

fn loword(value: usize) -> u16 {    value as u16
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
