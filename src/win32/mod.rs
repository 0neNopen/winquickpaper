pub mod files;
pub mod window;
use anyhow::{ensure, Result};
use std::{os::windows::ffi::OsStrExt, path::Path};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

macro_rules! owned {
    ($name:ident,$handle:ident,$destroy:ident) => {
        pub struct $name(pub(crate) $handle);
        impl Drop for $name {
            fn drop(&mut self) {
                // SAFETY: private constructor transfers a unique live handle to this thread-bound guard.
                unsafe {
                    let _ = $destroy(self.0);
                }
            }
        }
    };
}
owned!(OwnedHandle, HANDLE, CloseHandle);
owned!(OwnedHwnd, HWND, DestroyWindow);
owned!(OwnedHicon, HICON, DestroyIcon);
owned!(OwnedHmenu, HMENU, DestroyMenu);

pub fn startup() -> Result<Option<OwnedHandle>> {
    // SAFETY: before creating any windows, static mutex name, default security.
    unsafe {
        // The embedded manifest may already have fixed this process's awareness.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let guard = OwnedHandle(CreateMutexW(
            None,
            false,
            w!("Local\\WinQuickPaper_SingleInstance_Mutex"),
        )?);
        Ok((GetLastError() != ERROR_ALREADY_EXISTS).then_some(guard))
    }
}
pub fn instance() -> Result<HINSTANCE> {
    // SAFETY: the executable module is borrowed for process lifetime.
    unsafe { Ok(GetModuleHandleW(None)?.into()) }
}
#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub rect: RECT,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub cursor: (f32, f32),
}
pub fn active_monitor() -> Result<Monitor> {
    // SAFETY: stack outputs are writable; the monitor is borrowed for these queries only.
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt)?;
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(mon, &mut info).ok()?;
        let rect = info.rcMonitor;
        ensure!(
            rect.right > rect.left && rect.bottom > rect.top,
            "Invalid monitor bounds"
        );
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        Ok(Monitor {
            rect,
            width: (rect.right - rect.left) as u32,
            height: (rect.bottom - rect.top) as u32,
            scale: x.max(96) as f32 / 96.,
            cursor: ((pt.x - rect.left) as f32, (pt.y - rect.top) as f32),
        })
    }
}
pub fn busy() -> bool {
    // SAFETY: shell notification query returns a value without transferring resources.
    unsafe {
        matches!(
            SHQueryUserNotificationState(),
            Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN)
        )
    }
}
pub fn release_idle_pages() {
    // SAFETY: pseudo-handle is always valid; the sentinel asks Windows to evict reclaimable pages once.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("WinQuickPaper");
pub fn autostart() -> bool {
    let mut len = 0;
    // SAFETY: predefined borrowed HKCU and a size-only query with a live u32 output.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut len),
        ) == ERROR_SUCCESS
    }
}
pub fn set_autostart(on: bool) -> Result<()> {
    // SAFETY: predefined key, static names; the quoted UTF-16 command includes its terminating NUL.
    unsafe {
        if on {
            let exe = std::env::current_exe()?;
            let value: Vec<_> = std::iter::once(34)
                .chain(exe.as_os_str().encode_wide())
                .chain([34, 0])
                .collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            )
            .ok()?;
        } else if autostart() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok()?;
        }
    }
    Ok(())
}
pub fn open(path: &Path) -> Result<()> {
    let name = HSTRING::from(path.as_os_str());
    // SAFETY: shell borrows the terminated path for the call, returning a status code only.
    let status = unsafe { ShellExecuteW(None, w!("open"), &name, None, None, SW_SHOWNORMAL) };
    ensure!(status.0 as isize > 32, "Cannot open {}", path.display());
    Ok(())
}

use windows::Win32::UI::Input::KeyboardAndMouse::*;
pub struct Registration(HWND);
impl OwnedHwnd {
    pub fn register(
        &self,
        (mods, key): (HOT_KEY_MODIFIERS, u32),
    ) -> windows::core::Result<Registration> {
        // SAFETY: the host lives on this thread; one registration id is reserved for the picker.
        unsafe {
            RegisterHotKey(Some(self.0), 1, mods | MOD_NOREPEAT, key)?;
        }
        Ok(Registration(self.0))
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: registration is released before the owning host on the registering thread.
        unsafe {
            let _ = UnregisterHotKey(Some(self.0), 1);
        }
    }
}
pub fn pressed(key: VIRTUAL_KEY) -> bool {
    // SAFETY: read the current message's modifier state on the UI thread.
    unsafe { GetKeyState(key.0 as i32) < 0 }
}
pub mod notification;

pub fn virtual_screen() -> (i32, i32, u32, u32) {
    // SAFETY: scalar metrics only, queried by the per-monitor-aware UI thread.
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32,
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32,
        )
    }
}
mod zorder;
pub use zorder::{desktop_showing, Placement};
