use crate::{
    pixels,
    render::Frame,
    wallpaper,
    win32::window::{self, Wake},
};
use anyhow::Result;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    thread::{self, JoinHandle},
};

pub struct Request {
    pub path: PathBuf,
    pub monitor: u32,
    pub view: Option<crate::render::fit::View>,
}
pub struct Prepared {
    pub file: PathBuf,
    pub frame: Option<Frame>,
}
impl Request {
    fn prepare(self, root: &std::path::Path) -> Result<Prepared> {
        let image = if self.view.is_some() {
            Some(pixels::read(&self.path)?)
        } else {
            None
        };
        let file = wallpaper::safe_path(root, &self.path, self.monitor, image.as_ref())?;
        let frame = match self.view.zip(image) {
            Some((view, img)) => match view.frame(img) {
                Ok(frame) => Some(frame),
                Err(e) => {
                    crate::log::record(format!("Direct apply after resize failure: {e}"));
                    None
                }
            },
            None => None,
        };
        Ok(Prepared { file, frame })
    }
}
enum Job {
    Thumb(String),
    Prepare(Request),
}
pub enum Output {
    Thumb(String, Result<Frame>),
    Ready(Result<Prepared>),
}
pub struct Decoder {
    epoch: Arc<AtomicU64>,
    tx: Option<Sender<(u64, Job)>>,
    rx: Receiver<(u64, Output)>,
    thread: Option<JoinHandle<()>>,
}
impl Decoder {
    pub fn start(root: PathBuf, wake: Wake) -> Result<Self> {
        let (tx, jobs) = channel();
        let (done, rx) = channel();
        let epoch = Arc::new(AtomicU64::new(0));
        let current = epoch.clone();
        let thread = thread::Builder::new()
            .name("decode".into())
            .spawn(move || {
                while let Ok((id, job)) = jobs.recv() {
                    if id != current.load(Ordering::Acquire) {
                        continue;
                    }
                    let (msg, out) = match job {
                        Job::Thumb(key) => {
                            let img = pixels::read(&root.join("thumbs").join(&key))
                                .map(|img| Frame::from(img.into_rgb8()));
                            (window::THUMB, Output::Thumb(key, img))
                        }
                        Job::Prepare(req) => (window::READY, Output::Ready(req.prepare(&root))),
                    };
                    if id == current.load(Ordering::Acquire) && done.send((id, out)).is_ok() {
                        wake.send(msg)
                    }
                }
            })?;
        Ok(Self {
            epoch,
            tx: Some(tx),
            rx,
            thread: Some(thread),
        })
    }
    pub fn cancel(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        self.rx.try_iter().for_each(drop);
    }
    fn queue(&self, job: Job) {
        if let Some(tx) = &self.tx {
            let _ = tx.send((self.epoch.load(Ordering::Acquire), job));
        }
    }
    pub fn thumb(&self, key: String) {
        self.queue(Job::Thumb(key))
    }
    pub fn prepare(&self, req: Request) {
        self.queue(Job::Prepare(req))
    }
    pub fn receive(&self) -> Option<Output> {
        let active = self.epoch.load(Ordering::Acquire);
        self.rx
            .try_iter()
            .find_map(|(id, out)| (id == active).then_some(out))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        self.cancel();
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
