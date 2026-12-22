use std::fmt;
use std::sync::LazyLock;
use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{BeginPaint, CreateSolidBrush, EndPaint, PAINTSTRUCT},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            BM_SETIMAGE, BN_CLICKED, BS_ICON, CS_HREDRAW, CS_VREDRAW, CreateWindowExW,
            DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, HICON, HMENU,
            IDC_ARROW, IMAGE_ICON, LoadCursorW, SendMessageW, SetWindowLongPtrW, SetWindowPos,
            STM_SETIMAGE, SWP_NOACTIVATE, SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE,
            WM_COMMAND, WM_NCCREATE,
            WM_PAINT, WNDCLASSEXW, WS_CHILD, WS_VISIBLE,
        },
        System::SystemServices::SS_ICON,
    }, core::{ HRESULT, PCWSTR, w},
};
use windows::Win32::UI::WindowsAndMessaging::{WM_HSCROLL, WM_VSCROLL, WM_USER};
use windows::Win32::UI::Controls::TBM_SETPOS;
use windows::Win32::{
  UI::Controls::{
      TBM_SETTICFREQ, TBS_AUTOTICKS, TBS_BOTH, TBS_VERT, TRACKBAR_CLASSW, LoadIconWithScaleDown
  },
};

use crate::register_window_class;
use crate::{C_PROCESS_MANAGER, wasapi_process::WasapiProcess};

pub const TBM_SETRANGE: u32 = WM_USER + 6;
pub const TBM_SETPAGESIZE: u32 = WM_USER + 21;

pub const CONTROL_WIDTH: i32 = 60;
pub const CONTROL_HEIGHT: i32 = 190;
pub const CONTROL_SPACING: i32 = 10;

pub const IDC_AUDIO_MUTE: usize = 1002;

pub const IDI_ICON_VOLUME: u16 = 102;
pub const IDI_ICON_MUTE: u16 = 103;

pub const AUDIO_CONTROL_WINDOW_CLASS: PCWSTR = w!("class__audiocontrolwindow");

pub struct IconHandle(pub HICON);
unsafe impl Send for IconHandle {}
unsafe impl Sync for IconHandle {}

unsafe fn load_icon_16(id: u16) -> std::result::Result<IconHandle, HRESULT> {
  let hinst: HINSTANCE = GetModuleHandleW(None)
      .map_err(|e| e.code())?
      .into();
  // MAKEINTRESOURCEW(id)
  let res = PCWSTR(id as usize as *const u16);
  LoadIconWithScaleDown(Some(hinst), res, 16, 16)
      .map(IconHandle)
      .map_err(|e| e.code())
}

pub static ICON_MUTED: LazyLock<std::result::Result<IconHandle, HRESULT>> =
    LazyLock::new(|| unsafe { load_icon_16(IDI_ICON_MUTE) });

pub static ICON_UNMUTED: LazyLock<std::result::Result<IconHandle, HRESULT>> =
    LazyLock::new(|| unsafe { load_icon_16(IDI_ICON_VOLUME) });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioResult {
    pub success: bool,
}

