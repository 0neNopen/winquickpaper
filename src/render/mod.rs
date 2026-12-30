pub mod carousel;
pub mod dcomp;
pub mod pill;
pub mod transition;

use image::RgbImage;

pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub bytes: Vec<u8>,
}
impl From<RgbImage> for Frame {
    fn from(img: RgbImage) -> Self {
        let (w, h) = img.dimensions();
        let mut bytes = Vec::with_capacity(img.len() / 3 * 4);
        for &[r, g, b] in img.as_raw().as_chunks::<3>().0 {
            bytes.extend_from_slice(&[b, g, r, 255]);
        }
        Self { w, h, bytes }
    }
}
impl Frame {
    pub fn upload(
        &self,
        gpu: &dcomp::Gpu,
    ) -> anyhow::Result<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1> {
        gpu.bitmap(self.w, self.h, &self.bytes)
    }
}

use std::mem::ManuallyDrop;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows_numerics::{Matrix3x2, Vector2};

fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}
fn brush(g: &dcomp::Gpu, rgb: u32, a: f32) -> anyhow::Result<ID2D1SolidColorBrush> {
    let color = D2D1_COLOR_F {
        r: ((rgb >> 16) & 255) as f32 / 255.,
        g: ((rgb >> 8) & 255) as f32 / 255.,
        b: (rgb & 255) as f32 / 255.,
        a,
    };
    // SAFETY: the device copies the color and uses default brush parameters.
    unsafe { Ok(g.dc.CreateSolidColorBrush(&color, None)?) }
}
fn layer(
    dc: &ID2D1DeviceContext,
    bounds: D2D_RECT_F,
    mask: Option<ID2D1Geometry>,
    opacity: Option<ID2D1Brush>,
    paint: impl FnOnce(),
) {
    let params = D2D1_LAYER_PARAMETERS1 {
        contentBounds: bounds,
        geometricMask: ManuallyDrop::new(mask),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: 1.,
        opacityBrush: ManuallyDrop::new(opacity),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    // SAFETY: same device, within BeginDraw, with mask and brush alive until the matching PopLayer.
    unsafe {
        dc.PushLayer(&params, None);
        paint();
        dc.PopLayer();
    }
    // windows-rs uses ManuallyDrop for interface members of ABI structs.
    drop(ManuallyDrop::into_inner(params.geometricMask));
    drop(ManuallyDrop::into_inner(params.opacityBrush));
}
pub mod fit;
mod offscreen;
#[cfg(test)]
mod readback;
