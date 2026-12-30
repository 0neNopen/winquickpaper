use crate::model::*;
use anyhow::{anyhow, ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

macro_rules! section{
    ($name:ident {$($key:ident:$ty:ty = $value:expr),+ $(,)?})=>{
        #[derive(Debug,Clone,Serialize,Deserialize)]
        #[serde(default)]
        pub struct $name {$(pub $key:$ty),+}
        impl Default for $name{
            fn default()->Self { Self{$($key:$value),+} }
        }
    }
}
section!(General {
    hotkey: String = "Alt+Shift+W".into(),
    fallback_hotkey: String = "Alt+Shift+P".into(),
    pause_in_fullscreen: bool = true,
    autostart: bool = false
});
section!(Library{dirs:Vec<PathBuf>=vec![r"D:\Wallpapers".into()],recursive:bool=true});
section!(Inbox {
    enabled: bool = true,
    dir: PathBuf = r"D:\Wallpapers\_Inbox".into(),
    target_format: TargetFormat = TargetFormat::Auto,
    jpeg_quality: u8 = 95,
    min_width: u32 = 1280,
    min_height: u32 = 720,
    organize_mode: OrganizeMode = OrganizeMode::Flat,
    keep_originals: bool = false
});
section!(Ui {
    visible_cards: usize = 7,
    skew_deg: f32 = 15.,
    wrap_around: bool = true,
    show_counter: bool = true
});
section!(Wallpaper {
    position: WallpaperPosition = WallpaperPosition::Fill,
    transition: TransitionKind = TransitionKind::CircleWipe,
    transition_layer: TransitionLayer = TransitionLayer::Auto,
    transition_ms: u32 = 520,
    transition_origin: Origin = Origin::Cursor,
    feather_px: f32 = 48.
});
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub library: Library,
    pub inbox: Inbox,
    pub ui: Ui,
    pub wallpaper: Wallpaper,
}

pub fn data_dir() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    let parent = exe
        .parent()
        .ok_or_else(|| anyhow!("No executable directory"))?;
    Ok(if parent.join("portable.flag").is_file() {
        parent.join("data")
    } else {
        PathBuf::from(
            env::var_os("LOCALAPPDATA").ok_or_else(|| anyhow!("LOCALAPPDATA unavailable"))?,
        )
        .join("WinQuickPaper")
    })
}

/// Replace app-owned data only. Library imports use non-replacing moves.
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::File::create(&tmp)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    fs::rename(tmp, path)?;
    Ok(())
}

impl Config {
    pub fn load(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        let path = root.join("config.toml");
        if !path.try_exists()? {
            Self::default().save(root)?;
        }
        Self::parse(&fs::read_to_string(path)?)
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        let note = concat!(
            "# Restart after editing. Cards: 5, 7, 9. Skew: 10–22 degrees.\n",
            "# Inbox: auto/jpg/png, flat/aspect_ratio. Only use a dedicated _Inbox.\n",
            "# Position: fill/fit/stretch/center/span. Origin: cursor/center/random.\n",
            "# Transition: circle_wipe/fade/wipe_left/wipe_right/none.\n",
            "# Layer: auto/topmost/behind_windows.\n",
        );
        atomic(
            &root.join("config.toml"),
            format!("{note}{}", toml::to_string_pretty(self)?).as_bytes(),
        )
    }
    pub fn parse(s: &str) -> Result<Self> {
        let mut c: Self = toml::from_str(s.trim_start_matches('\u{feff}'))?;
        c.library.dirs.retain(|d| d.is_absolute());
        ensure!(!c.library.dirs.is_empty(), "No absolute library paths");
        if c.inbox.enabled {
            ensure!(
                c.inbox.dir.is_absolute()
                    && c.inbox
                        .dir
                        .file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("_Inbox")),
                "Use a dedicated _Inbox directory"
            );
        }
        c.inbox.jpeg_quality = c.inbox.jpeg_quality.clamp(1, 100);
        if !matches!(c.ui.visible_cards, 5 | 7 | 9) {
            c.ui.visible_cards = 7;
        }
        c.ui.skew_deg = finite(c.ui.skew_deg, 15.).clamp(10., 22.);
        c.wallpaper.transition_ms = c.wallpaper.transition_ms.clamp(1, 10000);
        c.wallpaper.feather_px = finite(c.wallpaper.feather_px, 48.).clamp(1., 4096.);
        Ok(c)
    }
}
fn finite(n: f32, otherwise: f32) -> f32 {
    if n.is_finite() {
        n
    } else {
        otherwise
    }
}

