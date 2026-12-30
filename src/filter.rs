use crate::model::{FilterState, WallpaperEntry};

pub fn results(entries: &[WallpaperEntry], filter: &FilterState) -> Vec<usize> {
    let query = filter.query.trim().to_lowercase();
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.color_mask.matches(filter.color)
                && (query.is_empty()
                    || e.tags.to_lowercase().contains(&query)
                    || e.path
                        .file_name()
                        .is_some_and(|s| s.to_string_lossy().to_lowercase().contains(&query)))
        })
        .map(|(i, _)| i)
        .collect()
}
pub fn index(pos: i64, count: usize, wrap: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if wrap && count >= 3 {
        Some(pos.rem_euclid(count as i64) as usize)
    } else {
        Some(pos.clamp(0, count as i64 - 1) as usize)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub fn crop_rect(sw: f64, sh: f64, dw: f64, dh: f64) -> Option<Crop> {
    if ![sw, sh, dw, dh].iter().all(|v| v.is_finite() && *v > 0.) {
        return None;
    }
    let scale = (dw / sw).max(dh / sh);
    let w = sw.min(dw / scale);
    let h = sh.min(dh / scale);
    Some(Crop {
        x: (sw - w) / 2.,
        y: (sh - h) / 2.,
        w,
        h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ColorBucket::*, ColorMask};
    #[test]
    fn navigation() {
        assert_eq!(index(0, 0, true), None);
        assert_eq!(index(-1, 1, true), Some(0));
        assert_eq!(index(2, 2, true), Some(1));
        assert_eq!(index(-5, 3, true), Some(1));
        assert_eq!(index(4, 3, false), Some(2));
    }
    #[test]
    fn search_and_color() {
        let e = [WallpaperEntry {
            path: "ÅLand.Jpg".into(),
            tags: "Anime/Sky".into(),
            color_mask: ColorMask(2),
            ..Default::default()
        }];
        for (q, c, matches) in [
            ("ålan", Red, true),
            ("ANIME", All, true),
            ("sky", Blue, false),
            ("sun", Red, false),
        ] {
            assert_eq!(
                !results(
                    &e,
                    &FilterState {
                        query: q.into(),
                        color: c
                    }
                )
                .is_empty(),
                matches
            );
        }
    }
    #[test]
    fn crop_parity() {
        assert_eq!(
            crop_rect(3840., 2160., 1920., 1200.),
            Some(Crop {
                x: 192.,
                y: 0.,
                w: 3456.,
                h: 2160.
            })
        );
        assert_eq!(
            crop_rect(100., 200., 200., 100.),
            Some(Crop {
                x: 0.,
                y: 75.,
                w: 100.,
                h: 50.
            })
        );
        assert_eq!(crop_rect(0., 1., 1., 1.), None);
    }
}
