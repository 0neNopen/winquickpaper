//! Rebuild the public gallery entirely from in-memory artwork and a synthetic monitor.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]

#[path = "sandbox/desktop.rs"]
mod desktop;
#[path = "sandbox/encode.rs"]
mod encode;
#[path = "sandbox/land.rs"]
mod land;
#[path = "sandbox/night.rs"]
mod night;
#[path = "sandbox/paint.rs"]
mod paint;

use anyhow::{ensure, Context, Result};
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ImageEncoder, RgbImage,
};
use paint::{H, W};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};
use windows::Win32::{Graphics::Direct2D::ID2D1Bitmap1, System::Com::COINIT_APARTMENTTHREADED};
use winquickpaper::{
    color,
    config::{Ui, Wallpaper},
    filter,
    model::{ColorBucket, FilterState, WallpaperEntry, SWATCHES},
    pixels,
    render::{carousel, dcomp::Gpu, pill::Pill, transition, Frame},
    spring::{ease_out_cubic, Spring},
    win32::{files::Apartment, Monitor},
};

const ORIGIN: (f32, f32) = (724., 440.);
const QUERY: &str = "cyber";
const FPS: u32 = 30;
const FRAMES: u32 = 9 * FPS;

struct Demo {
    entries: Vec<WallpaperEntry>,
    cache: carousel::Cache,
    pill: Pill,
    monitor: Monitor,
    old: RgbImage,
    new: RgbImage,
    old_bitmap: ID2D1Bitmap1,
    new_bitmap: ID2D1Bitmap1,
    gpu: Gpu,
}

impl Demo {
    fn new(root: &Path) -> Result<Self> {
        use night::City::*;
        let monitor = Monitor {
            width: W,
            height: H,
            scale: 1.,
            cursor: ORIGIN,
            rect: windows::Win32::Foundation::RECT {
                right: W as i32,
                bottom: H as i32,
                ..Default::default()
            },
        };
        let gpu = Gpu::offscreen(W, H)?;
        let mut cache = carousel::Cache::default();
        let mut entries = Vec::new();
        let old = land::forest();
        let new = night::city(Sunset);
        let mut add = |tags: &str, name: &str, img: &RgbImage| -> Result<()> {
            let thumb = format!("{name}.jpg");
            let small = pixels::resize(img, 420, 263, None)?;
            let (color_mask, primary) = color::dominant(&pixels::resize(&small, 32, 32, None)?);
            cache.upload(&gpu, thumb.clone(), &Frame::from(small))?;
            let colors: Vec<_> = SWATCHES[1..]
                .iter()
                .filter(|b| color_mask.matches(**b))
                .collect();
            println!("{name}: {colors:?}");
            entries.push(WallpaperEntry {
                path: root.join(tags).join(format!("{name}.png")),
                tags: tags.into(),
                width: W,
                height: H,
                color_mask,
                primary,
                thumb,
                ..WallpaperEntry::default()
            });
            Ok(())
        };
        add("Nature", "Mistwood", &old)?;
        add("Minimal", "Crimson", &land::dunes(true))?;
        add("Nature", "Borealis", &night::aurora(false))?;
        add("Cyberpunk", "Afterglow", &new)?;
        add("Minimal", "Solstice", &land::golden())?;
        add("Nature", "High Sierra", &land::peaks(false))?;
        add("Cyberpunk", "Rose Circuit", &night::city(Rose))?;
        add("Monochrome", "First Snow", &land::peaks(true))?;
        add("Space", "Occultation", &night::eclipse())?;
        add("Minimal", "Saffron", &land::dunes(false))?;
        add("Nature", "Wisteria", &night::aurora(true))?;
        add("Cyberpunk", "Tidal Light", &night::city(Midnight))?;
        for color in SWATCHES {
            ensure!(
                entries.iter().any(|e| e.color_mask.matches(color)),
                "Missing {color:?}"
            );
        }
        let matches = filter::results(&entries, &search_state(QUERY));
        ensure!(
            matches.first() == Some(&3),
            "The selected search result must be Afterglow"
        );
        ensure!(
            filter::results(&entries, &purple()).len() >= 2,
            "Need two purple images to scroll"
        );
        let old_bitmap = Frame::from(old.clone()).upload(&gpu)?;
        let new_bitmap = Frame::from(new.clone()).upload(&gpu)?;
        Ok(Self {
            entries,
            cache,
            pill: Pill::new(monitor, true),
            monitor,
            old,
            new,
            old_bitmap,
            new_bitmap,
            gpu,
        })
    }