impl fmt::Display for AudioResult {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
      if self.success {
          formatter.write_str("operation succeeded")
      } else {
          formatter.write_str("audio operation failed")
      }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectPosition {
  pub x: i32,
  pub y: i32,
  pub width: i32,
  pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioControlLayout {
    pub control: RectPosition,
    pub process_icon: RectPosition,
    pub slider: RectPosition,
    pub mute: RectPosition,
}

pub struct AudioControlInnerControls {
  pub h_audio_control: HWND,
  pub h_process_icon: HWND,
  pub h_audio_level_slider: HWND,
  pub h_audio_mute_toggle: HWND
}

pub struct AudioControl {
  pub h_control_window: HWND,
  pub s_process_controls: WasapiProcess,
  pub s_inner_controls: AudioControlInnerControls
}

/// structs will be moved.
impl AudioControl {
  pub fn new(
      h_parent: HWND,
      process: WasapiProcess) -> Self
  {
    let hinstance = unsafe { GetModuleHandleW(None).expect("Failed to get application instance") };
    let process_id = process.process_id;
    let process_icon = process.process_info.process_icon;

    let h_control_window = unsafe { CreateWindowExW(
            WINDOW_EX_STYLE(0),
            AUDIO_CONTROL_WINDOW_CLASS,                 // PCWSTR of your registered class
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE,
            0, 0,
            100, 240,
            Some(h_parent),               // HWND
            None,                       // hmenu
            Some(hinstance.into()),     // HINSTANCE from GetModuleHandleW
            None                // *const c_void, the lpParam
        ).expect("Failed to create audio control window") };

    Self {
      h_control_window,
      s_process_controls: process,
      s_inner_controls: unsafe {
        Self::setup_controls(h_control_window, process_id, process_icon)
      }
    }
  }

  pub unsafe fn setup_controls(
      h_parent: HWND,
      process_id: u32,
      process_icon: HICON,
  ) -> AudioControlInnerControls {
    let h_audio_control: HWND =
      CreateWindowExW(
          WINDOW_EX_STYLE(0),
          w!("class__audiocontrolwindow"),
          None,                  // window name (None/null)
          WS_CHILD | WS_VISIBLE,
          0,
          0,
          100,
          240,
          Some(h_parent),
          None,                        // menu (None/null)
          Some(GetModuleHandleW(None).expect("Failed to setup audio control").into()),
          None,             // lpParam
      ).expect("Failed to create h_audio_control during AudioControl::new");
    SetWindowLongPtrW(h_audio_control, GWLP_USERDATA, process_id as isize);

    let h_process_icon: HWND =
      CreateWindowExW(
          WINDOW_EX_STYLE(0),
          w!("STATIC"),
          None,
          WINDOW_STYLE((WS_CHILD | WS_VISIBLE).0 | SS_ICON.0),
          0,
          0,
          20,
          20,
          Some(h_audio_control),
          None,
          Some(GetModuleHandleW(None).expect("Failed to setup process icon").into()),
          None,
      ).expect("Failed to create process icon control");
    SendMessageW(
        h_process_icon,
        STM_SETIMAGE,
        Some(WPARAM(IMAGE_ICON.0 as usize)),
        Some(LPARAM(process_icon.0 as isize)),
    );

    let h_audio_level_slider: HWND =
      CreateWindowExW(
          WINDOW_EX_STYLE(0),
          TRACKBAR_CLASSW,
          None,
          WS_CHILD
              | WS_VISIBLE
              | WINDOW_STYLE(TBS_VERT | TBS_AUTOTICKS | TBS_BOTH),
          0,
          0,
          30,
          150,
          Some(h_audio_control),
          None,                        // menu (None/null)
          Some(GetModuleHandleW(None).expect("Failed to setup audio control").into()),
          None,             // lpParam
      ).expect("Failed to create h_audio_control during AudioControl::new");
    SendMessageW(
        h_audio_level_slider,
        TBM_SETRANGE,
        Some(WPARAM(1)),
        Some(LPARAM(100 << 16)),
    );
    SendMessageW(
        h_audio_level_slider,
        TBM_SETPAGESIZE,
        Some(WPARAM(0)),
        Some(LPARAM(1)),
    );
    SendMessageW(
        h_audio_level_slider,
        TBM_SETTICFREQ,
        Some(WPARAM(10)),
        Some(LPARAM(0)),
    );

      let h_audio_mute_toggle: HWND =
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            w!("Mute"),
            WINDOW_STYLE((WS_CHILD | WS_VISIBLE).0 | BS_ICON as u32),
            0, 155,
            90, 90,
            Some(h_audio_control),
            Some(HMENU(std::ptr::without_provenance_mut(IDC_AUDIO_MUTE as usize))),
            Some(GetModuleHandleW(None).expect("Failed to setup audio control").into()),
            None, // lpParam
        ).expect("Failed to create h_audio_mute_toggle during AudioControl::new");

      AudioControlInnerControls {
        h_audio_control,
        h_process_icon,
        h_audio_level_slider,
        h_audio_mute_toggle
      }
  }

  pub unsafe fn update_ui(&self) -> windows::core::Result<()> {
    let process = &self.s_process_controls;
    let controls = &self.s_inner_controls;

    let volume = process.volume_control.GetMasterVolume()?.clamp(0.0, 1.0);
    let muted = process.volume_control.GetMute()?.as_bool();

    // Slider: trackbar position 0 = top = 100%.
    let pos = (100.0 - volume * 100.0).round() as isize;

    SendMessageW(
      controls.h_audio_level_slider,
      TBM_SETPOS,
      Some(WPARAM(1)), // TRUE: redraw
      Some(LPARAM(pos)),
    );

    // Mute icon.
    let icon: HICON = if muted {
      self.icon_handle(&ICON_MUTED)
    } else {
      self.icon_handle(&ICON_UNMUTED)
    };

    SendMessageW(
        controls.h_audio_mute_toggle,
        BM_SETIMAGE,
        Some(WPARAM(IMAGE_ICON.0 as usize)),
        Some(LPARAM(icon.0 as isize)),
    );

    Ok(())
  }

  fn icon_handle(&self, r: &'static std::result::Result<IconHandle, HRESULT>) -> HICON {
      r.as_ref().map(|i| i.0).unwrap_or_default()
  }

  pub fn set_position(&self, position: RectPosition) -> AudioControlLayout {
      const ICON_SIZE: i32 = 20;
      const SLIDER_WIDTH: i32 = 30;
      const SLIDER_HEIGHT: i32 = 150;
      const MUTE_SIZE: i32 = 25;
      const SPACING: i32 = 8;

      let content_height = ICON_SIZE + SLIDER_HEIGHT + MUTE_SIZE + SPACING * 2;
      let start_y = (position.height - content_height).max(0) / 2;
      let center_x = position.width / 2;

      let icon_x = center_x - ICON_SIZE / 2;
      let slider_x = center_x - SLIDER_WIDTH / 2;
      let slider_y = start_y + ICON_SIZE + SPACING;
      let mute_x = center_x - MUTE_SIZE / 2;
      let mute_y = slider_y + SLIDER_HEIGHT + SPACING;

      let layout = AudioControlLayout {
          control: position,
          process_icon: RectPosition {
              x: position.x + icon_x,
              y: position.y + start_y,
              width: ICON_SIZE,
              height: ICON_SIZE,
          },
          slider: RectPosition {
              x: position.x + slider_x,
              y: position.y + slider_y,
              width: SLIDER_WIDTH,
              height: SLIDER_HEIGHT,
          },
          mute: RectPosition {
              x: position.x + mute_x,
              y: position.y + mute_y,
              width: MUTE_SIZE,
              height: MUTE_SIZE,
          },
      };

      unsafe {
          let _ = SetWindowPos(
              self.h_control_window,
              None,
              position.x,
              position.y,
              position.width,
              position.height,
              SWP_NOZORDER | SWP_NOACTIVATE,
          );
          let _ = SetWindowPos(
              self.s_inner_controls.h_audio_control,
              None,
              0,
              0,
              position.width,
              position.height,
              SWP_NOZORDER | SWP_NOACTIVATE,
          );
          let _ = SetWindowPos(
              self.s_inner_controls.h_process_icon,
              None,
              layout.process_icon.x - position.x,
              layout.process_icon.y - position.y,
              layout.process_icon.width,
              layout.process_icon.height,
              SWP_NOZORDER | SWP_NOACTIVATE,
          );
          let _ = SetWindowPos(
              self.s_inner_controls.h_audio_level_slider,
              None,
              layout.slider.x - position.x,
              layout.slider.y - position.y,
              layout.slider.width,
              layout.slider.height,
              SWP_NOZORDER | SWP_NOACTIVATE,
          );
          let _ = SetWindowPos(
              self.s_inner_controls.h_audio_mute_toggle,
              None,
              layout.mute.x - position.x,
              layout.mute.y - position.y,
              layout.mute.width,
              layout.mute.height,
              SWP_NOZORDER | SWP_NOACTIVATE,
          );
      }

      layout
  }

  pub fn volume_from_slider_position(position: i32) -> f32 {
      (1.0 - (position.clamp(0, 100) as f32 / 100.0)).clamp(0.0, 1.0)
  }
}

impl Drop for AudioControl {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.h_control_window);
        }
    }
}

