use std::collections::HashMap;
use std::fmt;

use windows::Win32::Media::Audio::{IAudioSessionManager2, IMMDevice, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::{Foundation::HWND, Media::Audio::IMMDeviceEnumerator};
use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_SHOW};

use super::audiocontrol::{AudioControl, ProcessInfo, RectPosition, WasapiProcess, AudioControlUi};

pub const TRAY_MARGIN: i32 = 10;
pub const TRAY_SPACING: i32 = 8;
pub const CONTROL_WIDTH: i32 = 40;
pub const CONTROL_HEIGHT: i32 = 225;
pub const MAX_COLUMNS: usize = 4;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessManagerError {
  pub message: &'static str,
}

impl fmt::Display for ProcessManagerError {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
      formatter.write_str(self.message)
  }
}

impl std::error::Error for ProcessManagerError {}

pub trait AudioSessionProvider {
  fn enumerate_sessions(&mut self) -> Result<Vec<WasapiProcess>, ProcessManagerError>;
}

pub trait ProcessTableUi {
  fn add_control(&mut self, process_id: u32);
  fn remove_control(&mut self, process_id: u32);
  fn arrange_control(&mut self, process_id: u32, position: RectPosition);
  fn update_control(&mut self, process_id: u32);
  fn resize_tray(&mut self, width: i32, height: i32);
  fn set_content_scroll(&mut self, range: ScrollRange);
}

pub trait ProcessState {
  fn is_running(&mut self, process_id: u32) -> bool;
  fn get_process_info(&mut self, process_id: u32) -> ProcessInfo;
}

pub struct ProcessManager {
  process_table: HashMap<u32, AudioControl>,
  audio_device: WasapiAudioManager
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

pub struct WasapiAudioManager {
  pub device_enumerator: IMMDeviceEnumerator,
  pub device: IMMDevice,
  pub session_manager: IAudioSessionManager2,
}

impl WasapiAudioManager {
  pub fn create_audio_devices() -> WasapiAudioManager {
    let h_coinit = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    let device_enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).expect("Failed to create COM object") };
    let device: IMMDevice = unsafe { device_enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).expect("Failed to create audio device.") };
    let session_manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None).expect("Failed to init session manager.") };

    WasapiAudioManager {device_enumerator, device, session_manager}
  }
}

impl ProcessManager {
    pub fn new() -> Self {
      let audio_device: WasapiAudioManager = WasapiAudioManager::create_audio_devices();
      Self {
        process_table: HashMap::new(),
        audio_device
      }
    }

    pub fn process_count(&self) -> usize {
        self.process_table.len()
    }

    pub fn enumerate_audio_sessions(
        session_provider: &mut impl AudioSessionProvider,
    ) -> Result<Vec<WasapiProcess>, ProcessManagerError> {
        session_provider.enumerate_sessions()
    }

    pub fn update_audio_processes_list(
        &mut self,
        session_provider: &mut impl AudioSessionProvider,
        process_state: &mut impl ProcessState,
        ui: &mut impl ProcessTableUi,
    ) -> Result<(), ProcessManagerError> {
        let enumerated_processes = session_provider.enumerate_sessions()?;
        self.update_process_table(enumerated_processes, process_state, ui);
        Ok(())
    }

    pub fn update_process_table(
        &mut self,
        enumerated_processes: Vec<WasapiProcess>,
        process_state: &mut impl ProcessState,
        ui: &mut impl ProcessTableUi,
    ) {
        let dead_processes: Vec<u32> = self
            .process_table
            .keys()
            .copied()
            .filter(|process_id| !process_state.is_running(*process_id))
            .collect();

        for process_id in dead_processes {
            self.process_table.remove(&process_id);
            ui.remove_control(process_id);
        }

        for process in enumerated_processes {
            let process_id = process.process_id;

            if process_id == 0 || self.process_table.contains_key(&process_id) {
                continue;
            }

            let process_info = process_state.get_process_info(process_id);
            let mut process = process;
            process.process_info = process_info;

            ui.add_control(process_id);
            self.process_table
                .insert(process_id, AudioControl::new(std::rc::Rc::new(std::cell::RefCell::new(process))));
        }

        self.arrange_tray_window_ui(ui);

        let process_ids: Vec<u32> = self.process_table.keys().copied().collect();
        for process_id in process_ids {
            ui.update_control(process_id);

            if let Some(control) = self.process_table.get_mut(&process_id) {
                let _ = control.update_ui(&mut NoopUi);
            }
        }
    }

    pub fn arrange_tray_window_ui(&mut self, ui: &mut impl ProcessTableUi) {
        let layout = Self::compute_tray_layout(self.process_table.len());
        ui.resize_tray(layout.width, layout.height);

        for (index, process_id) in self.process_table.keys().copied().enumerate() {
            let column = index % layout.columns;
            let row = index / layout.columns;
            let x = TRAY_MARGIN + column as i32 * (CONTROL_WIDTH + TRAY_SPACING);
            let y = TRAY_MARGIN + row as i32 * (CONTROL_HEIGHT + TRAY_SPACING);

            ui.arrange_control(
                process_id,
                RectPosition {
                    x,
                    y,
                    width: CONTROL_WIDTH,
                    height: CONTROL_HEIGHT,
                },
            );
        }

        ui.set_content_scroll(ScrollRange {
            min: 0,
            max: (layout.height - 1).max(0),
            page: layout.height,
            position: 0,
        });
    }

    pub fn relayout_tray(&mut self, ui: &mut impl ProcessTableUi) {
        self.arrange_tray_window_ui(ui);
    }

    pub fn compute_tray_layout(process_count: usize) -> TrayLayout {
        let columns = process_count.max(1).min(MAX_COLUMNS);
        let rows = ((process_count.max(1) + columns - 1) / columns).max(1);

        let width = TRAY_MARGIN * 2
            + columns as i32 * CONTROL_WIDTH
            + (columns as i32 - 1) * TRAY_SPACING;
        let height = TRAY_MARGIN * 2
            + rows as i32 * CONTROL_HEIGHT
            + (rows as i32 - 1) * TRAY_SPACING;

        TrayLayout {
            columns,
            rows,
            width,
            height,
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

    pub fn show_tray_popup(&self, popup_hwnd: HWND) -> bool {
      unsafe {
        let _ = ShowWindow(popup_hwnd, SW_SHOW);
        SetForegroundWindow(popup_hwnd).as_bool()
      }
    }

    pub fn set_volume_from_slider(&mut self, slider: HWND, position: i32) -> bool {
        let slider_handle = slider.0 as isize;
        let volume = AudioControl::volume_from_slider_position(position);

        self.process_table
            .values_mut()
            .find(|control| control.audio_level_slider == Some(slider_handle))
            .is_some_and(|control| control.set_volume(volume).is_ok())
    }
}

struct NoopUi;

impl AudioControlUi for NoopUi {
    fn set_slider_position(&mut self, _position: i32) {}

    fn set_mute_icon(&mut self, _muted: bool) {}
}
