use std::error::Error;
use std::fmt;
use std::rc::Rc;

pub const CONTROL_WIDTH: i32 = 60;
pub const CONTROL_HEIGHT: i32 = 190;
pub const CONTROL_SPACING: i32 = 10;

pub const IDC_AUDIO_SLIDER: usize = 1001;
pub const IDC_AUDIO_MUTE: usize = 1002;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub name: String,
    pub icon: Option<isize>,
}

impl Default for ProcessInfo {
    fn default() -> Self {
        Self {
            name: String::new(),
            icon: None,
        }
    }
}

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

impl Error for AudioResult {}

pub trait SimpleAudioVolume {
    fn set_master_volume(&mut self, volume: f32) -> Result<(), AudioResult>;
    fn get_master_volume(&mut self) -> Result<f32, AudioResult>;
    fn set_mute(&mut self, muted: bool) -> Result<(), AudioResult>;
    fn get_mute(&mut self) -> Result<bool, AudioResult>;
}

pub struct WasapiProcess {
    pub process_id: u32,
    pub volume_control: Option<Box<dyn SimpleAudioVolume>>,
    pub process_info: ProcessInfo,
}

impl WasapiProcess {
    pub fn new(
        process_id: u32,
        volume_control: Option<Box<dyn SimpleAudioVolume>>,
        process_info: ProcessInfo,
    ) -> Rc<std::cell::RefCell<Self>> {
        Rc::new(std::cell::RefCell::new(Self {
            process_id,
            volume_control,
            process_info,
        }))
    }
}

pub trait AudioControlUi {
    fn set_slider_position(&mut self, position: i32);
    fn set_mute_icon(&mut self, muted: bool);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectPosition {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct AudioControl {
    pub audio_level_slider: Option<isize>,
    pub audio_mute_toggle: Option<isize>,
    pub process_icon: Option<isize>,
    pub process_name: Option<isize>,
    pub audio_control_hwnd: Option<isize>,
    pub process: Option<Rc<std::cell::RefCell<WasapiProcess>>>,
    pub icon_muted: Option<isize>,
    pub icon_unmuted: Option<isize>,
}

impl Default for AudioControl {
    fn default() -> Self {
        Self {
            audio_level_slider: None,
            audio_mute_toggle: None,
            process_icon: None,
            process_name: None,
            audio_control_hwnd: None,
            process: None,
            icon_muted: None,
            icon_unmuted: None,
        }
    }
}

impl AudioControl {
    pub fn new(process: Rc<std::cell::RefCell<WasapiProcess>>) -> Self {
        Self {
            process: Some(process),
            ..Self::default()
        }
    }

    pub fn set_volume(&mut self, volume: f32) -> Result<(), AudioResult> {
        let volume = volume.clamp(0.0, 1.0);
        let process = self
            .process
            .as_ref()
            .ok_or(AudioResult { success: false })?;
        let mut process = process.borrow_mut();
        let volume_control = process
            .volume_control
            .as_mut()
            .ok_or(AudioResult { success: false })?;
        volume_control.set_master_volume(volume)
    }

    pub fn is_muted(&mut self) -> Result<bool, AudioResult> {
        let process = self
            .process
            .as_ref()
            .ok_or(AudioResult { success: false })?;
        let mut process = process.borrow_mut();
        let volume_control = process
            .volume_control
            .as_mut()
            .ok_or(AudioResult { success: false })?;
        volume_control.get_mute()
    }

    pub fn mute(&mut self) -> Result<(), AudioResult> {
        let process = self
            .process
            .as_ref()
            .ok_or(AudioResult { success: false })?;
        let mut process = process.borrow_mut();
        let volume_control = process
            .volume_control
            .as_mut()
            .ok_or(AudioResult { success: false })?;
        volume_control.set_mute(true)
    }

    pub fn unmute(&mut self) -> Result<(), AudioResult> {
        let process = self
            .process
            .as_ref()
            .ok_or(AudioResult { success: false })?;
        let mut process = process.borrow_mut();
        let volume_control = process
            .volume_control
            .as_mut()
            .ok_or(AudioResult { success: false })?;
        volume_control.set_mute(false)
    }

    pub fn toggle_mute_state(&mut self) -> Result<bool, AudioResult> {
        let muted = self.is_muted()?;
        if muted {
            self.unmute()?;
            Ok(false)
        } else {
            self.mute()?;
            Ok(true)
        }
    }

    pub fn update_ui(&mut self, ui: &mut impl AudioControlUi) -> Result<(), AudioResult> {
        let process = self
            .process
            .as_ref()
            .ok_or(AudioResult { success: false })?;
        let mut process = process.borrow_mut();
        let volume_control = process
            .volume_control
            .as_mut()
            .ok_or(AudioResult { success: false })?;

        let volume = volume_control.get_master_volume()?.clamp(0.0, 1.0);
        let muted = volume_control.get_mute()?;

        ui.set_slider_position((100.0 - volume * 100.0).round() as i32);
        ui.set_mute_icon(muted);
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    struct TestVolume {
        volume: f32,
        muted: bool,
    }

    impl SimpleAudioVolume for TestVolume {
        fn set_master_volume(&mut self, volume: f32) -> Result<(), AudioResult> {
            self.volume = volume.clamp(0.0, 1.0);
            Ok(())
        }

        fn get_master_volume(&mut self) -> Result<f32, AudioResult> {
            Ok(self.volume)
        }

        fn set_mute(&mut self, muted: bool) -> Result<(), AudioResult> {
            self.muted = muted;
            Ok(())
        }

        fn get_mute(&mut self) -> Result<bool, AudioResult> {
            Ok(self.muted)
        }
    }

    #[test]
    fn clamps_volume() {
        let process = WasapiProcess::new(
            42,
            Some(Box::new(TestVolume {
                volume: 0.5,
                muted: false,
            })),
            ProcessInfo::default(),
        );
        let mut control = AudioControl::new(process);

        control.set_volume(2.0).unwrap();

        let process = control.process.as_ref().unwrap();
        let mut process = process.borrow_mut();
        let volume_control = process.volume_control.as_mut().unwrap();
        assert_eq!(volume_control.get_master_volume().unwrap(), 1.0);
    }

    #[test]
    fn maps_slider_position() {
        assert_eq!(AudioControl::volume_from_slider_position(0), 1.0);
        assert_eq!(AudioControl::volume_from_slider_position(100), 0.0);
        assert_eq!(AudioControl::volume_from_slider_position(50), 0.5);
    }
}
