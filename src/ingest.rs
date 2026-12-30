use crate::{
    config::{Config, Inbox},
    indexer,
    model::{OrganizeMode, TargetFormat, WallpaperEntry},
    pixels,
    win32::files::move_new,
};
use anyhow::{anyhow, ensure, Result};
use image::{DynamicImage, ImageFormat};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

pub const DEBOUNCE: Duration = Duration::from_millis(500);

pub fn watch(
    c: &Config,
    data: &Path,
    wake: impl Fn() + Send + 'static,
    report: &dyn Fn(String),
) -> Result<RecommendedWatcher> {
    let app = data.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.as_ref().is_ok_and(|e| {
            matches!(e.kind, EventKind::Access(_))
                || e.paths.iter().all(|p| {
                    p.starts_with(&app)
                        || matches!(
                            pixels::ext(p).as_str(),
                            "tmp" | "part" | "crdownload" | "opdownload" | "download"
                        )
                        || p.components().any(|v| {
                            v.as_os_str().eq_ignore_ascii_case("_Skipped")
                                || v.as_os_str().eq_ignore_ascii_case("_Processed")
                        })
                })
        }) {
            return;
        }
        wake()
    })?;
    let mut covered = false;
    for dir in &c.library.dirs {
        let mode = if c.library.recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        match watcher.watch(dir, mode) {
            Ok(()) => covered |= c.library.recursive && c.inbox.dir.starts_with(dir),
            Err(e) => report(format!("Watch {}: {e}", dir.display())),
        }
    }
    if c.inbox.enabled && !covered {
        if let Err(e) = watcher.watch(&c.inbox.dir, RecursiveMode::NonRecursive) {
            report(format!("Watch inbox: {e}"))
        }
    }
    Ok(watcher)
}

fn aspect(w: u32, h: u32) -> &'static str {
    let r = w as f64 / h.max(1) as f64;
    if r < 1. {
        "Portrait"
    } else if r > 1.95 {
        "Ultrawide"
    } else if r < 1.69 {
        "16x10"
    } else {
        "16x9"
    }
}
fn normalize(
    img: &DynamicImage,
    raw: &[u8],
    src: &Path,
    c: &Inbox,
) -> Result<(&'static str, Vec<u8>)> {
    let ext = pixels::ext(src);
    let alpha = img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] != 255);
    match c.target_format {
        TargetFormat::Auto => match (ext.as_str(), image::guess_format(raw).ok()) {
            ("jpg" | "jpeg", Some(ImageFormat::Jpeg)) => return Ok(("jpg", raw.to_vec())),
            ("png", Some(ImageFormat::Png)) => return Ok(("png", raw.to_vec())),
            _ => {}
        },
        TargetFormat::Png => return Ok(("png", pixels::png(img)?)),
        TargetFormat::Jpg => {}
    }
    if alpha && c.target_format == TargetFormat::Auto {
        return Ok(("png", pixels::png(img)?));
    }
    Ok(("jpg", pixels::jpeg(&img.to_rgb8(), c.jpeg_quality)?))
}
fn lock(path: &Path) -> Result<File> {
    for attempt in 0..=3 {
        // Deny writes through validation and publication, while permitting a final move.
        match OpenOptions::new().read(true).share_mode(4).open(path) {
            Ok(f) => return Ok(f),
            Err(e) if attempt == 3 => return Err(e.into()),
            _ => thread::sleep(Duration::from_millis(250)),
        }
    }
    Err(anyhow!("File busy"))
}

fn publish(src: &Path, folder: &Path, stem: &str, ext: &str, key: &str) -> Result<PathBuf> {
    for i in 0..10000 {
        let suffix = match i {
            0 => String::new(),
            1 => format!("_{key}"),
            _ => format!("_{key}_{i}"),
        };
        let dst = folder.join(format!("{stem}{suffix}.{ext}"));
        match move_new(src, &dst) {
            Ok(()) => return Ok(dst),
            Err(e) if !dst.try_exists()? => return Err(e),
            _ => {}
        }
    }
    Err(anyhow!("Too many file collisions"))
}
fn subdir(parent: &Path, name: &str) -> Result<PathBuf> {
    let path = parent.join(name);
    fs::create_dir_all(&path)?;
    ensure!(
        indexer::regular(&fs::symlink_metadata(&path)?),
        "Redirected directory"
    );
    Ok(path)
}

