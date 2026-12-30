pub const PICKER: usize = 1;
pub const LIBRARY: usize = 2;
pub const INBOX: usize = 3;
pub const REFRESH: usize = 4;
pub const GUARD: usize = 5;
pub const AUTO: usize = 6;
pub const CONFIG: usize = 7;
pub const EXIT: usize = 8;

pub fn menu(guard: bool, auto: bool) -> [(usize, &'static str, bool); 8] {
    [
        (PICKER, "Open Picker", false),
        (LIBRARY, "Open Wallpapers Folder", false),
        (INBOX, "Open _Inbox Folder", false),
        (REFRESH, "Re-index Library", false),
        (GUARD, "Pause in Fullscreen Games", guard),
        (AUTO, "Start with Windows", auto),
        (CONFIG, "Open config.toml", false),
        (EXIT, "Exit", false),
    ]
}
pub use crate::win32::notification::Tray;