pub fn register_control_window_class(
  instance: HINSTANCE,
) -> windows::core::Result<u16> {
  let window_class = WNDCLASSEXW {
      cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
      style: CS_HREDRAW | CS_VREDRAW,
      lpfnWndProc: Some(audio_control_wndproc),
      hInstance: instance,
      hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
      hbrBackground: unsafe { CreateSolidBrush(COLORREF(0x00FFFFFF)) },
      lpszClassName: AUDIO_CONTROL_WINDOW_CLASS,
      ..Default::default()
  };

  register_window_class(&window_class)
}

unsafe extern "system" fn audio_control_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let process_id = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32;

    match msg {
        WM_NCCREATE => {
            LRESULT(1) // TRUE
        }

        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _hdc = BeginPaint(hwnd, &mut ps);
            // Drawing...
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }

        // A trackbar sends WM_HSCROLL to its parent even when vertical; handle both.
        WM_HSCROLL | WM_VSCROLL => {
            let slider = HWND(lparam.0 as *mut c_void);
            if !slider.0.is_null() {
              let position =
                  SendMessageW(slider, WM_USER, Some(WPARAM(0)), Some(LPARAM(0))).0 as i32;
              let volume = AudioControl::volume_from_slider_position(position);

              C_PROCESS_MANAGER.with(|manager| {
                  if let Ok(mut manager) = manager.try_borrow_mut() {
                      if let Some(manager) = manager.as_mut() {
                          manager.set_process_volume(process_id, volume);
                      }
                  }
              });
            }
            LRESULT(0)
        }

        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;

            if id == IDC_AUDIO_MUTE as u32 && code == BN_CLICKED {
                C_PROCESS_MANAGER.with(|manager| {
                    if let Ok(mut manager) = manager.try_borrow_mut() {
                        if let Some(manager) = manager.as_mut() {
                            manager.toggle_process_mute(process_id);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