pub fn keybind(s: &str) -> Result<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for token in s.split('+') {
        let token = token.trim().to_ascii_uppercase();
        let flag = match token.as_str() {
            "ALT" => MOD_ALT,
            "SHIFT" => MOD_SHIFT,
            "WIN" => MOD_WIN,
            "CTRL" | "CONTROL" => MOD_CONTROL,
            t => {
                ensure!(key.is_none(), "Multiple hotkey keys");
                key = Some(match t.as_bytes() {
                    [v] if v.is_ascii_alphanumeric() => *v as u32,
                    b"SPACE" => VK_SPACE.0 as u32,
                    [b'F', ..] => {
                        let n = t[1..].parse::<u32>()?;
                        ensure!((1..=24).contains(&n), "Invalid F key");
                        VK_F1.0 as u32 + n - 1
                    }
                    _ => return Err(anyhow!("Unknown hotkey token {t}")),
                });
                continue;
            }
        };
        ensure!(!mods.contains(flag), "Repeated hotkey modifier");
        mods |= flag;
    }
    Ok((mods, key.ok_or_else(|| anyhow!("Missing key"))?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transition_layers() -> Result<()> {
        for (name, layer) in [
            ("auto", TransitionLayer::Auto),
            ("topmost", TransitionLayer::Topmost),
            ("behind_windows", TransitionLayer::BehindWindows),
        ] {
            let config = Config::parse(&format!("[wallpaper]\ntransition_layer = \"{name}\""))?;
            assert_eq!(config.wallpaper.transition_layer, layer);
            let serialized = toml::to_string(&config)?;
            assert!(serialized.contains(&format!("transition_layer = \"{name}\"")));
        }
        Ok(())
    }

    #[test]
    fn legacy_wallpaper_defaults_to_auto() -> Result<()> {
        let old = Config::parse("[wallpaper]\ntransition = 'fade'\ntransition_ms = 700")?;
        assert_eq!(old.wallpaper.transition_layer, TransitionLayer::Auto);
        assert_eq!(old.wallpaper.transition, TransitionKind::Fade);
        assert_eq!(old.wallpaper.transition_ms, 700);
        Ok(())
    }

    #[test]
    fn keys() {
        assert_eq!(
            keybind(" alt+Shift+w ").unwrap(),
            (MOD_NOREPEAT | MOD_SHIFT | MOD_ALT, 87)
        );
        assert_eq!(
            keybind("Alt+Shift+P").unwrap(),
            (MOD_NOREPEAT | MOD_SHIFT | MOD_ALT, 80)
        );
        assert_eq!(
            keybind("Win+Alt+W").unwrap().0,
            MOD_NOREPEAT | MOD_WIN | MOD_ALT
        );
        for bad in ["", "Ctrl+", "Win+Alt", "A+B", "F25", "Ctrl+Ctrl+G"] {
            assert!(keybind(bad).is_err())
        }
    }
    #[test]
    fn schema() {
        let c = Config::parse("[ui]\nskew_deg=50.0\nvisible_cards=6").unwrap();
        assert_eq!((c.ui.skew_deg, c.ui.visible_cards), (22., 7));
        assert_eq!(
            Config::parse(&toml::to_string(&c).unwrap())
                .unwrap()
                .wallpaper
                .transition,
            TransitionKind::CircleWipe
        );
        assert!(Config::parse("[inbox]\ndir='D:\\Downloads'").is_err());
    }
}
