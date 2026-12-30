//! Layered, distant terrain. All coordinates are in the virtual monitor's pixels.
use super::paint::*;
use image::RgbImage;

// Grow uneven whorls of branches along a tapering trunk.
fn pine(img: &mut RgbImage, x: i32, base: i32, height: i32, c: Color, seed: u32) {
    let width = 0.09 + 0.11 * rand(seed, 37);
    for row in 0..height {
        let t = row as f32 / height as f32;
        let whorl = (t * 13. + rand(seed, 21)).fract();
        let envelope = width * row as f32 * (1. - smooth((t - 0.84) * 11.));
        let r = (0.47 + envelope * (0.45 + whorl * 0.55) * (0.56 + rand(seed, row as u32) * 0.66))
            as i32;
        for dx in -r..=r {
            let droop = dx.abs() as f32 * (0.24 + rand((x + dx) as u32, seed) * 0.41);
            dot(img, x + dx, base - height + row + droop as i32, c, 1.);
        }
    }
}

pub fn forest() -> RgbImage {
    let mut img = canvas(|x, y| {
        let distance = (x - 850.).hypot(y - 111.);
        let cloud = fractal(x / 410., y / 65.) + 0.32 * fractal(x / 95., y / 9.);
        let sky = mix(rgb(0x081a32), rgb(0x9bdee0), y / 460. + 0.1 * cloud);
        let haze = mix(sky, rgb(0xd4ffeb), 0.38 * (-distance / 175.).exp());
        let halo = mix(
            haze,
            rgb(0xcafffc),
            0.48 * (-(distance - 28.).abs() / 18.).exp(),
        );
        mix(halo, rgb(0xf5fff9), 28.5 - distance)
    });
    stars(&mut img, 420, 207);
    // Each ridge has a distinct noise phase and its own bank of valley fog.
    let colors = [
        0x629eb1, 0x3d8299, 0x246478, 0x154957, 0x103543, 0x092231, 0x061423,
    ];
    for (i, hex) in colors.into_iter().enumerate() {
        let k = i as f32;
        let c = rgb(hex);
        let ridge = |x: f32| {
            let u = x / 1280.;
            let slope = if i % 2 == 0 { u } else { 1. - u };
            let altitude = 130. * (slope - 0.5) + 62. * (u * 7. + k * 2.7).sin();
            295. + k * 74. + altitude + fractal(x / 240., 32. + k * 19.) * (165. - k * 17.)
        };
        for x in 0..W {
            let top = ridge(x as f32);
            for y in top.max(0.) as u32..H {
                let fog = if i < 5 {
                    let roll = fractal(x as f32 / 310., y as f32 / 60. + k * 7.);
                    smooth((y as f32 - top) / 155. + roll * 0.55) * 0.42
                } else {
                    0.
                };
                dot(
                    &mut img,
                    x as i32,
                    y as i32,
                    mix(c, rgb(0x80c8ce), fog),
                    y as f32 - top + 0.85,
                );
            }
        }
        if i >= 2 {
            let mut x = -20;
            let max_height = [0, 0, 12, 26, 51, 105, 208][i];
            while x < 1310 {
                let seed = (x + 50) as u32 + 1207 * i as u32;
                let h = (max_height as f32 * (0.19 + rand(seed, 71) * 0.84)) as i32;
                pine(&mut img, x, ridge(x as f32) as i32 + 3, h, c, seed);
                x += 1 + (rand(seed, 18) * h as f32 * 0.18) as i32;
            }
        }
    }
    img
}

