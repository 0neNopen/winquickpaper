use crate::filter::Crop;
use anyhow::{anyhow, ensure, Result};
use fast_image_resize::{
    images::{Image, ImageRef},
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use image::{
    codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits,
    RgbImage,
};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

pub fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub fn supported(p: &Path) -> bool {
    matches!(
        ext(p).as_str(),
        "jpg" | "jpeg" | "jfif" | "png" | "webp" | "bmp" | "avif"
    )
}
pub fn bytes(f: &File) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    ensure!(f.metadata()?.len() <= 128 << 20, "Image exceeds 128 MiB");
    f.take((128 << 20) + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() <= 128 << 20, "Image exceeds 128 MiB");
    Ok(buf)
}
pub fn decode(data: &[u8], path: &Path) -> Result<DynamicImage> {
    if ext(path) == "avif" {
        return crate::win32::files::avif(data);
    }
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    ensure!(
        w > 0
            && h > 0
            && u64::from(w) * u64::from(h) <= 50_000_000
            && decoder.total_bytes() <= 256 << 20,
        "Unsupported image size"
    );
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder)?;
    if let Some(rot) = orientation {
        image.apply_orientation(rot)
    }
    Ok(image)
}
pub fn read(path: &Path) -> Result<DynamicImage> {
    decode(&bytes(&File::open(path)?)?, path)
}
pub fn resize(rgb: &RgbImage, w: u32, h: u32, crop: Option<Crop>) -> Result<RgbImage> {
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
        "Invalid target size"
    );
    let src = ImageRef::new(rgb.width(), rgb.height(), rgb, PixelType::U8x3)?;
    let mut out = Image::new(w, h, PixelType::U8x3);
    let mut opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom));
    if let Some(c) = crop {
        opts = opts.crop(c.x, c.y, c.w, c.h)
    }
    Resizer::new().resize(&src, &mut out, &opts)?;
    RgbImage::from_raw(w, h, out.into_vec()).ok_or_else(|| anyhow!("RGB resize"))
}
pub fn jpeg(rgb: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, quality).encode_image(rgb)?;
    Ok(data)
}
pub fn png(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}