fn import(src: &Path, c: &Inbox, lib: &Path, seen: &mut HashSet<[u8; 32]>) -> Result<String> {
    let lock = lock(src)?;
    let data = pixels::bytes(&lock)?;
    let hash = blake3::hash(&data);
    let hex = hash.to_hex();
    let key = &hex[..6];
    let stem = src.file_stem().unwrap_or_default().to_string_lossy();
    let archive =
        |folder: &str| publish(src, &subdir(&c.dir, folder)?, &stem, &pixels::ext(src), key);
    let skip = |why: &str| -> Result<String> {
        archive("_Skipped")?;
        Ok(format!("Skipped: {why}"))
    };
    if seen.contains(hash.as_bytes()) {
        return skip("duplicate");
    }
    let img = match pixels::decode(&data, src) {
        Ok(img) => img,
        Err(e) => return skip(&format!("decode: {e}")),
    };
    if img.width() < c.min_width || img.height() < c.min_height {
        return skip("below minimum resolution");
    }
    let (ext, output) = normalize(&img, &data, src, c)?;
    let target = *blake3::hash(&output).as_bytes();
    if seen.contains(&target) {
        return skip("duplicate normalized content");
    }
    let folder = if c.organize_mode == OrganizeMode::AspectRatio {
        subdir(lib, aspect(img.width(), img.height()))?
    } else {
        lib.to_owned()
    };
    let clean = stem
        .trim_matches([' ', '.'])
        .chars()
        .take(150)
        .collect::<String>();
    let tmp = folder.join(format!(".wqp-{}-{key}.tmp", std::process::id()));
    let mut f = File::create_new(&tmp)?;
    let saved = (|| -> Result<PathBuf> {
        f.write_all(&output)?;
        f.sync_all()?;
        drop(f);
        publish(
            &tmp,
            &folder,
            if clean.is_empty() { key } else { &clean },
            ext,
            key,
        )
    })();
    if saved.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    let dst = saved?;
    seen.insert(target);
    seen.insert(*hash.as_bytes());
    if c.keep_originals {
        archive("_Processed")?;
    } else {
        fs::remove_file(src)?
    }
    Ok(format!("Imported {}", dst.display()))
}

