use super::{
    dcomp::{Gpu, Surface},
    layer, pt, rect, Frame,
};
use crate::{
    config::Wallpaper,
    model::{Origin, TransitionKind},
    spring::ease_out_cubic,
    win32::{window, Monitor, Placement},
};
use anyhow::Result;
use std::{
    hash::{BuildHasher, RandomState},
    time::Instant,
};
use windows::{
    core::Interface,
    Win32::{
        Graphics::Direct2D::{Common::*, *},
        UI::WindowsAndMessaging::{MSG, WM_TIMER},
    },
};

const CONFIRM_TIMER: usize = 2;
pub enum Step {
    Continue,
    Apply,
    Done,
}
enum Phase {
    Reveal(Instant),
    Wait,
    Retire(Instant),
}
pub struct Transition {
    phase: Phase,
    origin: (f32, f32),
    config: Wallpaper,
    bitmap: Option<ID2D1Bitmap1>,
    frame: Frame,
    surface: Surface,
}
impl Transition {
    pub fn new(frame: Frame, m: Monitor, config: &Wallpaper, placement: Placement) -> Result<Self> {
        let surface = Surface::new(m, window::SurfaceKind::Transition(placement))?;
        let (w, h) = (m.width as f32, m.height as f32);
        let origin = match config.transition_origin {
            Origin::Cursor => m.cursor,
            Origin::Center => (w / 2., h / 2.),
            Origin::Random => {
                let seed = RandomState::new().hash_one(m.width);
                (
                    (seed as u32) as f32 / u32::MAX as f32 * w,
                    ((seed >> 32) as u32) as f32 / u32::MAX as f32 * h,
                )
            }
        };
        let mut this = Self {
            phase: Phase::Reveal(Instant::now()),
            origin,
            config: config.clone(),
            bitmap: None,
            frame,
            surface,
        };
        this.draw(0., 1.)?;
        this.phase = Phase::Reveal(Instant::now());
        Ok(this)
    }
    pub fn animating(&self) -> bool {
        !matches!(self.phase, Phase::Wait)
    }
    fn draw(&mut self, t: f32, opacity: f32) -> Result<()> {
        let frame = &self.frame;
        self.surface.draw(|g, reset| {
            if reset {
                self.bitmap = None;
            }
            let bitmap = match &self.bitmap {
                Some(bitmap) => bitmap,
                None => self.bitmap.insert(frame.upload(g)?),
            };
            paint(g, bitmap, &self.config, self.origin, t, opacity)
        })
    }
    pub fn wait(&mut self) -> Result<()> {
        self.phase = Phase::Wait;
        self.surface.window.timer(CONFIRM_TIMER, 350)
    }
    pub fn advance(&mut self, msg: &MSG) -> Result<Step> {
        match self.phase {
            Phase::Reveal(start) if msg.message == window::FRAME => {
                let t = (start.elapsed().as_secs_f32() * 1000.
                    / self.config.transition_ms.max(1) as f32)
                    .min(1.);
                self.draw(
                    if t >= 1. {
                        1.
                    } else {
                        ease_out_cubic(t).min(0.999999)
                    },
                    1.,
                )?;
                if t >= 1. {
                    return Ok(Step::Apply);
                }
            }
            Phase::Wait
                if msg.message == window::CONFIRM
                    || (msg.message == WM_TIMER
                        && msg.wParam.0 == CONFIRM_TIMER
                        && self.surface.window.matches(msg)) =>
            {
                self.surface.window.cancel(CONFIRM_TIMER);
                self.phase = Phase::Retire(Instant::now());
            }
            Phase::Retire(start) if msg.message == window::FRAME => {
                let remaining = 1. - start.elapsed().as_secs_f32() / 0.120;
                if remaining <= 0. {
                    return Ok(Step::Done);
                }
                self.draw(1., remaining)?;
            }
            _ => {}
        }
        Ok(Step::Continue)
    }
}

fn stop(position: f32, a: f32) -> D2D1_GRADIENT_STOP {
    D2D1_GRADIENT_STOP {
        position,
        color: D2D1_COLOR_F {
            r: 1.,
            g: 1.,
            b: 1.,
            a,
        },
    }
}
fn gradient(
    g: &Gpu,
    kind: TransitionKind,
    origin: (f32, f32),
    size: (f32, f32),
    t: f32,
    feather: f32,
) -> Result<ID2D1Brush> {
    let (w, h) = size;
    let (x, y) = origin;
    let target: &ID2D1RenderTarget = &g.dc;
    // SAFETY: clamped, ordered alpha stops and non-degenerate endpoints. Brushes share the active target.
    unsafe {
        if kind == TransitionKind::CircleWipe {
            let far = x.max(w - x).hypot(y.max(h - y));
            let radius = (t * (far + feather)).max(0.001);
            let edge = (1. - feather / radius).clamp(0., 0.99999);
            let stops = target.CreateGradientStopCollection(
                &[stop(0., 1.), stop(edge, 1.), stop(1., 0.)],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let radial: ID2D1RadialGradientBrush = target.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: pt(x, y),
                    radiusX: radius,
                    radiusY: radius,
                    ..Default::default()
                },
                None,
                &stops,
            )?;
            Ok(radial.cast()?)
        } else {
            let stops = target.CreateGradientStopCollection(
                &[stop(0., 1.), stop(1., 0.)],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let front = t * (w + feather);
            let (a, b) = if kind == TransitionKind::WipeLeft {
                (w - front + feather, w - front)
            } else {
                (front - feather, front)
            };
            Ok(target
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: pt(a, 0.),
                        endPoint: pt(b, 0.),
                    },
                    None,
                    &stops,
                )?
                .cast()?)
        }
    }
}
/// Paint one transition frame on the active target. The caller supplies eased progress.
pub fn paint(
    g: &Gpu,
    bitmap: &ID2D1Bitmap1,
    c: &Wallpaper,
    origin: (f32, f32),
    t: f32,
    opacity: f32,
) -> Result<()> {
    if t <= 0. {
        return Ok(());
    }
    // SAFETY: bitmap belongs to this device with DPI fixed at 96, so size is in physical pixels.
    let size = unsafe { bitmap.GetSize() };
    let bounds = rect(0., 0., size.width, size.height);
    // SAFETY: drawing a same-device fully opaque BGRA bitmap into matching bounds inside BeginDraw.
    let image = |alpha| unsafe {
        g.dc.DrawBitmap(
            bitmap,
            Some(&bounds),
            alpha,
            D2D1_INTERPOLATION_MODE_LINEAR,
            None,
            None,
        )
    };
    if t >= 1. || c.transition == TransitionKind::None {
        image(opacity)
    } else if c.transition == TransitionKind::Fade {
        image(t)
    } else {
        let brush = gradient(
            g,
            c.transition,
            origin,
            (size.width, size.height),
            t,
            c.feather_px,
        )?;
        layer(&g.dc, bounds, None, Some(brush), || image(1.));
    }
    Ok(())
}
