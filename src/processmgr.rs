use std::collections::HashMap;
use std::collections::hash_map::Entry;

use windows::Win32::Foundation::{ RECT};
use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2, IMMDevice, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::{Foundation::HWND, Media::Audio::IMMDeviceEnumerator};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetClientRect, GetScrollInfo, GetSystemMetrics, GetWindowRect, HWND_TOPMOST, SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos};
use windows::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};
use crate::TRAY_GUID; // Ensure TRAY_GUID is accessible
use windows::core::{HSTRING, Interface, w};

use crate::logger::ApplicationError;
use crate::wasapi_process::{WasapiProcess, get_process_info, is_process_running_by_pid};

use super::audiocontrol::{AudioControl, RectPosition};

const MARGIN: i32 = 10;
const BOTTOM_PADDING: i32 = 8;
const SPACING: i32 = 8;
const CONTROL_WIDTH: i32 = 40;
const CONTROL_HEIGHT: i32 = 225;
const MAX_COLS: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLayout {
  pub columns: usize,
  pub rows: usize,
  pub width: i32,
  pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollRange {
  pub min: i32,
  pub max: i32,
  pub page: i32,
  pub position: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupPosition {
  pub x: i32,
  pub y: i32,
}

pub struct RawSession {
    pub process_id: u32,
    pub volume_control: ISimpleAudioVolume,
}

pub trait ProcessTableUi {
  fn add_control(&mut self, process_id: u32);
  fn remove_control(&mut self, process_id: u32);
  fn arrange_control(&mut self, process_id: u32, position: RectPosition);
  fn update_control(&mut self, process_id: u32);
  fn resize_tray(&mut self, width: i32, height: i32);
  fn set_content_scroll(&mut self, range: ScrollRange);
}

pub struct WasapiAudioManager {
  pub device_enumerator: IMMDeviceEnumerator,
  pub device: IMMDevice,
  pub session_manager: IAudioSessionManager2,
}

impl WasapiAudioManager {
  pub unsafe fn create_audio_devices() -> Result<WasapiAudioManager, ApplicationError> {
    let device_enumerator: IMMDeviceEnumerator = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device: IMMDevice = device_enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let session_manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;

    Ok(WasapiAudioManager {device_enumerator, device, session_manager})
  }
}

pub struct ProcessManager {
  process_table: HashMap<u32, AudioControl>,
  audio_device: WasapiAudioManager,
  h_window: HWND,
  h_tray_icon_owner: HWND,
}

impl ProcessManager {
    pub fn new(hwindow: HWND, tray_icon_owner: HWND) -> Result<Self, ApplicationError> {
      let audio_device: WasapiAudioManager = unsafe { WasapiAudioManager::create_audio_devices() }?;
      Ok(Self {
        process_table: HashMap::new(),
        audio_device,
        h_window: hwindow,
        h_tray_icon_owner: tray_icon_owner,
      })
    }

    pub fn process_count(&self) -> usize {
        self.process_table.len()
    }

    pub fn set_process_volume(&mut self, process_id: u32, volume: f32) {
        let Some(control) = self.process_table.get(&process_id) else {
            return;
        };

        if let Err(error) = control.s_process_controls.set_master_volume(volume) {
            log::warn!("pid {process_id}: setting volume failed: {error}");
        }
    }

    pub fn toggle_process_mute(&mut self, process_id: u32) {
        let Some(control) = self.process_table.get(&process_id) else {
            return;
        };

        let muted = match unsafe { control.s_process_controls.get_mute() } {
            Ok(muted) => muted.as_bool(),
            Err(error) => {
                log::warn!("pid {process_id}: getting mute state failed: {error}");
                return;
            }
        };

        if let Err(error) = unsafe { control.s_process_controls.set_mute(!muted) } {
            log::warn!("pid {process_id}: setting mute state failed: {error}");
            return;
        }

        if let Err(error) = unsafe { control.update_ui() } {
            log::warn!("pid {process_id}: refreshing audio control failed: {error}");
        }
    }

fn enumerate_audio_sessions(&self, audio_mgr: &WasapiAudioManager) -> Vec<RawSession> {
  let session_manager = &audio_mgr.session_manager;

      let sessions = match unsafe { session_manager.GetSessionEnumerator() } {
          Ok(s) => s,
          Err(e) => {
              log::warn!("GetSessionEnumerator failed: {e}");
              return Vec::new();
          }
      };

        let count = match unsafe { sessions.GetCount() } {
            Ok(c) => c,
            Err(e) => {
                log::warn!("GetCount failed: {e}");
                return Vec::new();
            }
        };

        let mut result = Vec::with_capacity(count.max(0) as usize);

        for i in 0..count {
            match Self::read_session(&sessions, i) {
                Ok(session) => result.push(session),
                Err(e) => log::warn!("audio session {i}: {e}"),
            }
        }

        result
    }

    fn read_session(
        sessions: &IAudioSessionEnumerator,
        index: i32,
    ) -> windows::core::Result<RawSession> {
        let control = unsafe { sessions.GetSession(index)? };

        // Elevate to IAudioSessionControl2 (Windows 7+).
        let control2: IAudioSessionControl2 = control.cast()?;
        let process_id = unsafe { control2.GetProcessId()? };

        let volume_control: ISimpleAudioVolume = control.cast()?;

        Ok(RawSession { process_id, volume_control })
    }

    /// Accepts handle to tray window
    pub fn update_audio_processes_list(&mut self, tray_window_hwnd: HWND) {
        let new_processes = self.enumerate_audio_sessions(&self.audio_device);
        log::info!("update_audio_processes_list: found {} processes", new_processes.len());
        if new_processes.is_empty() {
            unsafe { OutputDebugStringW(&HSTRING::from("Enumerated 0 audio sessions.\n")) };
        }
        self.update_process_table(tray_window_hwnd, new_processes);
    }

    /// AudioControl::new takes ownership of the process, so this function should take ownership of the list too:
    fn update_process_table(&mut self, tray_window_hwnd: HWND, enumerated: Vec<RawSession>) {
      // Scan for dead processes and remove them.
      self.process_table
          .retain(|&pid, _| unsafe { is_process_running_by_pid(pid) });

      // Add new processes.
      for session in enumerated {
          let process_id = session.process_id;

          // Filter out the idle/system process.
          if process_id == 0 {
              continue;
          }

          if let Entry::Vacant(slot) = self.process_table.entry(process_id) {
              let info = match unsafe { get_process_info(process_id) } {
                  Ok(info) => info,
                  Err(e) => {
                      log::warn!("pid {process_id}: {e}");
                      continue;
                  }
              };

              let process = WasapiProcess::new(process_id, info, session.volume_control);
              // Constructing AudioControl creates its child windows (the C++ Draw()).
              slot.insert(AudioControl::new(tray_window_hwnd, process));
          }
      }

      // Fix layout.
      self.arrange_tray_window_ui();

      for (pid, control) in self.process_table.iter_mut() {
          if let Err(e) = unsafe { control.update_ui() } {
              log::warn!("pid {pid}: update_ui failed");
          }
      }
    }

    fn arrange_tray_window_ui(&mut self) {
          let total = self.process_table.len() as i32;

          let cols = total.clamp(1, MAX_COLS);
          let rows = ((total + cols - 1) / cols).max(1);

          let tray_width = MARGIN * 2 + cols * CONTROL_WIDTH + (cols - 1) * SPACING;
          let content_height = MARGIN * 2 + rows * CONTROL_HEIGHT + (rows - 1) * SPACING;
          let tray_height = content_height + self.window_chrome_height() + BOTTOM_PADDING;

          // Resize and show the popup.
          self.compute_tray_window_position_and_display(self.h_window, tray_width, tray_height);

          for (index, control) in self.process_table.values_mut().enumerate() {
              let index = index as i32;
              let x = MARGIN + (index % cols) * (CONTROL_WIDTH + SPACING);
              let y = MARGIN + (index / cols) * (CONTROL_HEIGHT + SPACING);

              let coordinates = RectPosition{x, y, width: CONTROL_WIDTH, height: CONTROL_HEIGHT};

              control.set_position(coordinates);
          }

          self.set_content_scroll(self.h_window, content_height);
      }

      fn window_chrome_height(&self) -> i32 {
          let mut window_rect = RECT::default();
          let mut client_rect = RECT::default();

          if let Err(error) = unsafe { GetWindowRect(self.h_window, &mut window_rect) } {
              log::warn!("Getting popup window bounds failed: {error}");
              return 0;
          }
          if let Err(error) = unsafe { GetClientRect(self.h_window, &mut client_rect) } {
              log::warn!("Getting popup client bounds failed: {error}");
              return 0;
          }

          let window_height = window_rect.bottom - window_rect.top;
          let client_height = client_rect.bottom - client_rect.top;
          (window_height - client_height).max(0)
      }

      fn set_content_scroll(&self, content_window: HWND, content_height: i32) {
          let mut rc = RECT::default();
          unsafe {
              let _ = GetClientRect(content_window, &mut rc);
          }
          let visible_height = (rc.bottom - rc.top).max(1);

          let mut si = SCROLLINFO {
              cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
              fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
              nMin: 0,
              nMax: (content_height - 1).max(0),
              nPage: visible_height as u32,
              nPos: 0,
              ..Default::default()
          };

          // Preserve the existing scroll position if there is one.
          let mut old = SCROLLINFO {
              cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
              fMask: SIF_POS,
              ..Default::default()
          };
          if unsafe { GetScrollInfo(content_window, SB_VERT, &mut old) }.is_ok() {
              si.nPos = old.nPos.min((si.nMax - si.nPage as i32 + 1).max(0));
          }

          unsafe { SetScrollInfo(content_window, SB_VERT, &si, true) };
      }

      fn compute_tray_window_position_and_display(&mut self, popup: HWND, content_width: i32, content_height: i32) {
          // Try to get the tray icon's position first
          let mut nid = NOTIFYICONIDENTIFIER {
              cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
              hWnd: self.h_tray_icon_owner,
              uID: 0,
              guidItem: TRAY_GUID,
          };

          let got_icon_rect = unsafe { Shell_NotifyIconGetRect(&nid) };
          log::info!("Shell_NotifyIconGetRect result: {:?}", got_icon_rect);

          let (x, y) = if let Ok(icon_rect) = got_icon_rect {
              // Center above the tray icon
              let icon_center_x = (icon_rect.left + icon_rect.right) / 2;
              let icon_top = icon_rect.top;
              let win_x = icon_center_x - (content_width / 2);
              let win_y = icon_top - content_height;
              (win_x, win_y.max(0))
          } else {
              log::warn!("Shell_NotifyIconGetRect failed, falling back to taskbar positioning");

              let taskbar_window = match unsafe { FindWindowW(w!("Shell_TrayWnd"), None) } {
                  Ok(h) if !h.is_invalid() => h,
                  _ => return,
              };

              let mut taskbar = RECT::default();
              if unsafe { GetWindowRect(taskbar_window, &mut taskbar) }.is_err() {
                  return;
              }

              log::info!("Taskbar rect: left={}, top={}, right={}, bottom={}",
                  taskbar.left, taskbar.top, taskbar.right, taskbar.bottom);

              // Determine taskbar position and calculate popup position accordingly
              let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
              let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };

              let taskbar_width = taskbar.right - taskbar.left;
              let taskbar_height = taskbar.bottom - taskbar.top;

              let (x, y) = if taskbar_height > taskbar_width {
                  // Vertical taskbar (left or right side)
                  if taskbar.left == 0 {
                      // Taskbar on left side
                      let popup_x = taskbar.right;
                      let popup_y = screen_height - content_height;
                      (popup_x, popup_y.max(0))
                  } else {
                      // Taskbar on right side
                      let popup_x = taskbar.left - content_width;
                      let popup_y = screen_height - content_height;
                      (popup_x, popup_y.max(0))
                  }
              } else {
                  // Horizontal taskbar (top or bottom)
                  if taskbar.top == 0 {
                      // Taskbar at top - position popup below taskbar
                      let popup_x = taskbar.right - content_width;
                      let popup_y = taskbar.bottom;
                      (popup_x, popup_y)
                  } else {
                      // Taskbar at bottom - position popup above taskbar
                      let popup_x = taskbar.right - content_width;
                      let popup_y = taskbar.top - content_height;
                      (popup_x, popup_y.max(0))
                  }
              };

              (x, y)
          };

          log::info!("Positioning popup at ({}, {}) with size ({}, {})", x, y, content_width, content_height);

          unsafe {
              let _ = SetWindowPos(
                  popup,
                  Some(HWND_TOPMOST),
                  x,
                  y,
                  content_width,
                  content_height,
                  SWP_SHOWWINDOW | SWP_NOACTIVATE,
              );
          }
      }

    pub fn compute_scroll_range(
        content_height: i32,
        visible_height: i32,
        old_position: i32,
    ) -> ScrollRange {
        let visible_height = visible_height.max(1);
        let max = (content_height - 1).max(0);
        let max_position = (max - visible_height + 1).max(0);

        ScrollRange {
            min: 0,
            max,
            page: visible_height,
            position: old_position.clamp(0, max_position),
        }
    }

    pub fn compute_popup_position(
        taskbar_left: i32,
        taskbar_top: i32,
        taskbar_right: i32,
        taskbar_bottom: i32,
        content_width: i32,
        content_height: i32,
    ) -> Option<PopupPosition> {
        let _ = (taskbar_left, taskbar_top, taskbar_bottom);
        if taskbar_right == 0 && content_width == 0 {
            return None;
        }

        Some(PopupPosition {
            x: taskbar_right - content_width,
            y: taskbar_top - content_height,
        })
    }

}
