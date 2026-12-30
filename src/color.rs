use crate::model::{
    ColorBucket::{self, *},
    ColorMask,
};

fn bucket([r, g, b]: [u8; 3]) -> (ColorBucket, f32) {
    let (r, g, b) = (r as f32, g as f32, b as f32);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let v = max / 255.;
    let s = d / max.max(1.);
    if s < 0.14 || v < 0.12 || (s < 0.2 && v > 0.88) {
        return (Monochrome, 0.55);
    }
    let hue = (60.
        * if r == max {
            (g - b) / d
        } else if g == max {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        })
    .rem_euclid(360.);
    (
        match hue {
            18.0..42.0 => Orange,
            42.0..68.0 => Yellow,
            68.0..160.0 => Green,
            160.0..200.0 => Cyan,
            200.0..255.0 => Blue,
            255.0..305.0 => Purple,
            305.0..345.0 => Pink,
            _ => Red,
        },
        0.5 + s * 0.5,
    )
}

pub fn dominant(rgb: &[u8]) -> (ColorMask, [u8; 3]) {
    let mut weights = [0f32; 10];
    let mut sums = [[0u64; 3]; 10];
    let mut counts = [0u64; 10];
    for pixel in rgb.as_chunks::<3>().0 {
        let (color, w) = bucket(*pixel);
        let i = color as usize;
        weights[i] += w;
        counts[i] += 1;
        for (dst, v) in sums[i].iter_mut().zip(pixel) {
            *dst += *v as u64;
        }
    }
    let mut order = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    order.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));
    let [a, b, ..] = order;
    if counts[a] == 0 {
        return (ColorMask(0), [0; 3]);
    }
    let mut mask = 1 << a;
    if weights[b] >= weights.iter().sum::<f32>() * 0.22 {
        mask |= 1 << b;
    }
    (ColorMask(mask), sums[a].map(|v| (v / counts[a]) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hues() {
        for (rgb, c) in [
            ([255, 0, 30], Red),
            ([255, 128, 0], Orange),
            ([255, 255, 0], Yellow),
            ([0, 255, 0], Green),
            ([0, 255, 255], Cyan),
            ([0, 0, 255], Blue),
            ([150, 0, 255], Purple),
            ([255, 0, 130], Pink),
            ([240, 231, 235], Monochrome),
            ([0, 0, 23], Monochrome),
        ] {
            let (m, avg) = dominant(&rgb.repeat(1024));
            assert_eq!(avg, rgb);
            assert!(m.matches(c));
        }
    }
    #[test]
    fn secondary_threshold() {
        for n in [21, 22, 44] {
            let data = [[255, 0, 0].repeat(100 - n), [0, 0, 255].repeat(n)].concat();
            assert_eq!(dominant(&data).0.matches(Blue), n >= 22);
        }
        let (m, avg) = dominant(
            &[
                [0, 0, 0].repeat(50),
                [0, 255, 0].repeat(40),
                [255, 0, 0].repeat(10),
            ]
            .concat(),
        );
        assert_eq!(avg, [0, 255, 0]);
        assert!(m.matches(Monochrome) && !m.matches(Red));
    }
}
