use crate::win32::{window::SurfaceKind, Monitor, OwnedHwnd};
use anyhow::{anyhow, ensure, Result};
use windows::{
    core::Interface,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
};

pub struct Gpu {
    pub dc: ID2D1DeviceContext,
    pub factory: ID2D1Factory1,
    pub text: IDWriteFactory,
    output: Option<Presentation>,
    trim: Option<IDXGIDevice3>,
}
struct Presentation {
    target: IDCompositionTarget,
    composition: IDCompositionDesktopDevice,
    chain: IDXGISwapChain1,
}
pub(super) fn properties(bitmap_options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: bitmap_options,
        ..Default::default()
    }
}
fn device(kind: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut device = None;
    // SAFETY: default adapter, no software module or optional feature buffers, writable device slot.
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    device.ok_or_else(|| anyhow!("D3D11 device missing"))
}
impl Gpu {
    pub(super) fn device_context() -> Result<(Self, ID3D11Device)> {
        let d3d = device(D3D_DRIVER_TYPE_HARDWARE).or_else(|e| {
            crate::log::record(format!("Using WARP: {e}"));
            device(D3D_DRIVER_TYPE_WARP)
        })?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        // SAFETY: the context is created and used on the device's owning thread.
        unsafe {
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let text = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok((
                Self {
                    dc,
                    factory,
                    text,
                    output: None,
                    trim: dxgi.cast().ok(),
                },
                d3d,
            ))
        }
    }