    fn picker(
        &mut self,
        state: &FilterState,
        pos: f32,
        search: bool,
        caret: bool,
    ) -> Result<RgbImage> {
        let selection = filter::results(&self.entries, state);
        ensure!(!selection.is_empty(), "Empty demo selection");
        let cards = carousel::layout(self.monitor, &Ui::default(), &selection, pos);
        let layer = self.gpu.render_rgba(|g| {
            self.cache
                .draw(g, &cards, &self.entries, self.monitor.scale)?;
            self.pill
                .draw(g, state, search, caret, selection.len(), self.entries.len())
        })?;
        let mut img = self.old.clone();
        desktop::taskbar(&mut img);
        desktop::composite(&mut img, &layer);
        Ok(img)
    }

    fn wipe(&self, back: bool, t: f32) -> Result<RgbImage> {
        let (from, to, origin) = if back {
            (&self.new, &self.old_bitmap, (422., 338.))
        } else {
            (&self.old, &self.new_bitmap, ORIGIN)
        };
        let layer = self
            .gpu
            .render_rgba(|g| transition::paint(g, to, &Wallpaper::default(), origin, t, 1.))?;
        let mut img = from.clone();
        desktop::composite(&mut img, &layer);
        desktop::cursor(&mut img, origin);
        desktop::taskbar(&mut img);
        Ok(img)
    }

    fn gallery(&mut self, root: &Path) -> Result<()> {
        let save = |name: &str, mut img: RgbImage| -> Result<()> {
            // Discard one low bit of noise per channel, keeping full-resolution RGB.
            for v in img.as_mut() {
                *v &= 0xfe;
            }
            let path = root.join(format!("{name}.png"));
            let mut out = BufWriter::new(File::create(&path)?);
            PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive)
                .write_image(&img, W, H, image::ExtendedColorType::Rgb8)?;
            out.flush()?;

            Ok(())
        };
        save(
            "carousel-overview",
            self.picker(&FilterState::default(), 3., false, false)?,
        )?;
        save("color-filter", self.picker(&purple(), 1., false, false)?)?;
        save(
            "search-mode",
            self.picker(&search_state(QUERY), 0., true, true)?,
        )?;
        save("circle-wipe", self.wipe(false, 0.48)?)?;
        Ok(())
    }

    fn sequence(&mut self, out: File) -> Result<()> {
        let mut spring = Spring::default();
        spring.jump(3.);
        let mut previous = RgbImage::default();
        let mut writer = BufWriter::new(out);
        for frame in 0..FRAMES {
            // Hold still frames byte-for-byte for inter-frame compression.
            previous = match frame {
                0 | 201 | 258 => {
                    let mut img = if frame == 201 {
                        self.new.clone()
                    } else {
                        self.old.clone()
                    };
                    desktop::taskbar(&mut img);
                    img
                }
                24..138 => {
                    if frame == 90 {
                        spring.jump(0.);
                    }
                    if matches!(frame, 45 | 49 | 53 | 57 | 106) {
                        spring.target += 1.;
                    }
                    spring.step(1. / FPS as f32);
                    // Once the remaining motion is under one pixel, hold the exact resting pose.
                    if (spring.target - spring.pos).abs() < 1. / 180. {
                        spring.jump(spring.target);
                    }
                    let state = if frame < 90 {
                        FilterState::default()
                    } else {
                        purple()
                    };
                    self.picker(&state, spring.pos, false, false)?
                }
                138..174 => {
                    let elapsed = frame - 138;
                    let len = (elapsed / 5) as usize;
                    let query = QUERY.get(..len).unwrap_or(QUERY);
                    self.picker(&search_state(query), 0., true, elapsed / 12 % 2 == 0)?
                }
                174..201 => self.wipe(false, ease_out_cubic((frame - 174) as f32 / 21.))?,
                234..258 => self.wipe(true, ease_out_cubic((frame - 234) as f32 / 17.))?,
                _ => previous,
            };
            writer.write_all(&previous)?;
        }
        writer.flush()?;
        Ok(())
    }
}

fn purple() -> FilterState {
    FilterState {
        color: ColorBucket::Purple,
        ..Default::default()
    }
}

fn search_state(query: &str) -> FilterState {
    FilterState {
        query: query.into(),
        ..Default::default()
    }
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let stage = encode::Stage::create(root)?;
    {
        let _com = Apartment::enter(COINIT_APARTMENTTHREADED)?;
        let mut demo = Demo::new(stage.dir()).context("Creating offscreen gallery")?;
        demo.gallery(stage.dir())?;
        demo.sequence(stage.frames()?)?;
    }
    stage.publish(&root.join("docs/media"))
}
