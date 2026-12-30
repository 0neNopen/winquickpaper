use super::{brush, dcomp::Gpu, layer, pt, rect, Frame};
use crate::{
    config::Ui,
    filter::{crop_rect, index},
    model::WallpaperEntry,
    spring::{self, Quad},
    win32::Monitor,
};
use anyhow::Result;
use std::collections::VecDeque;
use windows::{core::Interface, Win32::Graphics::Direct2D::*};

pub struct Card {
    pub slot: i64,
    pub entry: usize,
    pub quad: Quad,
    focus: f32,
    distance: f32,
}
pub fn layout(m: Monitor, ui: &Ui, selection: &[usize], pos: f32) -> Vec<Card> {
    let n = selection.len();
    let wrap = ui.wrap_around && n >= 3;
    let half = ui.visible_cards as i64 / 2;
    let (w, h) = (m.width as f32, m.height as f32);
    let base = w * 0.94 / ui.visible_cards.max(1) as f32;
    let pitch = base + 8. * m.scale;
    let mut cards = Vec::new();
    let center = pos.round() as i64;
    for slot in center - half..=center + half {
        if !wrap && !(0..n as i64).contains(&slot) {
            continue;
        }
        let Some(&entry) = index(slot, n, wrap).and_then(|i| selection.get(i)) else {
            continue;
        };
        let offset = slot as f32 - pos;
        let distance = offset.abs();
        let t = (1. - distance).clamp(0., 1.);
        let focus = t * t * (3. - 2. * t);
        let quad = spring::parallelogram(
            w / 2. + offset * pitch,
            h / 2.,
            base * (1. + 0.16 * focus),
            h * 0.34 * (1. + 0.18 * focus),
            ui.skew_deg,
        );
        cards.push(Card {
            slot,
            entry,
            quad,
            focus,
            distance,
        });
    }
    cards.sort_by(|a, b| b.distance.total_cmp(&a.distance));
    cards
}
pub fn hit(cards: &[Card], x: f32, y: f32) -> Option<i64> {
    cards
        .iter()
        .rev()
        .find(|c| spring::hit(&c.quad, x, y))
        .map(|c| c.slot)
}

