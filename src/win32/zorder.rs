//! Read-only shell inspection. All enumerated windows are borrowed, never reparented.
use super::*;
use crate::model::TransitionLayer;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    TopmostBelowShell,
    AboveDesktop,
}

impl Placement {
    pub fn resolve(layer: TransitionLayer, desktop_showing: bool) -> Self {
        match layer {
            TransitionLayer::Topmost => Self::TopmostBelowShell,
            TransitionLayer::BehindWindows => Self::AboveDesktop,
            TransitionLayer::Auto if desktop_showing => Self::TopmostBelowShell,
            TransitionLayer::Auto => Self::AboveDesktop,
        }
    }

    pub(super) fn insert_after(self, own: HWND) -> HWND {
        match self {
            Self::TopmostBelowShell => top_level()
                .take_while(|&hwnd| is_topmost(hwnd))
                .filter(|&hwnd| hwnd != own)
                .last()
                .unwrap_or(HWND_TOPMOST),
            Self::AboveDesktop => above_desktop(own),
        }
    }
}

// Z-order can change during traversal. Bound the walk even if concurrent moves form a cycle.
fn top_level() -> impl Iterator<Item = HWND> {
    // SAFETY: these queries return borrowed, top-level HWNDs. An expired handle ends the walk.
    unsafe {
        std::iter::successors(GetTopWindow(None).ok(), |&cur| {
            GetWindow(cur, GW_HWNDNEXT).ok()
        })
        .take(65_536)
    }
}

fn styles(hwnd: HWND) -> WINDOW_EX_STYLE {
    // SAFETY: GWL_EXSTYLE reads a scalar only, including for windows in other processes.
    WINDOW_EX_STYLE(unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32)
}

fn is_topmost(hwnd: HWND) -> bool {
    styles(hwnd).contains(WS_EX_TOPMOST)
}

struct Desktop {
    shell: HWND,
    progman: Option<HWND>,
}

impl Desktop {
    fn locate() -> Self {
        // SAFETY: no ownership is transferred. The static class name is NUL-terminated.
        unsafe {
            Self {
                shell: GetShellWindow(),
                progman: FindWindowW(w!("Progman"), None).ok(),
            }
        }
    }

    fn matches(&self, hwnd: HWND) -> bool {
        if hwnd == self.shell || Some(hwnd) == self.progman {
            return true;
        }
        // Identify a desktop view hosted separately by Explorer. No messages or parenting.
        let mut name = [0; 32];
        // SAFETY: hwnd comes from the top-level walk. The class output is bounded and
        // FindWindowExW checks only direct children of this non-null parent.
        unsafe {
            let n = GetClassNameW(hwnd, &mut name);
            n > 0
                && name[..n as usize]
                    .iter()
                    .copied()
                    .eq("WorkerW".encode_utf16())
                && FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None).is_ok()
        }
    }

    fn showing(&self, order: impl Iterator<Item = HWND>, pid: u32, monitor: RECT) -> bool {
        !order
            .take_while(|&hwnd| !self.matches(hwnd))
            .any(|hwnd| covers_monitor(hwnd, pid, monitor))
    }
}

fn intersects(a: RECT, b: RECT) -> bool {
    a.left.max(b.left) < a.right.min(b.right) && a.top.max(b.top) < a.bottom.min(b.bottom)
}

fn covers_monitor(hwnd: HWND, pid: u32, monitor: RECT) -> bool {
    let mut owner = 0;
    let mut rect = RECT::default();
    let mut cloaked = 0u32;
    // SAFETY: the HWND is borrowed for queries only. Each out parameter points to a live,
    // correctly sized value, including the DWORD expected by DWMWA_CLOAKED.
    unsafe {
        if GetWindowThreadProcessId(hwnd, Some(&mut owner)) == 0
            || owner == pid
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || (styles(hwnd) & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW)).0 != 0
            || GetWindowRect(hwnd, &mut rect).is_err()
            || !intersects(rect, monitor)
        {
            return false;
        }
        // A window may have disappeared between the rectangle and cloak queries.
        let status = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        status.is_ok() && cloaked == 0
    }
}

pub fn desktop_showing(monitor: Monitor) -> bool {
    let desktop = Desktop::locate();
    // SAFETY: returns a scalar ID for the current process without opening a handle.
    let pid = unsafe { GetCurrentProcessId() };
    desktop.showing(top_level(), pid, monitor.rect)
}

