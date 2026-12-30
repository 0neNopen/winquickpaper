use super::Frame;
use crate::{filter::crop_rect, model::WallpaperPosition, pixels, win32::Monitor};
use anyhow::{anyhow, ensure, Result};
use image::{DynamicImage, Rgb, RgbImage};

pub struct View {
    pub m: Monitor,
    pub position: WallpaperPosition,
    pub background: [u8; 3],
    pub desktop: (i32, i32, u32, u32),
}
impl View {
    pub fn frame(self, image: DynamicImage) -> Result<Frame> {
        let (w, h) = (self.m.width, self.m.height);
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
            "Monitor too large"
        );
        let rgb = if image.color().has_alpha() {
            let rgba = image.into_rgba8();
            RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let p = rgba.get_pixel(x, y);
                let a = p[3] as u32;
                Rgb(std::array::from_fn(|i| {
                    ((p[i] as u32 * a + self.background[i] as u32 * (255 - a) + 127) / 255) as u8
                }))
            })
        } else {
            image.into_rgb8()
        };
        let (sw, sh) = rgb.dimensions();
        let out = match self.position {
            WallpaperPosition::Fill | WallpaperPosition::Span => {
                let (left, top, vw, vh) = if self.position == WallpaperPosition::Span {
                    self.desktop
                } else {
                    (self.m.rect.left, self.m.rect.top, w, h)
                };
                let mut c = crop_rect(sw.into(), sh.into(), vw.into(), vh.into())
                    .ok_or_else(|| anyhow!("Invalid crop"))?;
                let dx = c.w / vw as f64;
                let dy = c.h / vh as f64;
                c.x += dx * f64::from(self.m.rect.left - left);
                c.y += dy * f64::from(self.m.rect.top - top);
                c.w = (dx * w as f64).min(sw as f64 - c.x);
                c.h = (dy * h as f64).min(sh as f64 - c.y);
                pixels::resize(&rgb, w, h, Some(c))?
            }
            WallpaperPosition::Stretch => pixels::resize(&rgb, w, h, None)?,
            WallpaperPosition::Fit | WallpaperPosition::Center => {
                let fit = if self.position == WallpaperPosition::Fit {
                    let s = (w as f64 / sw as f64).min(h as f64 / sh as f64);
                    pixels::resize(
                        &rgb,
                        ((sw as f64 * s).round() as u32).max(1),
                        ((sh as f64 * s).round() as u32).max(1),
                        None,
                    )?
                } else {
                    rgb
                };
                let mut out = RgbImage::from_pixel(w, h, Rgb(self.background));
                image::imageops::replace(
                    &mut out,
                    &fit,
                    (w as i64 - fit.width() as i64) / 2,
                    (h as i64 - fit.height() as i64) / 2,
                );
                out
            }
        };
        Ok(out.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn centered_strip() {
        let m = Monitor {
            width: 2,
            height: 2,
            rect: Default::default(),
            cursor: (0., 0.),
            scale: 1.,
        };
        let view = View {
            m,
            position: WallpaperPosition::Fill,
            background: [0; 3],
            desktop: (0, 0, 2, 2),
        };
        let src = RgbImage::from_fn(4, 2, |x, _| Rgb([x as u8, 0, 0]));
        let frame = view.frame(src.into()).unwrap();
        assert_eq!(&frame.bytes[..8], &[0, 0, 1, 255, 0, 0, 2, 255]);
    }
}
