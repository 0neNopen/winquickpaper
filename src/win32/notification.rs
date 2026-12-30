use super::*;
pub const CALLBACK: u32 = WM_APP + 1;
pub struct Tray {
    info: NOTIFYICONDATAW,
    _icon: OwnedHicon,
}
fn fill(buf: &mut [u16], s: &str) {
    for (dst, ch) in buf.iter_mut().zip(s.encode_utf16()) {
        *dst = ch
    }
}
impl Tray {
    pub fn new(host: &OwnedHwnd) -> Result<Self> {
        // SAFETY: resource 101 is compiled into this module; no LR_SHARED, so this icon is owned.
        let icon = OwnedHicon(HICON(
            unsafe {
                LoadImageW(
                    Some(instance()?),
                    PCWSTR(101usize as *const u16),
                    IMAGE_ICON,
                    0,
                    0,
                    LR_DEFAULTSIZE,
                )?
            }
            .0,
        ));
        let mut info = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: host.0,
            uID: 1,
            uCallbackMessage: CALLBACK,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            hIcon: icon.0,
            ..Default::default()
        };
        fill(&mut info.szTip, "WinQuickPaper");
        let tray = Self { info, _icon: icon };
        tray.add()?;
        Ok(tray)
    }
    pub fn add(&self) -> Result<()> {
        // SAFETY: the host and icon outlive the shell's registration.
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &self.info).ok()?;
        }
        Ok(())
    }
    pub fn balloon(&self, text: &str) {
        let mut info = self.info;
        info.uFlags = NIF_INFO;
        info.dwInfoFlags = NIIF_INFO;
        fill(&mut info.szInfoTitle, "WinQuickPaper");
        fill(&mut info.szInfo, text);
        // SAFETY: initialized, bounded UTF-16 buffers retain at least one trailing zero.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &info);
        }
    }
    pub fn popup(&self, guard: bool) -> Result<usize> {
        // SAFETY: owned menu and host remain valid through the modal call; AppendMenu copies strings.
        unsafe {
            let menu = OwnedHmenu(CreatePopupMenu()?);
            for (id, label, checked) in crate::tray::menu(guard, autostart()) {
                let flags = if checked {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                AppendMenuW(menu.0, flags, id, &HSTRING::from(label))?;
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt)?;
            let _ = SetForegroundWindow(self.info.hWnd);
            let id = TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                self.info.hWnd,
                None,
            );
            PostMessageW(Some(self.info.hWnd), WM_NULL, WPARAM(0), LPARAM(0))?;
            Ok(id.0 as usize)
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: unregister while both the owner HWND and HICON are still live.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.info);
        }
    }
}