const LIMIT: usize = 15;
struct Palette {
    black: ID2D1SolidColorBrush,
    white: ID2D1SolidColorBrush,
    glow: ID2D1SolidColorBrush,
    placeholder: ID2D1SolidColorBrush,
    round_join: ID2D1StrokeStyle,
}
impl Palette {
    fn new(g: &Gpu) -> Result<Self> {
        let props = D2D1_STROKE_STYLE_PROPERTIES1 {
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        // SAFETY: factory stays on the UI thread; default dash array is omitted.
        let round_join: ID2D1StrokeStyle =
            unsafe { g.factory.CreateStrokeStyle(&props, None)? }.into();
        Ok(Self {
            black: brush(g, 0, 1.)?,
            white: brush(g, 0xffffff, 1.)?,
            glow: brush(g, 0xe1f6ff, 1.)?,
            placeholder: brush(g, 0x202024, 0.86)?,
            round_join,
        })
    }
}
#[derive(Default)]
pub struct Cache {
    bitmaps: VecDeque<(String, ID2D1Bitmap1)>,
    palette: Option<Palette>,
}
impl Cache {
    pub fn has(&self, key: &str) -> bool {
        self.bitmaps.iter().any(|(k, _)| k == key)
    }
    pub fn upload(&mut self, g: &Gpu, key: String, pixels: &Frame) -> Result<()> {
        if self.has(&key) {
            return Ok(());
        }
        if self.bitmaps.len() >= LIMIT {
            self.bitmaps.pop_front();
        }
        self.bitmaps.push_back((key, pixels.upload(g)?));
        Ok(())
    }
    fn get(&mut self, key: &str) -> Option<&ID2D1Bitmap1> {
        let i = self.bitmaps.iter().position(|(k, _)| k == key)?;
        let item = self.bitmaps.remove(i)?;
        self.bitmaps.push_back(item);
        self.bitmaps.back().map(|(_, bitmap)| bitmap)
    }
    pub fn draw(
        &mut self,
        g: &Gpu,
        cards: &[Card],
        entries: &[WallpaperEntry],
        scale: f32,
    ) -> Result<()> {
        if self.palette.is_none() {
            self.palette = Some(Palette::new(g)?);
        }
        let Some(palette) = self.palette.take() else {
            return Ok(());
        };
        let result = (|| -> Result<()> {
            for card in cards {
                if let Some(e) = entries.get(card.entry) {
                    paint(g, &palette, card, self.get(&e.thumb), e.primary, scale)?;
                }
            }
            Ok(())
        })();
        self.palette = Some(palette);
        result
    }
}

fn geometry(g: &Gpu, q: Quad) -> Result<ID2D1PathGeometry> {
    let points = q.map(|(x, y)| pt(x, y));
    // SAFETY: this thread owns the factory. A single closed figure is finalized before drawing.
    unsafe {
        let path: ID2D1PathGeometry = g.factory.CreatePathGeometry()?.cast()?;
        let sink = path.Open()?;
        sink.BeginFigure(points[0], Common::D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&points[1..]);
        sink.EndFigure(Common::D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(path)
    }
}
fn paint(
    g: &Gpu,
    pal: &Palette,
    card: &Card,
    bitmap: Option<&ID2D1Bitmap1>,
    [r, bg, b]: [u8; 3],
    s: f32,
) -> Result<()> {
    let f = card.focus;
    let q = card.quad;
    let path = geometry(g, q)?;
    let bounds = rect(q[3].0, q[0].1, q[1].0, q[2].1);
    let dc = &g.dc;
    // SAFETY: paths, cached brushes, and bitmap are from the active device; all draws occur inside the frame.
    unsafe {
        if f > 0. {
            let shadow = geometry(g, q.map(|(x, y)| (x, y + 4. * s)))?;
            pal.black.SetOpacity(0.085 * f);
            for width in [24., 16., 9., 4.] {
                dc.DrawGeometry(&shadow, &pal.black, width * s, &pal.round_join);
            }
            pal.glow.SetOpacity(0.12 * f);
            dc.DrawGeometry(&path, &pal.glow, 5. * s, &pal.round_join);
        }
        if let Some(bitmap) = bitmap {
            let size = bitmap.GetSize();
            if let Some(c) = crop_rect(
                size.width.into(),
                size.height.into(),
                (bounds.right - bounds.left).into(),
                (bounds.bottom - bounds.top).into(),
            ) {
                let src = rect(
                    c.x as f32,
                    c.y as f32,
                    (c.x + c.w) as f32,
                    (c.y + c.h) as f32,
                );
                pal.black.SetOpacity(0.18 * (1. - f));
                layer(dc, bounds, Some(path.cast()?), None, || {
                    dc.DrawBitmap(
                        bitmap,
                        Some(&bounds),
                        1.,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        Some(&src),
                        None,
                    );
                    dc.FillRectangle(&bounds, &pal.black);
                });
            }
        } else {
            pal.placeholder.SetColor(&Common::D2D1_COLOR_F {
                r: r as f32 / 255.,
                g: bg as f32 / 255.,
                b: b as f32 / 255.,
                a: 0.86,
            });
            dc.FillGeometry(&path, &pal.placeholder, None);
        }
        pal.white.SetOpacity(0.14 + f * 0.78);
        dc.DrawGeometry(&path, &pal.white, s * (1. + 0.75 * f), None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_last_and_hit() {
        let m = Monitor {
            width: 1920,
            height: 1200,
            rect: Default::default(),
            cursor: (0., 0.),
            scale: 1.5,
        };
        for count in [0, 1, 2, 7, 50] {
            let cards = layout(m, &Ui::default(), &(0..count).collect::<Vec<_>>(), 0.);
            assert_eq!(cards.len(), count.min(7));
            assert_eq!(hit(&cards, 960., 600.), (count != 0).then_some(0));
            assert_eq!(cards.last().map(|c| c.slot), (count != 0).then_some(0));
        }
    }
}
