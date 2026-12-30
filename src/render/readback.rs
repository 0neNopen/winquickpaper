//! Pixel checks against an actual D2D target, before DXGI presents it.
use super::{carousel, dcomp::Gpu, pill::Pill, Frame};
use crate::{
    model::{FilterState, WallpaperEntry},
    win32::Monitor,
};
use anyhow::{ensure, Result};
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use windows::{core::Interface, Win32::Graphics::Direct2D::*};

pub(super) fn check(g: &Gpu, m: Monitor) -> Result<()> {
    let mut cache = carousel::Cache::default();
    let mut entries = vec![];
    let mut selection = vec![];
    for i in 0..7 {
        let mut rgb = RgbImage::from_fn(420, 240, |x, y| {
            if y == 149 || y == 150 {
                Rgb([255; 3])
            } else if y > 150 {
                Rgb([15, 23, 52])
            } else {
                Rgb([80 + i * 23, 145, 160 - i * 15 + x as u8 / 8])
            }
        });
        for y in 84..136 {
            for x in 158..263 {
                if (x - 158) / 15 <= i as u32 && (x - 158) % 15 < 9 {
                    rgb.put_pixel(x, y, Rgb([255; 3]));
                }
            }
        }
        let thumb = i.to_string();
        cache.upload(g, thumb.clone(), &Frame::from(rgb))?;
        entries.push(WallpaperEntry {
            thumb,
            ..Default::default()
        });
        selection.push(i as usize);
    }
    let cards = carousel::layout(m, &Default::default(), &selection, 3.);
    g.render(|gpu| {
        cache.draw(gpu, &cards, &entries, m.scale)?;
        Pill::new(m, true).draw(gpu, &FilterState::default(), false, false, 7, 7)
    })?;
    let image = read(g)?;
    if let Some(path) = std::env::var_os("WQP_TEST_FRAME") {
        image.save(path)?;
    }
    assert_eq!(image.get_pixel(0, 0)[3], 0);
    let line = |x| {
        (0..image.height())
            .filter(|&y| image.get_pixel(x, y)[0] > 245)
            .max_by_key(|&y| i32::from(image.get_pixel(x, y)[1]) - ((y as i32 - 380).abs() / 3))
    };
    let (a, b) = (line(875), line(1040));
    assert!(a.is_some_and(|y| y > 330 && y < 420));
    assert_eq!(a, b);
    Ok(())
}

#[test]
fn circle_wipe_after_initial_present() -> Result<()> {
    use crate::{
        config::Wallpaper,
        win32::{self, files::Apartment, window, OwnedHwnd, Placement},
    };
    use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

    let _com = Apartment::enter(COINIT_APARTMENTTHREADED)?;
    let _host = window::host()?;
    let mut m = win32::active_monitor()?;
    m.width = 320;
    m.height = 200;
    let kind = window::SurfaceKind::Transition(Placement::TopmostBelowShell);
    let window = OwnedHwnd::surface(m, kind)?;
    let gpu = Gpu::create(&window, m, kind)?;
    let pixels = vec![255; (m.width * m.height * 4) as usize];
    let bitmap = gpu.bitmap(m.width, m.height, &pixels)?;
    let c = Wallpaper::default();
    let paint = |t| gpu.render(|g| super::transition::paint(g, &bitmap, &c, (160., 100.), t, 1.));

    paint(0.)?;
    assert_eq!(read(&gpu)?.get_pixel(160, 100)[3], 0);
    gpu.present(0)?;

    paint(0.45)?;
    let image = read(&gpu)?;
    assert_eq!(image.get_pixel(160, 100)[3], 255);
    assert_eq!(image.get_pixel(0, 0)[3], 0);
    assert!((1..255).contains(&image.get_pixel(240, 100)[3]));
    gpu.present(1)
}

fn read(g: &Gpu) -> Result<RgbaImage> {
    // SAFETY: CPU-readable staging copy is mapped read-only. Pixel offsets use the returned row
    // pitch, and the mapped pointer is never retained past Unmap. Size is fixed by the test.
    unsafe {
        let src: ID2D1Bitmap1 = g.dc.GetTarget()?.cast()?;
        let size = src.GetPixelSize();
        let props = super::dcomp::properties(
            D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        );
        let copy = g.dc.CreateBitmap(size, None, 0, &props)?;
        copy.CopyFromBitmap(None, &src, None)?;
        let mapped = copy.Map(D2D1_MAP_OPTIONS_READ)?;
        ensure!(
            !mapped.bits.is_null() && mapped.pitch >= size.width * 4,
            "Invalid mapped image"
        );
        let image = RgbaImage::from_fn(size.width, size.height, |x, y| {
            let p = mapped.bits.add((y * mapped.pitch + x * 4) as usize);
            let a = *p.add(3);
            let channel = |n: u8| ((n as u32 * 255) / a.max(1) as u32).min(255) as u8;
            Rgba([channel(*p.add(2)), channel(*p.add(1)), channel(*p), a])
        });
        copy.Unmap()?;
        Ok(image)
    }
}