fn above_desktop(own: HWND) -> HWND {
    let desktop = Desktop::locate();
    let Some(shell) = top_level()
        .find(|&hwnd| desktop.matches(hwnd))
        .or(desktop.progman)
        .or_else(|| (!desktop.shell.is_invalid()).then_some(desktop.shell))
    else {
        return HWND_BOTTOM;
    };
    // SAFETY: query borrowed siblings immediately before positioning our own window.
    unsafe {
        let mut prev = GetWindow(shell, GW_HWNDPREV).ok();
        if prev == Some(own) {
            prev = GetWindow(own, GW_HWNDPREV).ok();
        }
        if let Some(anchor) =
            prev.filter(|&h| h != own && IsWindow(Some(h)).as_bool() && !is_topmost(h))
        {
            return anchor;
        }
    }
    // If the desktop leads the non-topmost band, HWND_BOTTOM would bury the wipe.
    // HWND_TOP keeps a non-topmost popup below the topmost band and above the desktop.
    HWND_TOP
}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::*;
    use TransitionLayer::*;

    #[test]
    fn raised_desktop_stops_the_app_scan() -> Result<()> {
        let m = active_monitor()?;
        let desktop = Desktop::locate();
        let shell = desktop.progman.expect("Explorer desktop required");
        // SAFETY: stock control class, no parent or external data. The test owns and
        // destroys this tiny non-activating window on its creating thread.
        let (app, pid) = unsafe {
            let app = OwnedHwnd(CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                w!("STATIC"),
                None,
                WS_POPUP,
                m.rect.left,
                m.rect.top,
                8,
                8,
                None,
                None,
                Some(instance()?),
                None,
            )?);
            assert!(!covers_monitor(app.0, 0, m.rect));
            let _ = ShowWindow(app.0, SW_SHOWNOACTIVATE);
            (app, GetCurrentProcessId())
        };
        // Use fixed orders and PID 0 as the observer to model an external app.
        // Explorer and the user's real windows stay in their original positions.
        assert!(!desktop.showing([app.0, shell].into_iter(), 0, m.rect));
        assert!(desktop.showing([shell, app.0].into_iter(), 0, m.rect));
        assert!(desktop.showing([app.0, shell].into_iter(), pid, m.rect));
        Ok(())
    }

    #[test]
    fn transition_windows_keep_their_z_order() -> Result<()> {
        use window::SurfaceKind::Transition;

        let _host = window::host()?;
        let mut m = active_monitor()?;
        m.width = 32;
        m.height = 32;
        let desktop = Desktop::locate();
        let progman = desktop.progman.expect("Explorer desktop required");
        let kind = Transition(TopmostBelowShell);
        // A transparent, non-activating marker also exercises an otherwise empty topmost band.
        let marker = OwnedHwnd::surface(m, kind)?;
        marker.show(m, kind)?;
        let existing: Vec<_> = top_level().filter(|&h| is_topmost(h)).collect();
        assert!(existing.contains(&marker.0));
        let window = OwnedHwnd::surface(m, kind)?;
        window.show(m, kind)?;
        let required =
            WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
        assert!(styles(window.0).contains(required | WS_EX_TOPMOST));
        let order: Vec<_> = top_level().collect();
        let rank = |hwnd| {
            order
                .iter()
                .position(|&h| h == hwnd)
                .expect("window missing")
        };
        let transition = rank(window.0);
        assert!(transition < rank(progman));
        for (i, &hwnd) in order.iter().enumerate() {
            if existing.contains(&hwnd) && is_topmost(hwnd) {
                assert!(
                    i < transition,
                    "pre-existing topmost window {hwnd:?} below wipe"
                );
            }
        }
        drop(window);

        let kind = Transition(AboveDesktop);
        let window = OwnedHwnd::surface(m, kind)?;
        window.show(m, kind)?;
        assert!(styles(window.0).contains(required));
        assert!(!is_topmost(window.0));
        let mut order = top_level();
        assert!(order.any(|hwnd| hwnd == marker.0));
        assert!(order.any(|hwnd| hwnd == window.0));
        assert!(order.next().is_some_and(|h| desktop.matches(h)));
        Ok(())
    }

    #[test]
    fn resolve_all_layer_combinations() {
        for (layer, desktop, expected) in [
            (Auto, true, TopmostBelowShell),
            (Auto, false, AboveDesktop),
            (Topmost, true, TopmostBelowShell),
            (Topmost, false, TopmostBelowShell),
            (BehindWindows, true, AboveDesktop),
            (BehindWindows, false, AboveDesktop),
        ] {
            assert_eq!(Placement::resolve(layer, desktop), expected);
        }
    }

    #[test]
    fn monitor_intersection_requires_positive_area() {
        let m = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1200,
        };
        assert!(intersects(
            m,
            RECT {
                left: -1,
                top: 100,
                right: 200,
                bottom: 200
            }
        ));
        assert!(!intersects(
            m,
            RECT {
                left: 0,
                top: 100,
                right: 200,
                bottom: 200
            }
        ));
        assert!(!intersects(
            m,
            RECT {
                left: -80,
                top: 0,
                right: -80,
                bottom: 100
            }
        ));
        assert!(!intersects(
            m,
            RECT {
                left: -80,
                top: 30,
                right: -20,
                bottom: 20
            }
        ));
    }
}
