//! A fictional 100% scale desktop. The picker and wipe are separate Direct2D passes.
use super::paint::*;
use image::{RgbImage, RgbaImage};

pub fn composite(img: &mut RgbImage, layer: &RgbaImage) {
    for (dst, src) in img.pixels_mut().zip(layer.pixels()) {
        let alpha = u32::from(src[3]);
        if alpha == 0 {
            continue;
        }
        for (c, v) in dst.0.iter_mut().zip(src.0) {
            *c = ((u32::from(v) * alpha + u32::from(*c) * (255 - alpha) + 127) / 255) as u8;
        }
    }
}

pub fn cursor(img: &mut RgbImage, center: (f32, f32)) {
    shape(img, center, 10., rgb(0x293146), |x, y| {
        (x.hypot(y) - 8.).abs() - 1.2
    });
    shape(img, center, 9., rgb(0xffffff), |x, y| {
        (x.hypot(y) - 8.).abs() - 0.75
    });
    shape(img, center, 3., rgb(0xffffff), |x, y| x.hypot(y) - 2.5);
}

fn clock(img: &mut RgbImage, y: f32, ink: Color) {
    // Rounded strokes for the fixed, fictional time 10:42.
    let mut line = |x, y1, x2, y2| stroke(img, (x, y + y1), (x2, y + y2), 1.25, ink);
    line(1220., -3., 1222., -5.);
    line(1222., -5., 1222., 5.);
    line(1235., -2., 1235., -1.5);
    line(1235., 3., 1235., 3.5);
    line(1243., -5., 1238., 2.);
    line(1238., 2., 1245., 2.);
    line(1243., -5., 1243., 5.);
    line(1253., -1., 1247.5, 5.);
    line(1247.5, 5., 1253., 5.);
    shape(img, (1229., y), 6., ink, |x, y| {
        (x.hypot((y.abs() - 2.).max(0.)) - 3.).abs() - 0.63
    });
    shape(img, (1250., y - 2.), 4., ink, |x, y| {
        (x.hypot(y) - 3.).abs().max(y - x * 0.3) - 0.65
    });
}

pub fn taskbar(img: &mut RgbImage) {
    for y in H - 44..H {
        for x in 0..W {
            let (bg, a) = if y == H - 44 {
                (0xc8dcff, 0.19)
            } else {
                (0x101421, 0.91)
            };
            dot(img, x as i32, y as i32, rgb(bg), a);
        }
    }
    let ink = rgb(0xe3e9f5);
    let y = 778.;
    // Rounded tile cluster, magnifier, folder, compass, terminal and equalizer.
    for dx in [-4.7, 4.7] {
        for dy in [-4.7, 4.7] {
            shape(img, (530. + dx, y + dy), 4., ink, |x, y| {
                (x.abs() - 2.).max(0.).hypot((y.abs() - 2.).max(0.)) - 1.65
            });
        }
    }
    shape(img, (572., y - 2.), 8., ink, |x, y| {
        (x.hypot(y) - 6.4).abs() - 1.
    });
    stroke(img, (577., y + 3.), (582., y + 8.), 2.2, ink);
    shape(img, (618., y + 1.), 11., ink, |x, y| {
        (x.abs() - 7.6).max(y.abs() - 4.8) - 1.8
    });
    stroke(img, (610., y - 7.), (616., y - 7.), 2., ink);
    shape(img, (662., y), 10., ink, |x, y| {
        (x.hypot(y) - 8.3).abs() - 0.95
    });
    shape(img, (662., y), 8., ink, |x, y| {
        (x + y).abs() * 0.72 + (x - y).abs() * 0.3 - 2.8
    });
    stroke(img, (659., 795.), (665., 795.), 2.4, rgb(0x89caff));
    stroke(img, (699., y - 6.), (705., y), 2., ink);
    stroke(img, (705., y), (699., y + 6.), 2., ink);
    stroke(img, (707., y + 6.), (714., y + 6.), 2., ink);
    for (offset, h) in [(-7., 2.), (-3.5, 6.), (0., 8.), (3.5, 4.5), (7., 2.)] {
        stroke(img, (750. + offset, y - h), (750. + offset, y + h), 2., ink);
    }
    stroke(img, (1134., 780.), (1139., 775.), 1.5, ink);
    stroke(img, (1139., 775.), (1144., 780.), 1.5, ink);
    for r in [1.2, 5.5, 10.] {
        shape(img, (1167., 783.), 11., ink, |x, y| {
            (x.hypot(y) - r).abs().max(y + x.abs() * 0.85) - 0.8
        });
    }
    shape(img, (1195., 778.), 10., ink, |x, y| {
        (x.abs() - 7.).max(y.abs() - 4.).abs() - 0.62
    });
    stroke(img, (1204., 777.), (1204., 779.), 1.3, ink);
    shape(img, (1194., 778.), 6., ink, |x, y| {
        (x.abs() - 4.5).max(y.abs() - 2.3)
    });
    clock(img, y, ink);
}
