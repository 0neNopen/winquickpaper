use crate::{
    color,
    config::{atomic, Config},
    model::WallpaperEntry,
    pixels,
};
use anyhow::{ensure, Result};
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::windows::fs::MetadataExt,
    path::Path,
    time::UNIX_EPOCH,
};

pub fn regular(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & 0x400 == 0 // no reparse points, including junctions
}
pub fn load(data: &Path) -> Result<Vec<WallpaperEntry>> {
    let path = data.join("index.bin");
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    ensure!(path.metadata()?.len() < 64 << 20, "Oversized index");
    let entries: Vec<WallpaperEntry> = postcard::from_bytes(&fs::read(path)?)?;
    ensure!(
        entries.iter().all(|e| e.thumb == thumbnail(&e.hash)),
        "Invalid thumbnail key"
    );
    Ok(entries)
}
fn thumbnail(hash: &[u8; 32]) -> String {
    format!("{}.jpg", &blake3::Hash::from(*hash).to_hex()[..16])
}

fn build(path: &Path, cache: &Path) -> Result<WallpaperEntry> {
    let data = pixels::bytes(&fs::File::open(path)?)?;
    let hash = *blake3::hash(&data).as_bytes();
    let thumb = thumbnail(&hash);
    let rgb = pixels::decode(&data, path)?.into_rgb8();
    let (width, height) = rgb.dimensions();
    let scale = (420. / width as f64).min(1050. / height as f64).min(1.);
    let small = pixels::resize(
        &rgb,
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
        None,
    )?;
    let (color_mask, primary) = color::dominant(&pixels::resize(&small, 32, 32, None)?);
    atomic(&cache.join(&thumb), &pixels::jpeg(&small, 85)?)?;
    Ok(WallpaperEntry {
        width,
        height,
        hash,
        thumb,
        color_mask,
        primary,
        ..Default::default()
    })
}

