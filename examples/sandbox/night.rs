//! Night skies, auroral curtains and a neon waterfront.
use super::paint::*;
use image::RgbImage;

fn lake(img: &mut RgbImage, horizon: u32, dark: Color) {
    for y in horizon..H {
        let v = (y - horizon) as f32;
        for x in 0..W {
            let u = x as f32;
            let wave = fractal(u / (19. + v * 0.14), v * 0.43);
            let sx = (u + wave * 44.).clamp(0., W as f32 - 1.);
            let sy = horizon as f32 - v * 1.21 + wave * (18. + v * 0.54);
            let source = sample(img, sx as u32, (sy as u32).min(horizon - 1));
            let c = mix(source, dark, 0.17 + 0.44 * v / 300. + wave * 0.55);
            dot(img, x as i32, y as i32, c, 1.);
        }
    }
}

pub fn aurora(violet: bool) -> RgbImage {
    let (sky, low, light) = if violet {
        (0x230e4d, 0xa96acc, 0xffabea)
    } else {
        (0x031b29, 0x057860, 0x58ff96)
    };
    let mut img = canvas(|x, y| {
        let mut c = mix(rgb(sky), rgb(low), (y / 562.).powi(2));
        let fold = (x / 159. + 0.28 * (x / 31.).sin()).sin();
        for i in [0., 1.] {
            let u = x - y * 0.17;
            let arc = 282.
                + i * 86.
                + 93. * (u / 219. + i).sin()
                + fold * 53.
                + fractal(u / 160., i + 4.) * 52.;
            let height = arc - y;
            let beam = 0.83 + 0.23 * fractal(u / 17., 4.) + 0.24 * fractal(u / 64., 2.);
            let glow = (-height.abs() / 96.).exp() * smooth((height + 29.) / 61.);
            c = mix(c, rgb(light), glow * beam);
        }
        c
    });
    stars(&mut img, 1410, 455);
    for x in 0..W {
        let u = x as f32;
        let peak = 477. - (u - 634.).abs() * 0.19 + fractal(u / 175., 36.) * 148.;
        for y in peak as u32..548 {
            let c = mix(
                rgb(0x050e24),
                rgb(low),
                0.13 + fractal(u / 119., y as f32 / 128.) * 0.37,
            );
            dot(&mut img, x as i32, y as i32, c, y as f32 - peak + 0.95);
        }
    }
    lake(&mut img, 548, rgb(sky));
    img
}

pub fn eclipse() -> RgbImage {
    let mut img = canvas(|x, y| {
        let nebula = fractal(x / 417., (y + x * 0.45) / 170.);
        let d = (x - 655.).hypot(y - 362.) - 218.;
        let sky = mix(rgb(0x160937), rgb(0x823acb), 0.51 + nebula);
        let aura = mix(sky, rgb(0xf386ff), (-d.abs() / 88.).exp() * (0.9 + nebula));
        mix(aura, rgb(0xffebfa), (-d.abs() / 9.).exp())
    });
    stars(&mut img, 1850, H);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let u = x as f32 - 655.;
        let v = y as f32 - 362.;
        let d = 218. - u.hypot(v);
        let shine = ((u + v) / 290. + 0.25).clamp(0., 1.);
        let surface = mix(rgb(0x170b36), rgb(0xba54ff), shine * (-d.abs() / 39.).exp());
        let ring = mix(surface, rgb(0xffebfb), (-d.abs() / 2.7).exp());
        let mut c = mix(p.0.map(f32::from), ring, d + 0.7);
        let orbit = (u + v * 0.23).hypot((v - u * 0.23) * 8.);
        if v > u * 0.23 || d < 0. {
            let dust = (-((orbit - 397.) / 49.).powi(2)).exp();
            c = mix(
                c,
                rgb(0xffccfd),
                dust * (0.38 + 0.22 * (orbit * 0.35).sin()) + (2. - (orbit - 441.).abs()).max(0.),
            );
        }
        *p = image::Rgb(c.map(|a| a as u8));
    }
    img
}

#[derive(Clone, Copy)]
pub enum City {
    Sunset,
    Rose,
    Midnight,
}

