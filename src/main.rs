#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};

use windows::{
    core::{w, Error, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, GetSysColorBrush, COLOR_WINDOW, PAINTSTRUCT},
        System::{Diagnostics::Debug::OutputDebugStringW, LibraryLoader::GetModuleHandleW},
        UI::{
            Shell::{Shell_NotifyIconW, NIM_DELETE},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, EndDialog, GetMessageW, LoadAcceleratorsW,
                LoadCursorW, LoadIconW, MessageBoxW, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
                ShowWindow, TranslateAcceleratorW, TranslateMessage, CS_HREDRAW, CS_VREDRAW, HACCEL, HICON,
                HWND_MESSAGE, IDC_ARROW, MB_ICONERROR, MB_OK, MSG, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
                WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP, WM_PAINT, WNDCLASSEXW, WNDPROC,
            },
        },
    },
};

mod about_diag;
mod audiocontrol;
mod com;
mod config;
mod hotkeydialog;
mod logger;
mod processmgr;
mod resources;
mod tray;
mod wasapi_process;

use hotkeydialog::register_popup_tray_hotkey;
use processmgr::ProcessManager;

use crate::{
    audiocontrol::register_control_window_class,
    com::Com,
    logger::{initialize_logging, ApplicationError},
    resources::{load_resource_icon, resource_name},
    tray::{create_tray, register_tray_window_class, TrayWindow},
};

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
    0x01A29DB7,
    0x57EF,
    0x7FB5,
    [0x82, 0xDB, 0x2D, 0xAD, 0xC1, 0xE6, 0x93, 0xB8],
);

pub trait LowordExt {
    fn loword(self) -> u32;
}

impl LowordExt for isize {
    fn loword(self) -> u32 {
        self as u16 as u32
    }
}

impl LowordExt for usize {
    fn loword(self) -> u32 {
        self as u16 as u32
    }
}

thread_local! {
  static C_PROCESS_MANAGER: RefCell<Option<ProcessManager>> = const { RefCell::new(None) };
  static C_MAIN_WINDOW: Cell<HWND> = Cell::new(HWND::default());
  static C_TRAY: RefCell<Option<TrayWindow>> = const { RefCell::new(None) };
}

fn main() -> Result<(), ApplicationError> {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {info}\n{}\n", std::backtrace::Backtrace::force_capture());
        unsafe { OutputDebugStringW(&HSTRING::from(msg.as_str())) };
        let _ = std::fs::write("panic.log", msg); // handy if you have no debugger/DebugView
    }));

    unsafe {
        let h_instance = GetModuleHandleW(None)?;

        let _logging_guard =
            initialize_logging().map_err(|error| ApplicationError::Initialization(format!("logging: {error}")))?;
        Com::initialize().map_err(|error| ApplicationError::Initialization(format!("COM: {error}")))?;

        register_main_window_class(h_instance.into(), Some(wnd_proc))
            .map_err(|error| ApplicationError::Initialization(format!("main window class: {error}")))?;
        register_tray_window_class(h_instance.into())
            .map_err(|error| ApplicationError::Initialization(format!("tray window class: {error}")))?;
        register_control_window_class(h_instance.into())
            .map_err(|error| ApplicationError::Initialization(format!("audio control window class: {error}")))?;
        hotkeydialog::register_hotkey_window_class(h_instance.into())
            .map_err(|error| ApplicationError::Initialization(format!("hotkey window class: {error}")))?;

        let h_main_window = create_main_window(h_instance.into())
            .map_err(|error| ApplicationError::Initialization(format!("main window: {error}")))?;

        C_MAIN_WINDOW.with(|window| window.set(h_main_window));

        let hotkey = config::config_load_hotkey()
            .map_err(|error| ApplicationError::Initialization(format!("hotkey config: {error}")))?;
        register_popup_tray_hotkey(h_main_window, hotkey)
            .map_err(|error| ApplicationError::Initialization(format!("hotkey registration: {error}")))?;

        init_tray(h_main_window)?;

        C_TRAY.with(|s_tray| {
            if let Ok(mut guard) = s_tray.try_borrow_mut() {
                if let Some(s_tray) = guard.as_mut() {
                    if let Err(error) = init_process_manager(s_tray.h_tray_window, h_main_window) {
                        log::error!("Failed to initialize audio process manager: {error}");
                    }
                }
            }
        });

        // event loop
        let mut msg = MSG::default();
        let h_accel_table: HACCEL = LoadAcceleratorsW(Some(h_instance.into()), PCWSTR(IDC_SOUNDTRAY as *const u16))
            .map_err(|error| ApplicationError::Initialization(format!("accelerator resource: {error}")))?;

        while GetMessageW(&mut msg, Some(HWND::default()), 0, 0).as_bool() {
            if TranslateAcceleratorW(msg.hwnd, h_accel_table, &msg) == 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    } // unsafe
    Ok(())
}

/// Accepts the tray popup and notification icon owner window handles.
pub fn init_process_manager(popup_hwnd: HWND, icon_owner_hwnd: HWND) -> Result<(), ApplicationError> {
    let manager = ProcessManager::new(popup_hwnd, icon_owner_hwnd)?;

    C_PROCESS_MANAGER.with(|c| {
        *c.borrow_mut() = Some(manager);
    });

    Ok(())
}

pub fn init_tray(h_main_window: HWND) -> Result<(), ApplicationError> {
    let s_tray = create_tray(h_main_window);

    C_TRAY.with(|c| {
        *c.borrow_mut() = Some(s_tray);
    });

    Ok(())
}

pub fn register_main_window_class(instance: HINSTANCE, window_proc: WNDPROC) -> windows::core::Result<u16> {
    let window_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: window_proc,
        hInstance: instance,
        hIcon: unsafe { load_resource_icon(instance, IDI_SOUNDTRAY) }?,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
        lpszMenuName: resource_name(IDC_SOUNDTRAY),
        lpszClassName: MAIN_WINDOW_CLASS,
        hIconSm: unsafe { load_resource_icon(instance, IDI_SMALL) }?,
        ..Default::default()
    };

    register_window_class(&window_class)
}

pub unsafe extern "system" fn wnd_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // - wParam: Contains the notification icon identifier (uID), or the icon ID depending on the notification version.
    // - lParam: Contains the mouse or keyboard event (WM_LBUTTONUP, WM_RBUTTONUP, WM_CONTEXTMENU, etc.).
    match message {
        WM_TRAY_CALLBACK => {
            let event = lparam.0.loword();
            if event == WM_LBUTTONUP {
                show_tray_popup();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            show_tray_popup();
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

fn show_tray_popup() {
    let window = C_TRAY.with(|tray| tray.try_borrow().ok()?.as_ref().map(|tray| tray.h_tray_window));

    if let Some(window) = window {
        unsafe {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
    }
}

fn show_ui_error(message: PCWSTR) {
    unsafe {
        MessageBoxW(None, message, w!("SoundTray"), MB_OK | MB_ICONERROR);
    }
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
    C_TRAY.with(|tray| {
        if let Ok(mut tray) = tray.try_borrow_mut() {
            if let Some(tray) = tray.as_mut() {
                tray.h_content_window = window;
            }
        }
    });
}

fn register_window_class(window_class: &WNDCLASSEXW) -> windows::core::Result<u16> {
    let atom = unsafe { RegisterClassExW(window_class) };
    if atom == 0 {
        Err(Error::from_thread())
    } else {
        Ok(atom)
    }
}