pub fn scan(
    config: &Config,
    data: &Path,
    old: Vec<WallpaperEntry>,
    report: &dyn Fn(String),
    stop: &dyn Fn() -> bool,
) -> Result<Vec<WallpaperEntry>> {
    let cache = data.join("thumbs");
    fs::create_dir_all(&cache)?;
    let mut known: HashMap<_, _> = old.into_iter().map(|e| (e.path.clone(), e)).collect();
    let mut entries = Vec::new();
    let mut visited = HashSet::new();
    let inbox = config.inbox.dir.canonicalize().ok();
    let app = data.canonicalize()?;
    for dir in &config.library.dirs {
        let root = match dir.canonicalize() {
            Ok(p) => p,
            Err(e) => {
                report(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let mut stack = vec![root.clone()];
        while let Some(folder) = stack.pop() {
            if folder.starts_with(&app)
                || inbox.as_ref().is_some_and(|i| folder.starts_with(i))
                || folder
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("_Inbox"))
                || !visited.insert(folder.clone())
            {
                continue;
            }
            let children = match fs::read_dir(&folder) {
                Ok(r) => r,
                Err(e) => {
                    report(format!("{}: {e}", folder.display()));
                    continue;
                }
            };
            for file in children.flatten() {
                ensure!(!stop(), "Index stopped");
                let path = file.path();
                let Ok(meta) = file.metadata() else { continue };
                if !regular(&meta) {
                    continue;
                }
                if meta.is_dir() && config.library.recursive {
                    stack.push(path);
                    continue;
                }
                if !meta.is_file() || !pixels::supported(&path) {
                    continue;
                }
                let size = meta.len();
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos() as u64);
                let prev = known.remove(&path).filter(|e| {
                    e.size == size && e.modified == modified && cache.join(&e.thumb).is_file()
                });
                let mut e = if let Some(e) = prev {
                    e
                } else {
                    match build(&path, &cache) {
                        Ok(e) => e,
                        Err(err) => {
                            report(format!("{}: {err}", path.display()));
                            continue;
                        }
                    }
                };
                e.path = path;
                e.size = size;
                e.modified = modified;
                e.tags = folder
                    .strip_prefix(&root)
                    .unwrap_or(Path::new(""))
                    .to_string_lossy()
                    .into_owned();
                entries.push(e);
            }
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    atomic(&data.join("index.bin"), &postcard::to_allocvec(&entries)?)?;
    let live: HashSet<_> = entries.iter().map(|e| e.thumb.as_str()).collect();
    for f in fs::read_dir(cache)?.flatten() {
        let key = f.file_name();
        let Some(name) = key.to_str() else { continue };
        if name.len() == 20
            && name.ends_with(".jpg")
            && name.as_bytes()[..16].iter().all(u8::is_ascii_hexdigit)
            && !live.contains(name)
        {
            if let Err(e) = fs::remove_file(f.path()) {
                report(format!("Thumbnail cleanup: {e}"))
            }
        }
    }
    Ok(entries)
}

use crate::ingest;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, RecvTimeoutError, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
};

pub struct Worker {
    wake: SyncSender<()>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn start(
        config: Config,
        data: PathBuf,
        report: fn(String),
        send: impl Fn(Vec<WallpaperEntry>) + Send + 'static,
    ) -> Result<Self> {
        let (wake, receiver) = sync_channel(1);
        let notify = wake.clone();
        let retry = wake.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let thread = thread::Builder::new()
            .name("library".into())
            .spawn(move || {
                let stopping = || cancel.load(Ordering::Relaxed);
                for path in config
                    .library
                    .dirs
                    .iter()
                    .chain(config.inbox.enabled.then_some(&config.inbox.dir))
                {
                    if let Err(e) = fs::create_dir_all(path) {
                        report(format!("{}: {e}", path.display()));
                    }
                }
                let _watcher = ingest::watch(
                    &config,
                    &data,
                    move || {
                        let _ = notify.try_send(());
                    },
                    &report,
                )
                .map_err(|e| report(e.to_string()));
                let mut index = load(&data).unwrap_or_else(|e| {
                    report(e.to_string());
                    vec![]
                });
                if !index.is_empty() {
                    send(index.clone())
                }
                loop {
                    while !stopping() {
                        if let Err(e) = receiver.recv_timeout(ingest::DEBOUNCE) {
                            if e == RecvTimeoutError::Disconnected {
                                return;
                            }
                            break;
                        }
                    }
                    if stopping() {
                        return;
                    }
                    let update = || -> Result<Vec<WallpaperEntry>> {
                        let mut next = scan(&config, &data, index.clone(), &report, &stopping)?;
                        if receiver.try_recv().is_ok() {
                            // A write arrived during the scan. Restart the quiet interval.
                            let _ = retry.try_send(());
                            return Ok(next);
                        }
                        match ingest::drain(&config, &next, &report, &stopping) {
                            Ok(true) => next = scan(&config, &data, next, &report, &stopping)?,
                            Err(e) => report(e.to_string()),
                            _ => {}
                        }
                        Ok(next)
                    };
                    match update() {
                        Ok(next) => {
                            index = next;
                            send(index.clone())
                        }
                        Err(e) => {
                            if !stopping() {
                                report(e.to_string())
                            }
                        }
                    }
                    if stopping() || receiver.recv().is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self {
            wake,
            stop,
            thread: Some(thread),
        })
    }
    pub fn refresh(&self) {
        let _ = self.wake.try_send(());
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.refresh();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::tests::Fixture;

    #[test]
    fn index_reload_tags_cleanup() {
        let f = Fixture::new("scan");
        let sub = f.lib.join("Sky");
        fs::create_dir(&sub).unwrap();
        let src = sub.join("test.png");
        f.image.save(&src).unwrap();
        f.image.save(f.c.inbox.dir.join("pending.png")).unwrap();
        fs::write(sub.join("broken.jpg"), b"bad").unwrap();
        let items = f.scan();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].tags, "Sky");
        let thumb = f.data.join("thumbs").join(&items[0].thumb);
        assert_eq!(image::image_dimensions(&thumb).unwrap().0, 420);
        assert_eq!(load(&f.data).unwrap(), items);
        let time = thumb.metadata().unwrap().modified().unwrap();
        assert_eq!(f.scan(), items);
        assert_eq!(time, thumb.metadata().unwrap().modified().unwrap());
        fs::remove_file(src).unwrap();
        assert!(f.scan().is_empty() && !thumb.exists());
    }
    #[test]
    fn watches_changes() {
        let f = Fixture::new("watch");
        let (tx, rx) = std::sync::mpsc::channel();
        let _worker = Worker::start(
            f.c.clone(),
            f.data.clone(),
            |s| eprintln!("{s}"),
            move |e| {
                let _ = tx.send(e.len());
            },
        )
        .unwrap();
        let wait = || rx.recv_timeout(std::time::Duration::from_secs(12)).unwrap();
        assert_eq!(wait(), 0);
        let added = f.lib.join("new.png");
        f.image.save(&added).unwrap();
        assert_eq!(wait(), 1);
        fs::remove_file(added).unwrap();
        assert_eq!(wait(), 0);
    }
}
