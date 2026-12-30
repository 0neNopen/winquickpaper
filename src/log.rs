use crate::config::Config;
use anyhow::Result;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        mpsc::{sync_channel, SyncSender},
        OnceLock,
    },
    thread::{self, JoinHandle},
    time::SystemTime,
};

enum Job {
    Log(String),
    Preferences(bool, bool),
    Stop,
}
static JOBS: OnceLock<SyncSender<Job>> = OnceLock::new();
pub struct Writer(Option<JoinHandle<()>>);
pub fn record(text: String) {
    if let Some(tx) = JOBS.get() {
        let _ = tx.try_send(Job::Log(text));
    }
}
pub fn preferences(guard: bool, auto: bool) {
    if let Some(tx) = JOBS.get() {
        let _ = tx.try_send(Job::Preferences(guard, auto));
    }
}

fn write(file: &Path, text: &str) -> Result<()> {
    const CAP: u64 = 2 * 1024 * 1024;
    let line = format!(
        "{:?} {}\n",
        SystemTime::now(),
        text.chars().take(2048).collect::<String>()
    );
    let full = file
        .metadata()
        .is_ok_and(|m| m.len() + line.len() as u64 > CAP);
    if full {
        fs::rename(file, file.with_extension("old"))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?
        .write_all(line.as_bytes())?;
    Ok(())
}
impl Writer {
    pub fn start(root: PathBuf) -> Result<Self> {
        let dir = root.join("logs");
        fs::create_dir_all(&dir)?;
        let file = dir.join("winquickpaper.log");
        let (tx, rx) = sync_channel(128);
        let t = thread::Builder::new()
            .name("diagnostics".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    match job {
                        Job::Stop => break,
                        Job::Log(line) => {
                            let _ = write(&file, &line);
                        }
                        Job::Preferences(guard, auto) => {
                            if let Err(e) = Config::load(&root).and_then(|mut c| {
                                c.general.pause_in_fullscreen = guard;
                                c.general.autostart = auto;
                                c.save(&root)
                            }) {
                                let _ = write(&file, &e.to_string());
                            }
                        }
                    }
                }
            })?;
        let _ = JOBS.set(tx);
        Ok(Self(Some(t)))
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        if let Some(tx) = JOBS.get() {
            let _ = tx.send(Job::Stop);
        }
        if let Some(t) = self.0.take() {
            let _ = t.join();
        }
    }
}
