//! Render to an unshared bitmap without an HWND, swap chain or desktop capture.
use super::dcomp::{properties, Gpu};
use anyhow::{ensure, Result};
use image::{Rgba, RgbaImage};
use windows::{
    core::Interface,
    Win32::Graphics::Direct2D::{Common::D2D_SIZE_U, *},
};

impl Gpu {
    /// Allocate a transparent, 96 DPI Direct2D render target.
    pub fn offscreen(width: u32, height: u32) -> Result<Self> {
        ensure!(width > 0 && height > 0, "Empty render target");
        let (gpu, _device) = Self::device_context()?;
        // SAFETY: no initial data, and the context retains the same-device target.
        unsafe {
            let bitmap = gpu.dc.CreateBitmap(
                D2D_SIZE_U { width, height },
                None,
                0,
                &properties(D2D1_BITMAP_OPTIONS_TARGET),
            )?;
            gpu.dc.SetTarget(&bitmap);
        }
        Ok(gpu)
    }

    /// Draw one frame and return straight-alpha RGBA pixels from this context only.
    pub fn render_rgba(&self, paint: impl FnOnce(&Self) -> Result<()>) -> Result<RgbaImage> {
        self.render(paint)?;
        self.read_rgba()
    }

    pub(super) fn read_rgba(&self) -> Result<RgbaImage> {
        // SAFETY: the completed target is copied to a same-size BGRA staging bitmap.
        // Map exposes pitch bytes per row until Unmap. No mapped pointer escapes.
        unsafe {
            let src: ID2D1Bitmap1 = self.dc.GetTarget()?.cast()?;
            let size = src.GetPixelSize();
            let props = properties(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
            let copy = self.dc.CreateBitmap(size, None, 0, &props)?;
            copy.CopyFromBitmap(None, &src, None)?;
            let mapped = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let pitch = mapped.pitch as usize;
            if mapped.bits.is_null() || pitch < size.width as usize * 4 {
                copy.Unmap()?;
                anyhow::bail!("Invalid mapped image");
            }
            let image = RgbaImage::from_fn(size.width, size.height, |x, y| {
                let p = mapped.bits.add(y as usize * pitch + x as usize * 4);
                let a = *p.add(3);
                let channel =
                    |n: u8| ((n as u32 * 255 + u32::from(a) / 2) / a.max(1) as u32).min(255) as u8;
                Rgba([channel(*p.add(2)), channel(*p.add(1)), channel(*p), a])
            });
            copy.Unmap()?;
            Ok(image)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Wallpaper, render::transition, win32::files::Apartment};
    use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

    #[test]
    fn bitmap_target_clears_between_frames() -> Result<()> {
        let _com = Apartment::enter(COINIT_APARTMENTTHREADED)?;
        let gpu = Gpu::offscreen(37, 11)?;
        let image = gpu.bitmap(37, 11, &[32, 64, 96, 255].repeat(37 * 11))?;
        let frame = gpu.render_rgba(|g| {
            transition::paint(g, &image, &Wallpaper::default(), (0., 0.), 1., 0.5)
        })?;
        assert_eq!(frame.dimensions(), (37, 11));
        let [r, g, b, a] = frame.get_pixel(36, 10).0;
        assert!(r > g && g > b && (127..=128).contains(&a));
        assert!(gpu.render_rgba(|_| Ok(()))?.pixels().all(|p| p[3] == 0));
        Ok(())
    }
}
