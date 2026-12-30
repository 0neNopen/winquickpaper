use crate::{
    browser::{Action, Browser},
    config::Ui,
    decoder::Decoder,
    model::{InputMode, WallpaperEntry},
    render::{
        carousel::{self, Cache},
        dcomp::Surface,
        pill::{Hit, Pill},
        Frame,
    },
    win32::{self, window},
};
use anyhow::Result;
use std::{collections::HashSet, path::Path, time::Instant};
use windows::Win32::UI::WindowsAndMessaging::*;

const CARET: usize = 1;
pub struct Picker {
    pub browser: Browser,
    cache: Cache,
    loading: HashSet<String>,
    failed: HashSet<String>,
    incoming: Vec<(String, Frame)>,
    surface: Surface,
    pill: Pill,
    ui: Ui,
    caret: bool,
    cold: bool,
    last: Instant,
}
impl Picker {
    pub fn open(entries: &[WallpaperEntry], last: Option<&Path>, ui: &Ui) -> Result<Self> {
        let monitor = win32::active_monitor()?;
        let surface = Surface::new(monitor, window::SurfaceKind::Picker)?;
        Ok(Self {
            browser: Browser::new(entries, last, ui.wrap_around),
            cache: Cache::default(),
            loading: HashSet::new(),
            incoming: vec![],
            failed: HashSet::new(),
            surface,
            pill: Pill::new(monitor, ui.show_counter),
            ui: ui.clone(),
            caret: false,
            cold: true,
            last: Instant::now(),
        })
    }
    pub fn loaded(&mut self, key: String, frame: Result<Frame>) {
        self.loading.remove(&key);
        match frame {
            Ok(frame) => self.incoming.push((key, frame)),
            Err(e) => {
                crate::log::record(format!("Thumbnail {key}: {e}"));
                self.failed.insert(key);
            }
        }
    }
    pub fn draw(&mut self, entries: &[WallpaperEntry], decoder: &Decoder) -> Result<()> {
        let m = self.surface.monitor;
        let browser = &mut self.browser;
        let now = Instant::now();
        if browser.scroll.moving() {
            browser.scroll.step((now - self.last).as_secs_f32());
        } else if self.ui.wrap_around && browser.selection.len() >= 3 {
            browser.scroll.jump(
                browser
                    .scroll
                    .target
                    .rem_euclid(browser.selection.len() as f32),
            );
        }
        self.last = now;
        let cards = carousel::layout(m, &self.ui, &browser.selection, browser.scroll.pos);
        self.surface.draw(|g, reset| {
            if reset {
                self.cache = Cache::default();
                self.pill.reset();
            }
            for (key, frame) in &self.incoming {
                self.cache.upload(g, key.clone(), frame)?;
            }
            self.cache.draw(g, &cards, entries, m.scale)?;
            self.pill.draw(
                g,
                &browser.filter,
                browser.mode == InputMode::Search,
                self.caret,
                browser.selection.len(),
                entries.len(),
            )
        })?;
        self.incoming.clear();
        let center = browser.scroll.pos.round() as i64;
        for offset in [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5] {
            if self.loading.len() >= 15 {
                break;
            }
            let Some(e) = crate::filter::index(
                center + offset,
                browser.selection.len(),
                self.ui.wrap_around,
            )
            .and_then(|i| browser.selection.get(i))
            .and_then(|&i| entries.get(i)) else {
                continue;
            };
            if !self.cache.has(&e.thumb)
                && !self.failed.contains(&e.thumb)
                && self.loading.insert(e.thumb.clone())
            {
                decoder.thumb(e.thumb.clone());
            }
        }
        // Release unused Direct2D/DXGI caches once after the initial batch uploads
        // without evicting working-set code pages while the user is actively browsing.
        if self.cold && self.loading.is_empty() && !browser.scroll.moving() {
            self.cold = false;
            self.surface.release_caches();
        }
        Ok(())
    }
    pub fn event(&mut self, msg: &MSG, entries: &[WallpaperEntry]) -> Result<Action> {
        if msg.message == window::FRAME {
            return Ok(Action::Draw);
        }
        if !self.surface.window.matches(msg) {
            return Ok(Action::Idle);
        }
        let b = &mut self.browser;
        let before = b.mode;
        let lp = msg.lParam.0;
        let action = match msg.message {
            WM_CLOSE | window::BLUR | WM_DISPLAYCHANGE | WM_DPICHANGED => Action::Close,
            WM_TIMER if msg.wParam.0 == CARET => {
                self.caret = !self.caret;
                Action::Draw
            }
            WM_CHAR => b.character(msg.wParam.0 as u16, entries),
            WM_KEYDOWN if lp & (1 << 30) != 0 && matches!(msg.wParam.0, 13 | 27 | 32) => {
                Action::Idle
            }
            WM_KEYDOWN => b.key(msg.wParam.0 as u16, entries),
            WM_MOUSEWHEEL => b.wheel((msg.wParam.0 >> 16) as i16),
            WM_LBUTTONDOWN => {
                let (x, y) = (lp as i16 as f32, (lp >> 16) as i16 as f32);
                match self.pill.hit(x, y) {
                    Some(Hit::Search) => b.search(),
                    Some(Hit::Color(color)) => b.color(entries, color),
                    Some(Hit::Body) => Action::Idle,
                    None => {
                        let cards = carousel::layout(
                            self.surface.monitor,
                            &self.ui,
                            &b.selection,
                            b.scroll.pos,
                        );
                        match carousel::hit(&cards, x, y) {
                            None => Action::Close,
                            Some(slot) if slot == b.scroll.pos.round() as i64 => {
                                b.scroll.jump(slot as f32);
                                Action::Apply(false)
                            }
                            Some(slot) => b.go(slot),
                        }
                    }
                }
            }
            _ => Action::Idle,
        };
        if b.mode != before {
            self.caret = b.mode == InputMode::Search;
            if self.caret {
                self.surface.window.timer(CARET, 520)?;
            } else {
                self.surface.window.cancel(CARET);
            }
        }
        Ok(action)
    }
}
