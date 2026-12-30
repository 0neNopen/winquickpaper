//! Stage each run privately. Only publish the five finished files after encoding succeeds.
use super::{FPS, FRAMES, H, W};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const GALLERY: [&str; 5] = [
    "carousel-overview.png",
    "color-filter.png",
    "search-mode.png",
    "circle-wipe.png",
    "demo.gif",
];
const RAW: &str = "frames.rgb";
const PALETTE: &str = "palette.png";

pub struct Stage(PathBuf);

impl Stage {
    pub fn create(root: &Path) -> Result<Self> {
        let parent = root.join("target/demo_sandbox");
        fs::create_dir_all(&parent)?;
        let dir = parent.join(std::process::id().to_string());
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
    pub fn dir(&self) -> &Path {
        &self.0
    }
    pub fn frames(&self) -> Result<fs::File> {
        Ok(fs::File::create_new(self.0.join(RAW))?)
    }
    fn ffmpeg(&self, args: &[&str]) -> Result<()> {
        let status = Command::new("ffmpeg.exe")
            .current_dir(&self.0)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-threads",
                "2",
                "-filter_threads",
                "2",
                "-filter_complex_threads",
                "2",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgb24",
                "-video_size",
                &format!("{W}x{H}"),
                "-framerate",
                &FPS.to_string(),
                "-i",
                RAW,
            ])
            .args(args)
            .status()
            .context("Install ffmpeg.exe on PATH to encode the demo")?;
        ensure!(status.success(), "FFmpeg failed with {status}");
        Ok(())
    }

    pub fn publish(&self, media: &Path) -> Result<()> {
        let bytes = fs::metadata(self.0.join(RAW))?.len();
        ensure!(
            bytes == u64::from(FRAMES) * u64::from(W) * u64::from(H) * 3,
            "Incomplete frame sequence"
        );
        const SCALE: &str = "scale=960:600:flags=bicubic";
        self.ffmpeg(&[
            "-vf",
            &format!("{SCALE},palettegen"),
            "-frames:v",
            "1",
            "-update",
            "1",
            PALETTE,
        ])?;
        // Reuse one palette and restrict diffusion to the changing rectangle.
        let graph = format!(
            "[0:v]{SCALE}[base];[base][1:v]paletteuse=dither=sierra2_4a:diff_mode=rectangle"
        );
        self.ffmpeg(&[
            "-i",
            PALETTE,
            "-filter_complex",
            &graph,
            "-loop",
            "0",
            "-final_delay",
            "3",
            "demo.gif",
        ])?;
        for name in GALLERY {
            let size = fs::metadata(self.0.join(name))?.len();
            println!("{name}: {size} bytes");
            let limit = if name.ends_with(".gif") {
                6_000_000
            } else {
                500_000
            };
            ensure!(size > 0 && size <= limit, "{name} outside size budget");
        }
        fs::create_dir_all(media)?;
        for name in GALLERY {
            fs::copy(self.0.join(name), media.join(name))?;
        }
        Ok(())
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        for name in GALLERY.into_iter().chain([RAW, PALETTE]) {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
