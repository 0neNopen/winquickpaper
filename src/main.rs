#![windows_subsystem = "windows"]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]
pub mod browser;
pub mod color;
pub mod config;
pub mod decoder;
pub mod filter;
pub mod hotkey;
pub mod indexer;
pub mod ingest;
pub mod log;
pub mod model;
pub mod picker;
pub mod pixels;
pub mod render;
pub mod session;
pub mod spring;
pub mod tray;
pub mod wallpaper;
pub mod win32;

use anyhow::Result;
use config::Config;
use model::WallpaperEntry;
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
};
use win32::{
    notification::CALLBACK,
    window::{self, Pump},
    OwnedHwnd,
};
use windows::Win32::{System::Com::COINIT_APARTMENTTHREADED, UI::WindowsAndMessaging::*};

fn main() {
    let Ok(Some(_mutex)) = win32::startup() else {
        return;
    };
    let Ok(root) = config::data_dir() else { return };
    let Ok(_writer) = log::Writer::start(root.clone()) else {
        return;
    };
    if let Err(e) = run(root) {
        log::record(format!("Startup: {e:#}"));
    }
}
fn run(root: PathBuf) -> Result<()> {
    let _apartment = win32::files::Apartment::enter(COINIT_APARTMENTTHREADED)?;
    let host = window::host()?;
    let tray = tray::Tray::new(&host)?;
    let config = Config::load(&root).unwrap_or_else(|e| {
        log::record(format!("Configuration: {e:#}"));
        tray.balloon("Check config.toml. Using defaults with inbox imports disabled.");
        let mut c = Config::default();
        c.inbox.enabled = false;
        c
    });
    let _key = match hotkey::register(&host, &config.general) {
        Ok((key, notice)) => {
            if let Some(msg) = notice {
                tray.balloon(&msg);
            }
            Some(key)
        }
        Err(e) => {
            log::record(e.to_string());
            tray.balloon("Shortcuts unavailable. Use the tray icon to open the picker.");
            None
        }
    };
    if config.general.autostart && !win32::autostart() {
        if let Err(e) = win32::set_autostart(true) {
            log::record(e.to_string());
        }
    }
    let (tx, updates) = channel();
    let wake = host.wake();
    let worker =
        indexer::Worker::start(config.clone(), root.clone(), log::record, move |entries| {
            if tx.send(entries).is_ok() {
                wake.send(window::INDEX)
            }
        })?;
    let mut app = App {
        session: session::Session::new(root.clone(), wake)?,
        root,
        config,
        host: &host,
        tray: &tray,
        worker,
        updates,
    };
    window::run(|msg| match app.event(msg) {
        Ok(p) => p,
        Err(e) => {
            if let Err(err) = app.session.cancel() {
                log::record(err.to_string());
            }
            log::record(format!("{e:#}"));
            tray.balloon(&e.to_string());
            Pump::Wait
        }
    })
}

struct App<'a> {
    root: PathBuf,
    config: Config,
    host: &'a OwnedHwnd,
    tray: &'a tray::Tray,
    worker: indexer::Worker,
    updates: Receiver<Vec<WallpaperEntry>>,
    session: session::Session,
}
impl App<'_> {
    fn event(&mut self, m: MSG) -> Result<Pump> {
        let cmd = match m.message {
            WM_CLOSE if self.host.matches(&m) => tray::EXIT,
            // Windows can classify our own monitor-sized picker as busy. Always allow dismissal.
            WM_HOTKEY
                if self.session.picker_open()
                    || !self.config.general.pause_in_fullscreen
                    || !win32::busy() =>
            {
                tray::PICKER
            }
            CALLBACK => match m.lParam.0 as u32 {
                WM_LBUTTONUP => tray::PICKER,
                WM_RBUTTONUP => self.tray.popup(self.config.general.pause_in_fullscreen)?,
                _ => 0,
            },
            window::EXPLORER if self.host.matches(&m) => {
                self.tray.add()?;
                0
            }
            window::INDEX => {
                if let Some(entries) = self.updates.try_iter().last() {
                    self.session.update(entries)?;
                }

                0
            }
            _ => 0,
        };
        match cmd {
            tray::PICKER => {
                self.session.toggle(&self.config)?;
            }
            tray::LIBRARY => {
                if let Some(path) = self.config.library.dirs.first() {
                    win32::open(path)?
                }
            }
            tray::INBOX => win32::open(&self.config.inbox.dir)?,
            tray::REFRESH => self.worker.refresh(),
            tray::GUARD | tray::AUTO => {
                let guard = &mut self.config.general.pause_in_fullscreen;
                if cmd == tray::GUARD {
                    *guard = !*guard
                } else {
                    win32::set_autostart(!win32::autostart())?;
                }
                log::preferences(*guard, win32::autostart());
            }
            tray::CONFIG => win32::open(&self.root.join("config.toml"))?,
            tray::EXIT => return Ok(Pump::Quit),
            _ => self.session.event(&m, &self.config)?,
        }
        Ok(if self.session.animating() {
            Pump::Animate
        } else {
            Pump::Wait
        })
    }
}
