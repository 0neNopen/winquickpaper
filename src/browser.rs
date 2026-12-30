use crate::{
    filter,
    model::{ColorBucket, FilterState, InputMode, WallpaperEntry, SWATCHES},
    spring::Spring,
    win32,
};
use std::{
    hash::{BuildHasher, RandomState},
    path::Path,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(PartialEq, Eq, Debug)]
pub enum Action {
    Idle,
    Draw,
    Close,
    Preview,
    Apply(bool),
}
#[derive(Default)]
pub struct Browser {
    pub filter: FilterState,
    pub mode: InputMode,
    pub selection: Vec<usize>,
    pub scroll: Spring,
    wrap: bool,
    leading: Option<u16>,
    wheel: i32,
}
impl Browser {
    pub fn new(entries: &[WallpaperEntry], last: Option<&Path>, wrap: bool) -> Self {
        let mut b = Self {
            wrap,
            ..Default::default()
        };
        b.refresh(entries, last);
        b
    }
    pub fn refresh(&mut self, entries: &[WallpaperEntry], last: Option<&Path>) {
        self.selection = filter::results(entries, &self.filter);
        let i = last
            .and_then(|p| {
                self.selection
                    .iter()
                    .position(|&i| entries.get(i).is_some_and(|e| e.path == p))
            })
            .unwrap_or(0);
        self.scroll.jump(i as f32);
    }
    pub fn current(&self) -> Option<usize> {
        filter::index(self.scroll.target as i64, self.selection.len(), self.wrap)
            .and_then(|i| self.selection.get(i).copied())
    }
    pub fn go(&mut self, target: i64) -> Action {
        let n = self.selection.len();
        if let Some(i) = filter::index(target, n, self.wrap) {
            self.scroll.target = if self.wrap && n >= 3 {
                target as f32
            } else {
                i as f32
            };
            if (self.scroll.pos - self.scroll.target).abs() > 12. {
                self.scroll.jump(self.scroll.target);
            }
        }
        Action::Draw
    }
    fn move_by(&mut self, delta: i64) -> Action {
        self.go(self.scroll.target as i64 + delta)
    }
    pub fn wheel(&mut self, delta: i16) -> Action {
        self.wheel += delta as i32;
        let steps = self.wheel / 120;
        self.wheel %= 120;
        if steps == 0 {
            return Action::Idle;
        }
        self.move_by(-i64::from(steps))
    }
    pub fn color(&mut self, entries: &[WallpaperEntry], color: ColorBucket) -> Action {
        self.filter.color = color;
        self.refresh(entries, None);
        Action::Draw
    }
    pub fn search(&mut self) -> Action {
        self.mode = InputMode::Search;
        Action::Draw
    }
    pub fn character(&mut self, ch: u16, entries: &[WallpaperEntry]) -> Action {
        if self.mode == InputMode::Browse {
            return if ch == 47 {
                self.search()
            } else {
                Action::Idle
            };
        }
        if (0xd800..=0xdbff).contains(&ch) {
            self.leading = Some(ch);
            return Action::Idle;
        }
        let mut units = self.leading.take().into_iter().chain([ch]);
        if let Some(Ok(c)) = char::decode_utf16(&mut units).next() {
            if !c.is_control() && self.filter.query.len() < 256 {
                self.filter.query.push(c);
                self.refresh(entries, None);
                return Action::Draw;
            }
        }
        Action::Idle
    }
    pub fn key(&mut self, key: u16, entries: &[WallpaperEntry]) -> Action {
        self.key_with(
            key,
            win32::pressed(VK_SHIFT),
            win32::pressed(VK_CONTROL),
            entries,
        )
    }
    fn key_with(
        &mut self,
        key: u16,
        shift: bool,
        ctrl: bool,
        entries: &[WallpaperEntry],
    ) -> Action {
        let search = self.mode == InputMode::Search;
        let step = if shift { 5 } else { 1 };
        match VIRTUAL_KEY(key) {
            VK_ESCAPE if search => {
                self.mode = InputMode::Browse;
                self.leading = None;
                self.filter.query.clear();
                self.refresh(entries, None);
                Action::Draw
            }
            VK_ESCAPE if self.selection.is_empty() && self.filter.color != ColorBucket::All => {
                self.color(entries, ColorBucket::All)
            }
            VK_ESCAPE => Action::Close,
            VK_RETURN => Action::Apply(shift),
            VK_LEFT => self.move_by(-step),
            VK_RIGHT => self.move_by(step),
            VK_BACK if search => {
                self.filter.query.pop();
                self.refresh(entries, None);
                Action::Draw
            }
            _ if search => Action::Idle,
            VK_F if ctrl => self.search(),
            VK_A | VK_H => self.move_by(-1),
            VK_D | VK_L => self.move_by(1),
            VK_PRIOR => self.move_by(-5),
            VK_NEXT => self.move_by(5),
            VK_HOME => self.go(0),
            VK_END => self.go(self.selection.len().saturating_sub(1) as i64),
            VK_SPACE => Action::Preview,
            VK_R if self.selection.len() > 1 => {
                let n = self.selection.len() as i64;
                let random = RandomState::new().hash_one(key) % (n as u64 - 1);
                self.go((self.scroll.target as i64 + 1 + random as i64).rem_euclid(n))
            }
            VK_TAB => {
                let next = (self.filter.color as usize + if shift { 9 } else { 1 }) % 10;
                self.color(entries, SWATCHES[next])
            }
            _ if (48..=57).contains(&key) => self.color(entries, SWATCHES[(key - 48) as usize]),
            _ => Action::Idle,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mode_isolation_and_escape() {
        let entries = vec![WallpaperEntry::default(); 7];
        let mut b = Browser::new(&entries, None, true);
        b.key_with(VK_LEFT.0, false, false, &entries);
        assert_eq!(b.current(), Some(6));
        b.character(47, &entries);
        for c in "adr".encode_utf16() {
            assert_eq!(b.key_with(c - 32, false, false, &entries), Action::Idle);
            b.character(c, &entries);
        }
        assert_eq!(b.filter.query, "adr");
        assert_eq!(
            b.key_with(VK_ESCAPE.0, false, false, &entries),
            Action::Draw
        );
        assert_eq!(b.mode, InputMode::Browse);
        assert_eq!(
            b.key_with(VK_ESCAPE.0, false, false, &entries),
            Action::Close
        );
    }
}
