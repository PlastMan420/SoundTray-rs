use windows::{Win32::{Foundation::HINSTANCE, UI::WindowsAndMessaging::{HICON, LoadIconW}}, core::PCWSTR};

pub unsafe fn load_resource_icon(instance: HINSTANCE, resource_id: u16) -> windows::core::Result<HICON> {
  LoadIconW(Some(instance), resource_name(resource_id))
}

pub fn resource_name(resource_id: u16) -> PCWSTR {
  PCWSTR(resource_id as usize as *const u16)
}