pub fn peaks(mono: bool) -> RgbImage {
    let (sky, glow, rock, haze) = if mono {
        (0x555864, 0xf1eee6, 0x101119, 0xd7dbdf)
    } else {
        (0x0a1d5b, 0xffbf96, 0x071541, 0x77baff)
    };
    let mut img = canvas(|x, y| {
        let d = (x - 736.).hypot(y - 245.);
        let clouds = fractal(x / 305., y / 41.) * 0.16;
        let bg = mix(rgb(sky), rgb(haze), y / 470. + clouds);
        let light = mix(bg, rgb(glow), (-d / 214.).exp());
        mix(light, rgb(0xfff5da), 73. - d)
    });
    if !mono {
        stars(&mut img, 510, 182);
    }
    for i in 0..5 {
        let k = i as f32;
        let cx = [430., 822., 597., 34., 1140.][i];
        let height = [290., 329., 220., 425., 490.][i];
        let ridge =
            |x: f32| height + (x - cx).abs() * 0.84 + fractal(x / 148., k * 73.8 + 0.5) * 148.;
        for x in 0..W {
            let crest = ridge(x as f32);
            for y in crest as u32..H {
                let depth = y as f32 - crest;
                let u = x as f32 - depth * 0.38;
                let crags =
                    fractal(u / 70., y as f32 / 149. + k) + 0.44 * fractal(u / 18., y as f32 / 28.);
                let sun = smooth((x as f32 - cx) / 57. + crags * 3.);
                let snow = smooth((91. - depth + crags * 285.) / 28.) * (0.22 + sun * 0.78);
                let shadow = mix(
                    rgb(rock),
                    rgb(haze),
                    0.45 - 0.115 * k + 0.17 * sun + crags * 0.25,
                );
                let stone = mix(shadow, rgb(0xfff9ed), snow);
                let mist = smooth(depth / 281. + fractal(u / 207., y as f32 / 41.) * 0.64);
                let color = mix(stone, rgb(haze), mist * (0.9 - k * 0.19));
                dot(&mut img, x as i32, y as i32, color, depth + 0.8);
            }
        }
    }
    birds(&mut img, 491., 154., rgb(rock));
    img
}

pub fn dunes(red: bool) -> RgbImage {
    let (sky, light, sand, shade) = if red {
        (0x530c34, 0xff7851, 0xee3141, 0x34071d)
    } else {
        (0xbc421f, 0xffde95, 0xff8927, 0x552023)
    };
    let mut img = canvas(|x, y| {
        let d = (x - 609.).hypot(y - 303.);
        let air = mix(
            rgb(sky),
            rgb(light),
            y / 455. + 0.08 * fractal(x / 247., y / 28.),
        );
        let halo = mix(air, rgb(0xffca65), 0.58 * (-d / 237.).exp());
        mix(halo, rgb(0xfff4cb), 117.5 - d)
    });
    for k in 0..6 {
        let t = k as f32;
        for x in 0..W {
            let u = x as f32;
            let a = u / (106. + t * 36.) + t * 3.4 + if red { 0. } else { 1. };
            let top = 402. + t * 66. + a.sin() * (17. + t * 13.) + fractal(a, 11. + t) * 14.;
            for y in top as u32..H {
                let d = y as f32 - top;
                let face = smooth(0.48 + a.cos() * 1.4 - d / 155.);
                let rim = (-d / 15.).exp() * 0.22;
                let ripple = (u * 0.56 + d * 0.21 + 2. * a.sin()).sin() * 0.022;
                let base = mix(rgb(sand), rgb(light), 0.56 - 0.25 * t);
                let c = mix(
                    rgb(shade),
                    base,
                    1. - t * 0.148 - 0.48 * face + rim + ripple,
                );
                dot(&mut img, x as i32, y as i32, c, d + 0.7);
            }
        }
    }
    birds(&mut img, 758., 236., rgb(shade));
    img
}

pub fn golden() -> RgbImage {
    let mut img = canvas(|x, y| {
        let sky = mix(rgb(0xe4a420), rgb(0xfff3a1), y / 553.);
        let d = (x - 642.).hypot(y - 354.);
        let mut c = mix(sky, rgb(0xfffddd), 160. - d);
        for i in 0..6 {
            let k = i as f32;
            let top = 415.
                + k * 72.
                + fractal(x / 340., k * 15.) * 196.
                + (x / 216. + k * 2.).sin() * 77.;
            let layer = mix(rgb(0xffcd43), rgb(0x392129), 0.13 + k * 0.17);
            c = mix(c, layer, y - top + 0.5);
        }
        c
    });
    birds(&mut img, 629., 302., rgb(0x372334));
    img
}
