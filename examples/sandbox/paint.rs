//! Deterministic drawing primitives for the synthetic scenery and taskbar.
use image::{Rgb, RgbImage};

pub const W: u32 = 1280;
pub const H: u32 = 800;
pub type Color = [f32; 3];

pub fn rgb(hex: u32) -> Color {
    [16, 8, 0].map(|shift| ((hex >> shift) & 255) as f32)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub fn rand(x: u32, y: u32) -> f32 {
    let n = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b);
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    let n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

pub fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor() as i32 as u32, y.floor() as i32 as u32);
    let (u, v) = (smooth(x - x.floor()), smooth(y - y.floor()));
    let row = |k| rand(i, k) * (1. - u) + rand(i.wrapping_add(1), k) * u;
    row(j) * (1. - v) + row(j.wrapping_add(1)) * v
}

pub fn fractal(mut x: f32, mut y: f32) -> f32 {
    let mut sum = 0.;
    let mut scale = 0.5;
    for _ in 0..6 {
        sum += (noise(x, y) - 0.5) * scale;
        x = x * 2.07 + 4.;
        y = y * 2.03 + 1.;
        scale *= 0.52;
    }
    sum
}

pub fn canvas(shade: impl Fn(f32, f32) -> Color) -> RgbImage {
    RgbImage::from_fn(W, H, |x, y| {
        let d = (rand(x, y) - 0.5) * 0.65;
        Rgb(shade(x as f32, y as f32).map(|v| (v + 0.5 + d) as u8))
    })
}

pub fn sample(img: &RgbImage, x: u32, y: u32) -> Color {
    img.get_pixel(x, y).0.map(f32::from)
}

pub fn dot(img: &mut RgbImage, x: i32, y: i32, c: Color, a: f32) {
    if let Some(p) = img.get_pixel_mut_checked(x as u32, y as u32) {
        let value = mix(p.0.map(f32::from), c, a);
        *p = Rgb(value.map(|v| (v + 0.5) as u8));
    }
}

/// Shade a signed-distance contour with a one-pixel antialiasing ramp.
pub fn shape(
    img: &mut RgbImage,
    center: (f32, f32),
    radius: f32,
    color: Color,
    distance: impl Fn(f32, f32) -> f32,
) {
    let (cx, cy) = center;
    let r = radius.ceil() as i32 + 1;
    for y in cy as i32 - r..=cy as i32 + r {
        for x in cx as i32 - r..=cx as i32 + r {
            let d = distance(x as f32 - cx, y as f32 - cy);
            if d < 0.5 {
                dot(img, x, y, color, 0.5 - d);
            }
        }
    }
}

pub fn stroke(img: &mut RgbImage, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    shape(img, a, length.sqrt() + width, c, |x, y| {
        let t = ((x * dx + y * dy) / length.max(0.001)).clamp(0., 1.);
        (x - dx * t).hypot(y - dy * t) - width / 2.
    });
}

pub fn stars(img: &mut RgbImage, count: u32, ceiling: u32) {
    for i in 0..count {
        let x = (rand(i, 31) * W as f32) as i32;
        let y = (rand(i, 32) * ceiling as f32) as i32;
        let a = rand(i, 33).powi(3) * 0.78 + 0.08;
        for v in -3..=3 {
            for u in -3..=3 {
                let d = (u * u + v * v) as f32;
                let glow = if i % 47 == 0 { 0.95 / (1. + d) } else { 0. };
                dot(
                    img,
                    x + u,
                    y + v,
                    rgb(0xfff8ed),
                    a * ((-1.8 * d).exp() + glow),
                );
            }
        }
    }
}

pub fn birds(img: &mut RgbImage, cx: f32, cy: f32, color: Color) {
    for (i, (dx, dy, scale)) in [
        (0., 0., 1.),
        (38., -21., 0.64),
        (-41., -10., 0.72),
        (72., -16., 0.39),
        (-63., 4., 0.45),
    ]
    .into_iter()
    .enumerate()
    {
        let (x, y) = (cx + dx, cy + dy);
        let tilt = rand(i as u32, 8) * 0.8 - 0.4;
        for k in [-1., 1.] {
            let p = (x + 5. * k * scale, y - (4. + k * tilt * 5.) * scale);
            stroke(img, (x, y), p, 2. * scale, color);
            stroke(
                img,
                p,
                (x + 12. * k * scale, p.1 - 0.6 * scale),
                1.25 * scale,
                color,
            );
        }
    }
}