    pub(super) fn create(window: &OwnedHwnd, m: Monitor, kind: SurfaceKind) -> Result<Self> {
        // Retain a full-monitor hit target, but allocate pixels only for the visible strip.
        let h = m.height as f32;
        let (top, bottom) = if matches!(kind, SurfaceKind::Transition(_)) {
            (0, m.height)
        } else {
            (
                ((h * 0.2994 - 68. * m.scale).floor().max(0.)) as u32,
                ((h * 0.7006 + 38. * m.scale).ceil() as u32).min(m.height),
            )
        };
        let (mut gpu, d3d) = Self::device_context()?;
        let dc = &gpu.dc;
        let dxgi: IDXGIDevice = d3d.cast()?;
        // SAFETY: all interfaces use the same adapter and UI thread. Descriptors and HWND remain live
        // through binding; the committed target holds the visual and the context holds its bitmap.
        unsafe {
            let parent: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let d2d = dc.GetDevice()?;
            let composition: IDCompositionDesktopDevice = DCompositionCreateDevice2(&d2d)?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: m.width,
                Height: bottom - top,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let chain = parent.CreateSwapChainForComposition(&d3d, &desc, None)?;
            let target = composition.CreateTargetForHwnd(window.0, true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            visual.SetOffsetY2(top as f32)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            let surface: IDXGISurface = chain.GetBuffer(0)?;
            let props = properties(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
            let bitmap = dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            dc.SetTarget(&bitmap);
            dc.SetTransform(&windows_numerics::Matrix3x2::translation(0., -(top as f32)));
            gpu.output = Some(Presentation {
                target,
                composition,
                chain,
            });
            Ok(gpu)
        }
    }
    fn release_caches(&self) {
        // SAFETY: called between frames on the device owner thread. Only unused caches are discarded.
        unsafe {
            if let Ok(d2d) = self.dc.GetDevice() {
                d2d.ClearResources(0);
            }
            if let Some(device) = &self.trim {
                device.Trim();
            }
        }
    }
    pub fn bitmap(&self, width: u32, height: u32, bytes: &[u8]) -> Result<ID2D1Bitmap1> {
        ensure!(
            width > 0
                && height > 0
                && width <= u32::MAX / 4
                && u64::from(width) * u64::from(height) == (bytes.len() / 4) as u64,
            "BGRA size mismatch"
        );
        // SAFETY: the buffer contains a full set of tightly packed rows and is copied synchronously.
        unsafe {
            Ok(self.dc.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(bytes.as_ptr().cast()),
                width * 4,
                &properties(D2D1_BITMAP_OPTIONS_NONE),
            )?)
        }
    }
    fn draw(&self, sync: u32, paint: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        self.render(paint)?;
        self.present(sync)
    }
    pub(super) fn render(&self, paint: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        // SAFETY: the target is bound on this thread. EndDraw balances BeginDraw even on paint error.
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            let result = paint(self);
            self.dc.EndDraw(None, None)?;
            result
        }
    }
    pub(super) fn present(&self, sync: u32) -> Result<()> {
        let output = self
            .output
            .as_ref()
            .ok_or_else(|| anyhow!("Missing swap chain"))?;
        // SAFETY: the owning thread has completed EndDraw on this swap chain's target.
        unsafe {
            output.chain.Present(sync, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: unbind before releasing the graph. The HWND is destroyed after these COM fields.
        unsafe {
            self.dc.SetTarget(None);
            self.release_caches();
            if let Some(output) = &self.output {
                let _ = output.target.SetRoot(None);
                let _ = output.composition.Commit();
            }
        }
    }
}
fn lost(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<windows::core::Error>()
        .is_some_and(|e| {
            matches!(
                e.code(),
                DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | D2DERR_RECREATE_TARGET
            )
        })
}
/// No device or swap chain is held by the tray. Drop order is significant.
pub struct Surface {
    gpu: Option<Gpu>,
    pub window: OwnedHwnd,
    pub monitor: Monitor,
    kind: SurfaceKind,
    shown: bool,
}
impl Surface {
    pub fn new(monitor: Monitor, kind: SurfaceKind) -> Result<Self> {
        let window = OwnedHwnd::surface(monitor, kind)?;
        let gpu = Some(Gpu::create(&window, monitor, kind)?);
        Ok(Self {
            gpu,
            window,
            monitor,
            kind,
            shown: false,
        })
    }
    pub fn release_caches(&self) {
        if let Some(g) = &self.gpu {
            g.release_caches();
        }
    }
    pub fn draw(&mut self, mut paint: impl FnMut(&Gpu, bool) -> Result<()>) -> Result<()> {
        let sync = u32::from(self.shown);
        let gpu = self
            .gpu
            .as_ref()
            .ok_or_else(|| anyhow!("Device unavailable"))?;
        if let Err(e) = gpu.draw(sync, |gpu| paint(gpu, false)) {
            if !lost(&e) {
                return Err(e);
            }
            crate::log::record(format!("Recreating graphics device: {e}"));
            self.gpu = None;
            let gpu = Gpu::create(&self.window, self.monitor, self.kind)?;
            gpu.draw(sync, |g| paint(g, true))?;
            self.gpu = Some(gpu);
        }
        if !self.shown {
            self.window.show(self.monitor, self.kind)?;
            self.shown = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_composition_smoke() -> Result<()> {
        use crate::win32::{self, files::Apartment};
        let _com = Apartment::enter(windows::Win32::System::Com::COINIT_APARTMENTTHREADED)?;
        let _host = win32::window::host()?;
        let mut m = win32::active_monitor()?;
        m.width = 64;
        m.height = 64;
        for kind in [
            SurfaceKind::Picker,
            SurfaceKind::Transition(win32::Placement::AboveDesktop),
            SurfaceKind::Transition(win32::Placement::TopmostBelowShell),
        ] {
            let window = OwnedHwnd::surface(m, kind)?;
            let gpu = Gpu::create(&window, m, kind)?;
            gpu.draw(0, |g| {
                use crate::{
                    model::*,
                    render::{carousel, pill::Pill, Frame},
                };
                let mut cache = carousel::Cache::default();
                let entries = vec![WallpaperEntry::default(); 7];
                let cards = carousel::layout(m, &Default::default(), &[0, 1, 2, 3, 4, 5, 6], 3.);
                cache.upload(
                    g,
                    String::new(),
                    &Frame {
                        w: 1,
                        h: 1,
                        bytes: vec![255; 4],
                    },
                )?;
                cache.draw(g, &cards, &entries, m.scale)?;
                use crate::model::TransitionKind::*;
                let bitmap = g.bitmap(64, 64, &[255; 64 * 64 * 4])?;
                for kind in [CircleWipe, Fade, WipeLeft, WipeRight, TransitionKind::None] {
                    let c = crate::config::Wallpaper {
                        transition: kind,
                        ..Default::default()
                    };
                    for t in [0.1, 0.65, 1.] {
                        crate::render::transition::paint(g, &bitmap, &c, (32., 32.), t, 1.)?;
                    }
                }
                Pill::new(m, true).draw(g, &FilterState::default(), true, true, 0, 7)?;
                Ok(())
            })?;
        }
        m.width = 1920;
        m.height = 1200;
        m.scale = 1.25;
        let window = OwnedHwnd::surface(m, SurfaceKind::Picker)?;
        let gpu = Gpu::create(&window, m, SurfaceKind::Picker)?;
        crate::render::readback::check(&gpu, m)?;
        Ok(())
    }
}
