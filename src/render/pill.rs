use super::{brush, dcomp::Gpu, pt, rect};
use crate::{
    model::{ColorBucket, FilterState, SWATCHES},
    win32::Monitor,
};
use anyhow::Result;
use windows::{
    core::w,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};

pub enum Hit {
    Search,
    Color(ColorBucket),
    Body,
}
struct Resources {
    bg: ID2D1SolidColorBrush,
    empty_bg: ID2D1SolidColorBrush,
    white: ID2D1SolidColorBrush,
    muted: ID2D1SolidColorBrush,
    line: ID2D1SolidColorBrush,
    focus: ID2D1SolidColorBrush,
    mono_dark: ID2D1SolidColorBrush,
    swatches: Vec<ID2D1SolidColorBrush>,
    search_fmt: IDWriteTextFormat,
    counter_fmt: IDWriteTextFormat,
    empty_fmt: IDWriteTextFormat,
}
impl Resources {
    fn new(g: &Gpu, s: f32) -> Result<Self> {
        let mut swatches = Vec::with_capacity(COLORS.len());
        for rgb in COLORS {
            swatches.push(brush(g, rgb, 1.)?);
        }
        Ok(Self {
            bg: brush(g, 0x121216, 0.86)?,
            empty_bg: brush(g, 0x121216, 0.85)?,
            white: brush(g, 0xffffff, 0.98)?,
            muted: brush(g, 0xffffff, 0.64)?,
            line: brush(g, 0xffffff, 0.16)?,
            focus: brush(g, 0xaaddff, 0.52)?,
            mono_dark: brush(g, 0x343438, 1.)?,
            swatches,
            search_fmt: format(g, s * 14., false)?,
            counter_fmt: format(g, 12. * s, true)?,
            empty_fmt: format(g, 14. * s, true)?,
        })
    }
}
pub struct Pill {
    left: f32,
    cy: f32,
    s: f32,
    width: f32,
    res: Option<Resources>,
}
const COLORS: [u32; 10] = [
    0xccccd2, 0xe5484d, 0xf76b15, 0xf5d90a, 0x30a46c, 0x12a594, 0x3b82f6, 0x8e4ec6, 0xe93d82,
    0xa1a1aa,
];
impl Pill {
    pub fn new(m: Monitor, counter: bool) -> Self {
        let width = if counter { 492. } else { 420. };
        let s = m
            .scale
            .min(m.width as f32 / (width + 16.))
            .min(m.height as f32 / 240.);
        Self {
            left: (m.width as f32 - width * s) / 2.,
            cy: m.height as f32 * (0.5 - 0.17 * 1.18) - 38. * s,
            s,
            width,
            res: None,
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let x = (x - self.left) / self.s;
        let y = (y - self.cy) / self.s;
        if !(0.0..=self.width).contains(&x)
            || y.abs() > 22.
            || (x - x.clamp(22., self.width - 22.)).hypot(y) > 22.
        {
            return None;
        }
        if x < 181. {
            return Some(Hit::Search);
        }
        for (i, c) in SWATCHES.iter().enumerate() {
            if (x - 202. - i as f32 * 22.).abs() <= 11. && y.abs() <= 15. {
                return Some(Hit::Color(*c));
            }
        }
        Some(Hit::Body)
    }
    pub fn reset(&mut self) {
        self.res = None;
    }
    pub fn draw(
        &mut self,
        g: &Gpu,
        state: &FilterState,
        search: bool,
        caret: bool,
        count: usize,
        total: usize,
    ) -> Result<()> {
        if self.res.is_none() {
            self.res = Some(Resources::new(g, self.s)?);
        }
        let Some(res) = self.res.as_ref() else {
            return Ok(());
        };
        let s = self.s;
        let x = |v: f32| self.left + s * v;
        let y = |v: f32| self.cy + s * v;
        let dc = &g.dc;
        let body = rounded(rect(x(0.), y(-22.), x(self.width), y(22.)), 22. * s);
        // SAFETY: stack geometry and cached device brushes/formats live for these non-retaining Direct2D calls.
        unsafe {
            dc.FillRoundedRectangle(&body, &res.bg);
            dc.DrawRoundedRectangle(&body, &res.line, s, None);
            if search {
                dc.DrawRoundedRectangle(
                    &rounded(rect(x(5.), y(-17.), x(176.), y(17.)), 17. * s),
                    &res.focus,
                    s,
                    None,
                );
            }
            dc.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt(x(22.), y(-1.5)),
                    radiusX: 5.5 * s,
                    radiusY: 5.5 * s,
                },
                &res.muted,
                1.6 * s,
                None,
            );
            dc.DrawLine(
                pt(x(26.), y(2.5)),
                pt(x(30.), y(6.5)),
                &res.muted,
                1.6 * s,
                None,
            );
            dc.DrawLine(
                pt(x(182.), y(-10.)),
                pt(x(182.), y(10.)),
                &res.line,
                s,
                None,
            );
            let empty = state.query.is_empty();
            let mut text = if empty && !search {
                "Search (/)"
            } else {
                &state.query
            };
            let mut width = measure(g, &res.search_fmt, text)?;
            while width > s * 126. && !text.is_empty() {
                text = &text[text.chars().next().map_or(0, char::len_utf8)..];
                width = measure(g, &res.search_fmt, text)?;
            }
            draw_text(
                g,
                text,
                &res.search_fmt,
                rect(x(39.), y(-17.), x(168.), y(17.)),
                if empty { &res.muted } else { &res.white },
            );
            if search && caret {
                let cx = x(40.) + width;
                dc.DrawLine(pt(cx, y(-8.)), pt(cx, y(8.)), &res.white, s, None);
            }
            for (i, swatch_brush) in res.swatches.iter().enumerate() {
                let cx = x(202. + 22. * i as f32);
                let active = i == state.color as usize;
                let r = if active { 8. * s } else { 7. * s };
                let block =
                    |r: f32| rounded(rect(cx - r, self.cy - r, cx + r, self.cy + r), r * 0.38);
                if i == 0 {
                    for j in 0..4 {
                        let (dx, dy) = (
                            cx + ((j % 2) as f32 - 0.5) * 7. * s,
                            self.cy + ((j / 2) as f32 - 0.5) * 7. * s,
                        );
                        dc.FillRoundedRectangle(
                            &rounded(
                                rect(dx - 2.8 * s, dy - 2.8 * s, dx + 2.8 * s, dy + 2.8 * s),
                                s,
                            ),
                            &res.muted,
                        );
                    }
                } else if i == 9 {
                    dc.FillRoundedRectangle(&block(r), &res.white);
                    dc.FillRoundedRectangle(
                        &rounded(rect(cx - r + s, self.cy - r + s, cx, self.cy + r - s), s),
                        &res.mono_dark,
                    );
                } else {
                    dc.FillRoundedRectangle(&block(r), swatch_brush);
                }
                if active {
                    dc.DrawRoundedRectangle(&block(r + 2. * s), &res.white, 1.5 * s, None);
                }
            }
            if self.width > 420. {
                draw_text(
                    g,
                    &format!("{count}/{total}"),
                    &res.counter_fmt,
                    rect(x(415.), y(-16.), x(484.), y(16.)),
                    &res.muted,
                );
            }
            if count == 0 {
                let center = x(self.width / 2.);
                let top = self.cy + 80. * s;
                let box_rect = rect(center - 181. * s, top, center + 181. * s, top + 44. * s);
                dc.FillRoundedRectangle(&rounded(box_rect, 12. * s), &res.empty_bg);
                draw_text(
                    g,
                    "No wallpapers match filter — press Esc to clear",
                    &res.empty_fmt,
                    box_rect,
                    &res.white,
                );
            }
        }
        Ok(())
    }
}
fn rounded(rect: D2D_RECT_F, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: r,
        radiusY: r,
    }
}
fn format(g: &Gpu, size: f32, center: bool) -> Result<IDWriteTextFormat> {
    // SAFETY: static UTF-16 names and the system font collection; format stays on the UI thread.
    unsafe {
        let fmt = g.text.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        if center {
            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        }
        Ok(fmt)
    }
}
fn measure(g: &Gpu, fmt: &IDWriteTextFormat, text: &str) -> Result<f32> {
    if text.is_empty() {
        return Ok(0.);
    }
    let mut metrics = DWRITE_TEXT_METRICS::default();
    // SAFETY: DirectWrite copies the bounded text and writes to a live metrics buffer.
    unsafe {
        g.text
            .CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), fmt, 65536., 1024.)?
            .GetMetrics(&mut metrics)?;
    }
    Ok(metrics.widthIncludingTrailingWhitespace)
}
fn draw_text(
    g: &Gpu,
    text: &str,
    fmt: &IDWriteTextFormat,
    area: D2D_RECT_F,
    color: &ID2D1SolidColorBrush,
) {
    // SAFETY: text slice, format, brush, and layout rectangle remain live until the call returns.
    unsafe {
        g.dc.DrawText(
            &text.encode_utf16().collect::<Vec<_>>(),
            fmt,
            &area,
            color,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}
