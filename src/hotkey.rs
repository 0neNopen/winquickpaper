use crate::{
    config::{keybind, General},
    win32::{OwnedHwnd, Registration},
};
use anyhow::Result;
use windows::{core::HRESULT, Win32::Foundation::ERROR_HOTKEY_ALREADY_REGISTERED};

pub fn register(host: &OwnedHwnd, c: &General) -> Result<(Registration, Option<String>)> {
    let primary = keybind(&c.hotkey);
    match primary {
        Ok(key) => match host.register(key) {
            Ok(binding) => return Ok((binding, None)),
            Err(e) if e.code() == HRESULT::from_win32(ERROR_HOTKEY_ALREADY_REGISTERED.0) => {}
            Err(e) => return Err(e.into()),
        },
        Err(e) => crate::log::record(e.to_string()),
    }
    Ok((
        host.register(keybind(&c.fallback_hotkey)?)?,
        Some(format!(
            "{} unavailable. Using {}.",
            c.hotkey, c.fallback_hotkey
        )),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};

    #[test]
    fn default_and_fallback_hotkeys_available() -> Result<()> {
        let defaults = General::default();
        for (id, combo) in [(901, &defaults.hotkey), (902, &defaults.fallback_hotkey)] {
            let (mods, vk) = keybind(combo)?;
            // SAFETY: thread-scoped hotkey registration immediately balanced by UnregisterHotKey.
            unsafe {
                RegisterHotKey(None, id, mods, vk)?;
                let _ = UnregisterHotKey(None, id);
            }
        }
        Ok(())
    }
}
