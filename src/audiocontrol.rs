use std::fmt;
use std::sync::LazyLock;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::TBM_SETPOS;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETIMAGE, BS_ICON, CreateWindowExW, HICON, HMENU, IMAGE_ICON, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD, WS_VISIBLE,
};
use windows::core::{HRESULT, PCWSTR, w};

use windows::Win32::{
  UI::Controls::{
      TBS_AUTOTICKS, TBS_NOTICKS, TBS_VERT, TRACKBAR_CLASSW, LoadIconWithScaleDown
  },
};

use crate::wasapi_process::WasapiProcess;

pub const CONTROL_WIDTH: i32 = 60;
pub const CONTROL_HEIGHT: i32 = 190;
pub const CONTROL_SPACING: i32 = 10;

pub const IDC_AUDIO_SLIDER: usize = 1001;
pub const IDC_AUDIO_MUTE: usize = 1002;

pub const IDI_ICON_VOLUME: u16 = 102;
pub const IDI_ICON_MUTE: u16 = 103;

pub struct IconHandle(pub HICON);
unsafe impl Send for IconHandle {}
unsafe impl Sync for IconHandle {}

fn load_icon_16(id: u16) -> std::result::Result<IconHandle, HRESULT> {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)
            .map_err(|e| e.code())?
            .into();
        // MAKEINTRESOURCEW(id)
        let res = PCWSTR(id as usize as *const u16);
        LoadIconWithScaleDown(Some(hinst), res, 16, 16)
            .map(IconHandle)
            .map_err(|e| e.code())
    }
}

pub static ICON_MUTED: LazyLock<std::result::Result<IconHandle, HRESULT>> =
    LazyLock::new(|| load_icon_16(IDI_ICON_MUTE));

pub static ICON_UNMUTED: LazyLock<std::result::Result<IconHandle, HRESULT>> =
    LazyLock::new(|| load_icon_16(IDI_ICON_VOLUME));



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

pub trait AudioControlUi {
    fn set_slider_position(&mut self, position: f32);
    fn set_mute_icon(&mut self, muted: bool);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectPosition {
  pub x: i32,
  pub y: i32,
  pub width: i32,
  pub height: i32,
}

pub struct AudioControlInnerControls {
  pub h_audio_control: HWND,
  pub h_audio_level_slider: HWND,
  pub h_audio_mute_toggle: HWND
}

pub struct AudioControl {
  pub s_process_controls: WasapiProcess,
  pub s_inner_controls: AudioControlInnerControls
}

/// structs will be moved.
impl AudioControl {
  pub fn new(
      h_parent: HWND,
      process: WasapiProcess) -> Self
  {
    Self {
      s_process_controls: process,
      s_inner_controls: unsafe { Self::setup_controls(h_parent) }
      }
  }

  pub unsafe fn setup_controls(h_parent: HWND) -> AudioControlInnerControls {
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

    let h_audio_level_slider: HWND =
      CreateWindowExW(
          WINDOW_EX_STYLE(0),
          TRACKBAR_CLASSW,
          None,
          WS_CHILD | WS_VISIBLE | WINDOW_STYLE(TBS_VERT | TBS_AUTOTICKS | TBS_NOTICKS),
          0,
          0,
          30,
          150,
          Some(h_audio_control),
          None,                        // menu (None/null)
          Some(GetModuleHandleW(None).expect("Failed to setup audio control").into()),
          None,             // lpParam
      ).expect("Failed to create h_audio_control during AudioControl::new");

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
        h_audio_level_slider,
        h_audio_mute_toggle
      }
  }

  pub unsafe fn update_ui(&self) -> windows::core::Result<()> {
    let process = &self.s_process_controls;
    let controls = &self.s_inner_controls;

    let volume = process.volume_control.GetMasterVolume()?.clamp(0.0, 1.0);
    let muted = process.volume_control.GetMute().expect("Cant check if muted");

    // Slider: trackbar position 0 = top = 100%.
    let pos = (100.0 - volume * 100.0).round() as isize;

    SendMessageW(
      controls.h_audio_level_slider,
      TBM_SETPOS,
      Some(WPARAM(1)), // TRUE: redraw
      Some(LPARAM(pos)),
    );

    // Mute icon.
    let icon: HICON = if muted.into() {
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

      AudioControlLayout {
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
      }
  }

  pub fn volume_from_slider_position(position: i32) -> f32 {
      (1.0 - (position.clamp(0, 100) as f32 / 100.0)).clamp(0.0, 1.0)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioControlLayout {
    pub control: RectPosition,
    pub process_icon: RectPosition,
    pub slider: RectPosition,
    pub mute: RectPosition,
}