pub fn city(city: City) -> RgbImage {
    let (zenith, sky, haze, base, neon, disc) = match city {
        City::Sunset => (0x150f49, 0x8943bd, 0xff7869, 0x170f3e, 0x27eeff, 0xffdf81),
        City::Rose => (0x531047, 0xe84590, 0xffb577, 0x430c36, 0xff95ae, 0xffedd8),
        City::Midnight => (0x080b3c, 0x1459aa, 0x77ddfb, 0x070e32, 0x17e0ff, 0xafedff),
    };
    let (sx, sy, radius) = match city {
        City::Sunset => (648., 317., 159.),
        City::Rose => (579., 350., 205.),
        City::Midnight => (734., 196., 74.),
    };
    let mut img = canvas(|x, y| {
        let d = (x - sx).hypot(y - sy);
        let cloud = fractal(x / 428., y / 38.);
        let t = y / 492. + cloud * 0.092;
        let c = mix(rgb(zenith), rgb(sky), t * 1.49);
        let c = mix(c, rgb(haze), smooth((t - 0.49) * 1.92));
        let glow = mix(c, rgb(0xff7290), 0.48 * (-(d - radius).abs() / 116.).exp());
        let sun = mix(rgb(disc), rgb(haze), (y - sy + radius) / (radius * 1.9));
        let mask = if matches!(city, City::Sunset) && y > sy {
            smooth((y - sy) % 19. - (y - sy) / 15.)
        } else {
            1.
        };
        mix(glow, sun, mask * (radius + 0.5 - d).clamp(0., 1.))
    });
    stars(&mut img, 333, 137);

    // Recede from a detailed foreground to a hazy, low skyline around the sun.
    for layer in 0..4 {
        let mut left = -10;
        let k = layer as f32;
        while left < W as i32 {
            let seed = (left + 11) as u32 + layer * 7919 + city as u32 * 329;
            let w = (10. + k * 4. + rand(seed, 2) * (19. + 7. * k)) as i32;
            let edge = ((left as f32 - sx) / 593.).abs().min(1.);
            let height = (62. + rand(seed, 43) * (83. + edge * 261.) + edge * 86. - 19. * k) as i32;
            let roof = 545 - height;
            let body = mix(
                rgb(base),
                rgb(sky),
                0.72 - k * 0.245 + rand(seed, 55) * 0.09,
            );
            let light = if rand(seed, 6) > 0.5 {
                rgb(neon)
            } else {
                rgb(0xff659c)
            };
            let spire = if rand(seed, 3) < 0.42 { height / 4 } else { 0 };
            for y in roof - spire..545 {
                if y < roof {
                    dot(&mut img, left + w / 2, y, body, 1.);
                    if y == roof - spire {
                        dot(&mut img, left + w / 2, y, light, 1.);
                    }
                    continue;
                }
                for x in 0..w {
                    let side = x < w / 4;
                    let a = if side { 0.17 } else { 0. };
                    let mut c = mix(body, rgb(haze), a * (1. - k / 5.));
                    let row = y - roof;
                    if layer > 0 && row > 4 && row % 6 < 2 && x > 2 && x < w - 3 && x % 5 <= 1 {
                        let on = rand((left + x + 10) as u32 / 5, (y / 6) as u32);
                        if on > 0.72 {
                            c = mix(c, light, (on - 0.71) * 2.5);
                        }
                    }
                    if layer >= 2
                        && ((x == 2 && row < height / 2 && seed % 3 == 1)
                            || (row < 2 && seed % 4 == 2))
                    {
                        c = light;
                    }
                    dot(&mut img, left + x, y, c, 1.);
                }
            }
            left += w - 1;
        }
    }
    lake(&mut img, 545, rgb(base));
    if matches!(city, City::Rose) {
        for y in 545..H {
            let z = (y - 544) as f32;
            for x in 0..W {
                let a = (((x as f32 - 640.) / z * 1.5).round() * z / 1.5 - (x as f32 - 640.)).abs();
                let b = ((1200. / z).round() - 1200. / z).abs() * z * z / 1200.;
                dot(
                    &mut img,
                    x as i32,
                    y as i32,
                    rgb(neon),
                    (1.4 - a.min(b)).clamp(0., 1.) * 0.54 * smooth(z / 99.),
                );
            }
        }
    }
    img
}
