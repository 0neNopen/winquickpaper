use crate::{
    browser::Action,
    config::Config,
    decoder::{Decoder, Output, Prepared, Request},
    log,
    model::WallpaperEntry,
    picker::Picker,
    wallpaper::{Desktop, Preview, Target},
    win32::{
        self,
        window::{self, Wake},
    },
};
use crate::{
    model::{TransitionKind, TransitionLayer},
    render::{
        fit::View,
        transition::{Step, Transition},
    },
};
use anyhow::Result;
use std::path::PathBuf;
use windows::Win32::UI::WindowsAndMessaging::MSG;

struct Pending {
    target: Target,
    monitor: win32::Monitor,
    all: bool,
    preview: bool,
}
pub struct Session {
    root: PathBuf,
    picker: Option<Picker>,
    decoder: Decoder,
    preview: Preview,
    pending: Option<Pending>,
    transition: Option<Transition>,
    staged: Option<(Pending, PathBuf)>,
    entries: Vec<WallpaperEntry>,
    last: Option<PathBuf>,
}
impl Session {
    pub fn new(root: PathBuf, wake: Wake) -> Result<Self> {
        Ok(Self {
            decoder: Decoder::start(root.clone(), wake)?,
            root,
            picker: None,
            preview: Preview::default(),
            pending: None,
            transition: None,
            staged: None,
            entries: vec![],
            last: None,
        })
    }
    pub fn update(&mut self, entries: Vec<WallpaperEntry>) -> Result<()> {
        let last = self.selected();
        self.entries = entries;
        if let Some(p) = &mut self.picker {
            p.browser
                .refresh(&self.entries, last.as_deref().or(self.last.as_deref()));
            self.draw()?;
        } else if self.pending.is_none() && self.transition.is_none() {
            win32::release_idle_pages();
        }
        Ok(())
    }
    fn selected(&self) -> Option<PathBuf> {
        self.picker
            .as_ref()?
            .browser
            .current()
            .and_then(|i| self.entries.get(i))
            .map(|e| e.path.clone())
    }
    fn dismiss(&mut self) {
        if let Some(path) = self.selected() {
            self.last = Some(path);
        }
        self.picker = None;
        self.decoder.cancel();
        self.pending = None;
        self.staged = None;
        self.transition = None;
    }
    pub fn cancel(&mut self) -> Result<()> {
        self.dismiss();
        self.preview.restore(None)?;
        self.preview = Preview::default();
        win32::release_idle_pages();
        Ok(())
    }
    pub fn picker_open(&self) -> bool {
        self.picker.is_some()
    }
    pub fn toggle(&mut self, c: &Config) -> Result<()> {
        if self.picker.is_some() {
            return self.cancel();
        }
        if self.pending.is_some() || self.transition.is_some() {
            self.cancel()?;
        }
        self.picker = Some(Picker::open(&self.entries, self.last.as_deref(), &c.ui)?);
        self.draw()
    }
    fn draw(&mut self) -> Result<()> {
        if let Some(p) = &mut self.picker {
            p.draw(&self.entries, &self.decoder)?;
        }
        Ok(())
    }
    fn choose(&mut self, preview: bool, all: bool, c: &Config) -> Result<()> {
        let Some(path) = self.selected() else {
            return Ok(());
        };
        if preview && self.pending.is_some() {
            return Ok(());
        }
        let monitor = win32::active_monitor()?;
        if !preview {
            self.dismiss();
        }
        let desktop = Desktop::connect()?;
        let target = desktop.target(monitor)?;
        let view = (!preview && c.wallpaper.transition != TransitionKind::None).then(|| View {
            m: monitor,
            position: c.wallpaper.position,
            background: desktop.background(),
            desktop: win32::virtual_screen(),
        });
        self.decoder.prepare(Request {
            path,
            monitor: target.index,
            view,
        });
        self.pending = Some(Pending {
            target,
            monitor,
            preview,
            all,
        });
        Ok(())
    }
    fn ready(&mut self, prepared: Prepared, c: &Config) -> Result<()> {
        let Some(pending) = self.pending.take() else {
            return Ok(());
        };
        if let Some(frame) = prepared.frame {
            // The picker has been destroyed and the desktop may have changed during decoding.
            let layer = c.wallpaper.transition_layer;
            let desktop = layer == TransitionLayer::Auto && win32::desktop_showing(pending.monitor);
            let placement = win32::Placement::resolve(layer, desktop);
            match Transition::new(frame, pending.monitor, &c.wallpaper, placement) {
                Ok(transition) => {
                    self.staged = Some((pending, prepared.file));
                    self.transition = Some(transition);
                    return Ok(());
                }
                Err(e) => log::record(format!("Direct apply after transition setup failed: {e}")),
            }
        }
        self.commit(pending, prepared.file, c)
    }
    fn commit(&mut self, pending: Pending, file: PathBuf, c: &Config) -> Result<()> {
        let desktop = Desktop::connect()?;
        if pending.preview {
            self.preview.remember(&desktop, &pending.target)?;
        } else if !pending.all {
            self.preview.restore(Some(&pending.target))?;
        }
        desktop.set(&pending.target, pending.all, &file, c.wallpaper.position)?;
        if !pending.preview {
            self.preview = Preview::default();
            desktop.prune_applied(&self.root);
            if self.transition.is_none() {
                win32::release_idle_pages();
            }
        }
        Ok(())
    }
    pub fn event(&mut self, m: &MSG, c: &Config) -> Result<()> {
        if let Some(transition) = &mut self.transition {
            match transition.advance(m) {
                Ok(Step::Apply) => {
                    if let Some((pending, file)) = self.staged.take() {
                        self.commit(pending, file, c)?;
                        if let Some(t) = &mut self.transition {
                            t.wait()?;
                        }
                    }
                }
                Ok(Step::Done) => {
                    self.transition = None;
                    win32::release_idle_pages();
                }
                Ok(Step::Continue) => {}
                Err(e) => {
                    log::record(format!("Transition interrupted: {e}"));
                    self.transition = None;
                    if let Some((pending, file)) = self.staged.take() {
                        self.commit(pending, file, c)?;
                    }
                    win32::release_idle_pages();
                }
            }
        }
        if matches!(m.message, window::THUMB | window::READY) {
            let mut dirty = false;
            while let Some(output) = self.decoder.receive() {
                match output {
                    Output::Thumb(key, frame) => {
                        if let Some(p) = &mut self.picker {
                            p.loaded(key, frame);
                            dirty = true
                        }
                    }
                    Output::Ready(result) => self.ready(result?, c)?,
                }
            }
            if dirty {
                self.draw()?
            }
        } else if let Some(p) = &mut self.picker {
            match p.event(m, &self.entries)? {
                Action::Idle => {}
                Action::Draw => self.draw()?,
                Action::Close => self.cancel()?,
                Action::Preview => self.choose(true, false, c)?,
                Action::Apply(all) => self.choose(false, all, c)?,
            }
        }
        Ok(())
    }
    pub fn animating(&self) -> bool {
        self.transition.as_ref().is_some_and(Transition::animating)
            || self
                .picker
                .as_ref()
                .is_some_and(|p| p.browser.scroll.moving())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.dismiss();
        if let Err(e) = self.preview.restore(None) {
            log::record(format!("Restore preview: {e}"));
        }
    }
}
