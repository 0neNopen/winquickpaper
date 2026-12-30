use crate::{config::atomic, model::WallpaperPosition, pixels, win32::Monitor};
use anyhow::{anyhow, bail, Result};
use image::DynamicImage;
use std::path::{Path, PathBuf};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{System::Com::*, UI::Shell::*},
};

#[derive(Clone, Debug)]
pub struct Target {
    pub index: u32,
    id: HSTRING,
}

fn take_string(ptr: PWSTR) -> HSTRING {
    if ptr.is_null() {
        return HSTRING::new();
    }
    // SAFETY: the desktop getters transfer a NUL-terminated CoTaskMem string; copy before freeing.
    unsafe {
        let text = HSTRING::from_wide(ptr.as_wide());
        CoTaskMemFree(Some(ptr.0.cast()));
        text
    }
}
fn position(pos: WallpaperPosition) -> DESKTOP_WALLPAPER_POSITION {
    match pos {
        WallpaperPosition::Fill => DWPOS_FILL,
        WallpaperPosition::Fit => DWPOS_FIT,
        WallpaperPosition::Center => DWPOS_CENTER,
        WallpaperPosition::Span => DWPOS_SPAN,
        WallpaperPosition::Stretch => DWPOS_STRETCH,
    }
}

pub struct Desktop(IDesktopWallpaper);
impl Desktop {
    pub fn connect() -> Result<Self> {
        // SAFETY: the message thread holds its COM STA guard for the entire app lifetime.
        unsafe { Ok(Self(CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?)) }
    }
    pub fn target(&self, monitor: Monitor) -> Result<Target> {
        // SAFETY: COM owns the enumerator. Each returned string is copied before its buffer is freed.
        unsafe {
            for index in 0..self.0.GetMonitorDevicePathCount()? {
                let id = take_string(self.0.GetMonitorDevicePathAt(index)?);
                if self.0.GetMonitorRECT(&id).is_ok_and(|r| r == monitor.rect) {
                    return Ok(Target { index, id });
                }
            }
        }
        bail!("The active monitor is no longer connected")
    }
    pub fn set(
        &self,
        target: &Target,
        all: bool,
        file: &Path,
        pos: WallpaperPosition,
    ) -> Result<()> {
        let path = file
            .to_str()
            .ok_or_else(|| anyhow!("Invalid wallpaper path"))?;
        let file = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{unc}")
        } else {
            path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
        };
        let wide = HSTRING::from(file);
        let monitor = if all {
            PCWSTR::null()
        } else {
            PCWSTR(target.id.as_ptr())
        };
        // SAFETY: monitor is a live device string or the documented all-monitor null selector.
        unsafe {
            let original = self.0.GetPosition()?;
            self.0.SetPosition(position(pos))?;
            if let Err(e) = self.0.SetWallpaper(monitor, &wide) {
                let _ = self.0.SetPosition(original);
                return Err(e.into());
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Preview {
    position: Option<DESKTOP_WALLPAPER_POSITION>,
    originals: Vec<(HSTRING, HSTRING)>,
}
impl Preview {
    pub fn remember(&mut self, desktop: &Desktop, target: &Target) -> Result<()> {
        if !self.originals.iter().any(|(id, _)| *id == target.id) {
            // SAFETY: this STA owns the interface; GetWallpaper transfers one task-allocated path.
            unsafe {
                if self.position.is_none() {
                    self.position = Some(desktop.0.GetPosition()?)
                }
                let old = take_string(desktop.0.GetWallpaper(&target.id)?);
                self.originals.push((target.id.clone(), old));
            }
        }
        Ok(())
    }
    pub fn restore(&mut self, keep: Option<&Target>) -> Result<()> {
        if self.originals.is_empty() {
            return Ok(());
        }
        let desktop = Desktop::connect()?;
        let mut error = None;
        // SAFETY: owned UTF-16 paths are kept alive throughout each synchronous STA call.
        unsafe {
            if keep.is_none() {
                if let Some(pos) = self.position {
                    desktop.0.SetPosition(pos)?;
                }
            }
            self.originals.retain(|(id, path)| {
                if keep.is_some_and(|t| t.id == *id) {
                    return true;
                }
                if let Err(e) = desktop.0.SetWallpaper(id, path) {
                    error = Some(e);
                    true
                } else {
                    false
                }
            });
        }
        if let Some(e) = error {
            return Err(e.into());
        }
        Ok(())
    }
}

/// Worker only. Versioned paths preserve a previous preview baseline and other monitors' files.
pub fn safe_path(
    data: &Path,
    src: &Path,
    index: u32,
    decoded: Option<&DynamicImage>,
) -> Result<PathBuf> {
    if matches!(pixels::ext(src).as_str(), "jpg" | "jpeg" | "png") {
        return Ok(src.to_owned());
    }
    let folder = data.join("applied");
    std::fs::create_dir_all(&folder)?;
    let image;
    let img = if let Some(img) = decoded {
        img
    } else {
        image = pixels::read(src)?;
        &image
    };
    let bytes = pixels::png(img)?;
    let hash = blake3::hash(&bytes).to_hex();
    let dst = folder.join(format!("monitor_{index}_{}.png", &hash[..16]));
    if !dst.exists() {
        atomic(&dst, &bytes)?;
    }
    Ok(dst)
}
impl Desktop {
    pub fn background(&self) -> [u8; 3] {
        // SAFETY: the STA holds this COM interface. COLORREF stores red in the low byte.
        let bgr = unsafe { self.0.GetBackgroundColor() }.unwrap_or_default().0;
        [bgr as u8, (bgr >> 8) as u8, (bgr >> 16) as u8]
    }
    pub fn active_wallpapers(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        // SAFETY: STA owns COM interface; each monitor ID and wallpaper string is copied before CoTaskMemFree.
        unsafe {
            let Ok(count) = self.0.GetMonitorDevicePathCount() else {
                return paths;
            };
            for index in 0..count {
                let Ok(id_ptr) = self.0.GetMonitorDevicePathAt(index) else {
                    continue;
                };
                let id = take_string(id_ptr);
                if let Ok(path_ptr) = self.0.GetWallpaper(&id) {
                    let wp = take_string(path_ptr);
                    if !wp.is_empty() {
                        paths.push(PathBuf::from(wp.to_string_lossy()));
                    }
                }
            }
        }
        paths
    }
    pub fn prune_applied(&self, data: &Path) {
        let keep = self.active_wallpapers();
        let _ = prune_applied_in(&data.join("applied"), &keep);
    }
}

fn norm_key(p: &Path) -> String {
    let raw = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let s = raw.to_string_lossy();
    let trimmed = s.strip_prefix(r"\\?\").unwrap_or(&s);
    trimmed.to_ascii_lowercase()
}

fn is_applied_png(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("monitor_") else {
        return false;
    };
    let Some(stem) = rest.strip_suffix(".png") else {
        return false;
    };
    let Some((idx, hash)) = stem.split_once('_') else {
        return false;
    };
    !idx.is_empty()
        && idx.bytes().all(|b| b.is_ascii_digit())
        && hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn prune_applied_in(folder: &Path, keep: &[PathBuf]) -> Result<usize> {
    if !folder.try_exists()? {
        return Ok(0);
    }
    let active: std::collections::HashSet<String> = keep.iter().map(|p| norm_key(p)).collect();
    let mut removed = 0usize;
    for entry in std::fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_applied_png(name) || !path.is_file() {
            continue;
        }
        if !active.contains(&norm_key(&path)) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_monitor_com_snapshot() -> Result<()> {
        let _sta = crate::win32::files::Apartment::enter(COINIT_APARTMENTTHREADED)?;
        let desktop = Desktop::connect()?;
        let target = desktop.target(crate::win32::active_monitor()?)?;
        let mut preview = Preview::default();
        preview.remember(&desktop, &target)?;
        preview.remember(&desktop, &target)?;
        assert_eq!(preview.originals.len(), 1);
        assert!(preview.position.is_some());
        Ok(())
    }
    #[test]
    fn cached_apply_preserves_library() -> Result<()> {
        let f = crate::ingest::tests::Fixture::new("cache");
        let src = f.lib.join("view.webp");
        f.image.save(&src)?;
        let before = std::fs::read(&src)?;
        let path = safe_path(&f.data, &src, 2, None)?;
        assert!(path.starts_with(f.data.join("applied")));
        assert_eq!(image::open(path)?.into_rgb8(), f.image);
        assert_eq!(before, std::fs::read(src)?);
        Ok(())
    }
    #[test]
    fn prunes_unused_applied_cache() -> Result<()> {
        let f = crate::ingest::tests::Fixture::new("prune");
        let dir = f.data.join("applied");
        std::fs::create_dir_all(&dir)?;
        let active = dir.join("monitor_0_0123456789abcdef.png");
        let stale = dir.join("monitor_0_fedcba9876543210.png");
        let unrelated = dir.join("notes.txt");
        std::fs::write(&active, b"keep")?;
        std::fs::write(&stale, b"drop")?;
        std::fs::write(&unrelated, b"user")?;
        let removed = prune_applied_in(&dir, std::slice::from_ref(&active))?;
        assert_eq!(removed, 1);
        assert!(active.exists());
        assert!(!stale.exists());
        assert!(unrelated.exists());
        Ok(())
    }
}
