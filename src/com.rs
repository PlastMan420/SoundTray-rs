use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use crate::logger::ApplicationError;

pub struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

impl Com {
    pub unsafe fn initialize() -> Result<(), ApplicationError> {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(ApplicationError::ComInitialization)
    }
}
