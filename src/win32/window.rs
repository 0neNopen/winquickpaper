use super::notification::CALLBACK;
use super::*;
use std::{cell::RefCell, collections::VecDeque};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("WinQuickPaper.Window");
pub const INDEX: u32 = WM_APP + 2;
pub const THUMB: u32 = WM_APP + 3;
pub const READY: u32 = WM_APP + 4;
pub const EXPLORER: u32 = WM_APP + 5;
pub const FRAME: u32 = WM_APP + 6;
pub const CONFIRM: u32 = WM_APP + 7;
pub const BLUR: u32 = WM_APP + 8;

thread_local! {
    static EVENTS:RefCell<VecDeque<MSG>>=const{RefCell::new(VecDeque::new())};
    // SAFETY: borrowed static UTF-16 string, registration has no owned handle.
    static TASKBAR:u32=unsafe{RegisterWindowMessageW(w!("TaskbarCreated"))};
}
/// Never access application state from here. COM and the shell can reenter this procedure.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let event = match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE | WM_HOTKEY | WM_TIMER | CALLBACK | INDEX | THUMB | READY | WM_KEYDOWN
        | WM_CHAR | WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_DISPLAYCHANGE | WM_DPICHANGED => msg,
        WM_ACTIVATE if wp.0 as u16 == WA_INACTIVE as u16 => BLUR,
        WM_SETTINGCHANGE if wp.0 == SPI_SETDESKWALLPAPER.0 as usize => CONFIRM,
        m if m != 0 && TASKBAR.with(|t| *t == m) => EXPLORER,
        // SAFETY: unhandled parameters are passed through unchanged during dispatch.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    };
    let message = MSG {
        hwnd,
        message: event,
        wParam: wp,
        lParam: if event == CONFIRM || event == WM_DPICHANGED {
            LPARAM(0)
        } else {
            lp
        },
        ..Default::default()
    };
    EVENTS.with(|q| q.borrow_mut().push_back(message));
    // SAFETY: sent messages can arrive inside GetMessage. Wake the outer loop without sharing pointers.
    unsafe {
        if InSendMessage().as_bool() {
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
    LRESULT(0)
}
pub fn host() -> Result<OwnedHwnd> {
    // SAFETY: static class strings, shared system cursor and a process-lifetime window procedure.
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance()?,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        // Concurrent graphics tests create independent hosts using this process-local class.
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread().into());
        }
        // Hidden top-level windows receive shell broadcasts, including wallpaper confirmation.
        Ok(OwnedHwnd(CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("WinQuickPaper"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(wc.hInstance),
            None,
        )?))
    }
}
#[derive(Copy, Clone)]
pub struct Wake(usize);
impl Wake {
    pub fn send(self, msg: u32) {
        // SAFETY: posts only integer notifications; workers join before the host is destroyed.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}
impl OwnedHwnd {
    pub fn wake(&self) -> Wake {
        Wake(self.0 .0 as usize)
    }
    pub fn matches(&self, msg: &MSG) -> bool {
        msg.hwnd == self.0
    }
    pub fn timer(&self, id: usize, ms: u32) -> Result<()> {
        // SAFETY: timer posts to this window and has no callback.
        ensure!(
            unsafe { SetTimer(Some(self.0), id, ms, None) } != 0,
            "SetTimer failed"
        );
        Ok(())
    }
    pub fn cancel(&self, id: usize) {
        // SAFETY: the window belongs to this thread. It may already have stopped its timer.
        unsafe {
            let _ = KillTimer(Some(self.0), id);
        }
    }
}
pub enum Pump {
    Quit,
    Wait,
    Animate,
}
pub fn run(mut event: impl FnMut(MSG) -> Pump) -> Result<()> {
    let mut animating = false;
    loop {
        let next = EVENTS.with(|q| q.borrow_mut().pop_front());
        let msg = if let Some(msg) = next {
            msg
        } else {
            let mut msg = MSG::default();
            // SAFETY: the MSG remains initialized through dispatch, which never borrows the outer app.
            unsafe {
                if animating && !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    MSG {
                        message: FRAME,
                        ..Default::default()
                    }
                } else {
                    if !animating {
                        let result = GetMessageW(&mut msg, None, 0, 0).0;
                        ensure!(result != -1, "GetMessage failed");
                        if result == 0 {
                            break;
                        }
                    }
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    continue;
                }
            }
        };
        animating = match event(msg) {
            Pump::Quit => break,
            Pump::Wait => false,
            Pump::Animate => true,
        };
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    Picker,
    Transition(Placement),
}

impl OwnedHwnd {
    pub fn surface(m: Monitor, kind: SurfaceKind) -> Result<Self> {
        let ex = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | match kind {
                SurfaceKind::Picker => WS_EX_TOPMOST,
                SurfaceKind::Transition(Placement::TopmostBelowShell) => {
                    WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST
                }
                SurfaceKind::Transition(Placement::AboveDesktop) => {
                    WS_EX_TRANSPARENT | WS_EX_NOACTIVATE
                }
            };
        // SAFETY: this thread registered CLASS, bounds come from GetMonitorInfo, no pointer parameters.
        unsafe {
            Ok(Self(CreateWindowExW(
                ex,
                CLASS,
                w!("WinQuickPaper Surface"),
                WS_POPUP,
                m.rect.left,
                m.rect.top,
                m.width as i32,
                m.height as i32,
                None,
                None,
                Some(instance()?),
                None,
            )?))
        }
    }
    pub fn show(&self, m: Monitor, kind: SurfaceKind) -> Result<()> {
        let (order, flags) = match kind {
            SurfaceKind::Picker => (HWND_TOPMOST, SWP_SHOWWINDOW),
            SurfaceKind::Transition(placement) => (
                placement.insert_after(self.0),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            ),
        };
        // SAFETY: the owned window is live on its creating thread. A transition never requests focus.
        unsafe {
            SetWindowPos(
                self.0,
                Some(order),
                m.rect.left,
                m.rect.top,
                m.width as i32,
                m.height as i32,
                flags,
            )?;
            if kind == SurfaceKind::Picker {
                let _ = SetForegroundWindow(self.0);
            }
        }
        Ok(())
    }
}
