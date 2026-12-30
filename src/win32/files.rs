use anyhow::{anyhow, ensure, Result};
use image::{DynamicImage, RgbaImage};
use std::path::Path;
use windows::{
    core::HSTRING,
    Win32::{
        Graphics::Imaging::*, Storage::FileSystem::MoveFileW, System::Com::*,
        UI::Shell::SHCreateMemStream,
    },
};

pub fn move_new(src: &Path, dest: &Path) -> Result<()> {
    ensure!(
        !src.as_os_str().as_encoded_bytes().contains(&0)
            && !dest.as_os_str().as_encoded_bytes().contains(&0),
        "NUL in path"
    );
    // SAFETY: both UTF-16 paths are live for the call. MoveFile fails if dest exists.
    unsafe {
        MoveFileW(
            &HSTRING::from(src.as_os_str()),
            &HSTRING::from(dest.as_os_str()),
        )?;
    }
    Ok(())
}

pub struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Apartment {
    pub fn enter(model: COINIT) -> Result<Self> {
        // SAFETY: no reserved parameter, successful init is balanced on this thread.
        unsafe {
            CoInitializeEx(None, model).ok()?;
        }
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the guard is !Send and owns one successful CoInitializeEx.
        unsafe { CoUninitialize() }
    }
}

/// AVIF uses the installed Windows codec so no native codec is distributed.
pub fn avif(data: &[u8]) -> Result<DynamicImage> {
    let _com = Apartment::enter(COINIT_MULTITHREADED)?;
    ensure!(data.len() <= u32::MAX as usize, "AVIF too large");
    // SAFETY: COM is live, stream outlives decoder, and CopyPixels has checked stride and capacity.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(data)).ok_or_else(|| anyhow!("AVIF stream"))?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let pixels = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame)?;
        let (mut w, mut h) = (0, 0);
        pixels.GetSize(&mut w, &mut h)?;
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
            "AVIF dimensions"
        );
        let mut rgba = RgbaImage::new(w, h);
        pixels.CopyPixels(std::ptr::null(), w * 4, &mut rgba)?;
        Ok(DynamicImage::ImageRgba8(rgba))
    }
}
