use std::io;
use std::path::PathBuf;

pub const INI_FILE_NAME: &str = "soundtray.ini";
pub const INI_SECTION: &str = "settings";
pub const INI_KEY: &str = "hotkey";

pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;

pub fn get_ini_path() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(INI_FILE_NAME))
}

pub fn hotkey_string_to_vk(key: &str) -> u32 {
    match key {
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "SPACE" => VK_SPACE,
        "ENTER" => VK_RETURN,
        "TAB" => VK_TAB,
        "ESC" => VK_ESCAPE,
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase() => key.as_bytes()[0] as u32,
        _ => VK_UP,
    }
}

pub fn vk_to_hotkey_string(vk: u32) -> String {
    match vk {
        VK_UP => "UP".to_owned(),
        VK_DOWN => "DOWN".to_owned(),
        VK_LEFT => "LEFT".to_owned(),
        VK_RIGHT => "RIGHT".to_owned(),
        VK_SPACE => "SPACE".to_owned(),
        VK_RETURN => "ENTER".to_owned(),
        VK_TAB => "TAB".to_owned(),
        VK_ESCAPE => "ESC".to_owned(),
        value if (b'A' as u32..=b'Z' as u32).contains(&value) => match char::from_u32(value) {
            Some(c) => c.to_string(),
            None => {
                log::warn!("vk_to_hotkey_string: invalid char for vk {value}");
                "UP".to_owned()
            }
        },
        _ => "UP".to_owned(),
    }
}

#[cfg(windows)]
pub fn config_load_hotkey() -> io::Result<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::System::WindowsProgramming::GetPrivateProfileStringW;

    let path = get_ini_path()?;
    let path_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let section_wide: Vec<u16> = INI_SECTION.encode_utf16().chain(Some(0)).collect();
    let key_wide: Vec<u16> = INI_KEY.encode_utf16().chain(Some(0)).collect();
    let default_wide: [u16; 3] = [b'U' as u16, b'P' as u16, 0];
    let mut buffer = [0u16; 64];

    let length = unsafe {
        GetPrivateProfileStringW(
            PCWSTR(section_wide.as_ptr()),
            PCWSTR(key_wide.as_ptr()),
            PCWSTR(default_wide.as_ptr()),
            Some(&mut buffer),
            PCWSTR(path_wide.as_ptr()),
        )
    } as usize;

    let key = String::from_utf16_lossy(&buffer[..length]);
    Ok(hotkey_string_to_vk(&key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_named_keys_in_both_directions() {
        let keys = [
            ("UP", VK_UP),
            ("DOWN", VK_DOWN),
            ("LEFT", VK_LEFT),
            ("RIGHT", VK_RIGHT),
            ("SPACE", VK_SPACE),
            ("ENTER", VK_RETURN),
            ("TAB", VK_TAB),
            ("ESC", VK_ESCAPE),
        ];

        for (name, value) in keys {
            assert_eq!(hotkey_string_to_vk(name), value);
            assert_eq!(vk_to_hotkey_string(value), name);
        }
    }

    #[test]
    fn maps_uppercase_letters_and_defaults_unknown_values_to_up() {
        assert_eq!(hotkey_string_to_vk("A"), b'A' as u32);
        assert_eq!(hotkey_string_to_vk("Z"), b'Z' as u32);
        assert_eq!(vk_to_hotkey_string(b'B' as u32), "B");
        assert_eq!(hotkey_string_to_vk("a"), VK_UP);
        assert_eq!(hotkey_string_to_vk("F1"), VK_UP);
        assert_eq!(vk_to_hotkey_string(0), "UP");
    }
}