pub fn drain(
    c: &Config,
    index: &[WallpaperEntry],
    report: &dyn Fn(String),
    stop: &dyn Fn() -> bool,
) -> Result<bool> {
    if !c.inbox.enabled {
        return Ok(false);
    }
    let dir = &c.inbox.dir;
    ensure!(
        dir.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("_Inbox"))
            && indexer::regular(&fs::symlink_metadata(dir)?),
        "Unsafe inbox"
    );
    let root = dir.canonicalize()?;
    for path in &c.library.dirs {
        if let Ok(p) = path.canonicalize() {
            ensure!(!p.starts_with(&root), "Inbox contains a library")
        }
    }
    let lib = c
        .library
        .dirs
        .first()
        .ok_or_else(|| anyhow!("No library"))?;
    let mut seen = index.iter().map(|e| e.hash).collect();
    let mut changed = false;
    for item in fs::read_dir(dir)?.flatten() {
        if stop() {
            break;
        }
        let path = item.path();
        let meta = item.metadata()?;
        if !meta.is_file() || !indexer::regular(&meta) || !pixels::supported(&path) {
            continue;
        }
        match import(&path, &c.inbox, lib, &mut seen) {
            Ok(msg) => {
                changed = true;
                report(format!("{}: {msg}", path.display()));
            }
            Err(e) => report(format!("Import {}: {e}", path.display())),
        }
    }
    Ok(changed)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    pub struct Fixture {
        root: PathBuf,
        pub data: PathBuf,
        pub lib: PathBuf,
        pub c: Config,
        pub image: RgbImage,
    }
    impl Fixture {
        pub fn new(id: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "wqp-{id}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let lib = root.join("library");
            let data = root.join("data");
            let mut c = Config::load(&data).unwrap();
            c.library.dirs = vec![lib.clone()];
            c.inbox.dir = lib.join("_Inbox");
            c.inbox.min_width = 400;
            c.inbox.min_height = 240;
            fs::create_dir_all(&c.inbox.dir).unwrap();
            Self {
                root,
                data,
                lib,
                c,
                image: RgbImage::from_pixel(480, 270, Rgb([23, 131, 81])),
            }
        }
        pub fn scan(&self) -> Vec<WallpaperEntry> {
            indexer::scan(
                &self.c,
                &self.data,
                indexer::load(&self.data).unwrap(),
                &|_| {},
                &|| false,
            )
            .unwrap()
        }
        fn drain(&self) {
            drain(&self.c, &self.scan(), &|s| eprintln!("{s}"), &|| false).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }
    #[test]
    fn normalize_deduplicate_collision() {
        let f = Fixture::new("dup");
        let dest = f.lib.join("wave.jpg");
        fs::write(&dest, b"existing").unwrap();
        let src = f.c.inbox.dir.join("wave.webp");
        f.image.save(&src).unwrap();
        f.drain();
        let index = f.scan();
        assert_eq!(index.len(), 1);
        assert_eq!(pixels::ext(&index[0].path), "jpg");
        assert_eq!(fs::read(dest).unwrap(), b"existing");
        f.image.save(&src).unwrap();
        f.drain();
        assert!(f.c.inbox.dir.join("_Skipped/wave.webp").is_file());
        assert_eq!(f.scan().len(), 1);
    }
    #[test]
    fn rejects_and_ignores() {
        let f = Fixture::new("skip");
        let dir = &f.c.inbox.dir;
        for name in [
            "bad.png",
            "download.jpg.part",
            "a.tmp",
            "b.crdownload",
            "c.opdownload",
        ] {
            fs::write(dir.join(name), b"no").unwrap();
        }
        RgbImage::new(100, 100).save(dir.join("tiny.jpg")).unwrap();
        f.drain();
        assert!(dir.join("_Skipped/bad.png").is_file() && dir.join("_Skipped/tiny.jpg").is_file());
        assert!(
            dir.join("download.jpg.part").exists()
                && dir.join("a.tmp").exists()
                && dir.join("b.crdownload").exists()
                && dir.join("c.opdownload").exists()
        );
        assert!(f.scan().is_empty());
    }
    #[test]
    fn original_bytes_and_aspect() {
        let mut f = Fixture::new("bytes");
        f.c.inbox.organize_mode = OrganizeMode::AspectRatio;
        f.c.inbox.keep_originals = true;
        for name in ["photo.jpg", "photo.png"] {
            let src = f.c.inbox.dir.join(name);
            f.image.save(&src).unwrap();
            let original = fs::read(&src).unwrap();
            f.drain();
            assert_eq!(fs::read(f.lib.join("16x9").join(name)).unwrap(), original);
            assert_eq!(
                fs::read(f.c.inbox.dir.join("_Processed").join(name)).unwrap(),
                original
            );
        }
    }
    #[test]
    fn transparency_and_forced_conversion() {
        let mut f = Fixture::new("alpha");
        image::RgbaImage::new(480, 270)
            .save(f.c.inbox.dir.join("alpha.webp"))
            .unwrap();
        f.drain();
        assert!(f.lib.join("alpha.png").exists());
        f.c.inbox.target_format = TargetFormat::Png;
        f.image.save(f.c.inbox.dir.join("opaque.bmp")).unwrap();
        f.drain();
        assert!(f.lib.join("opaque.png").exists());
    }
}
