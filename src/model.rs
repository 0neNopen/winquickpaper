use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ColorBucket {
    #[default]
    All,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    Monochrome,
}
use ColorBucket::*;
pub const SWATCHES: [ColorBucket; 10] = [
    All, Red, Orange, Yellow, Green, Cyan, Blue, Purple, Pink, Monochrome,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorMask(pub u16);
impl ColorMask {
    pub fn matches(self, b: ColorBucket) -> bool {
        b == All || self.0 & (1 << b as u8) != 0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperEntry {
    pub path: PathBuf,
    pub tags: String,
    pub size: u64,
    pub modified: u64,
    pub hash: [u8; 32],
    pub width: u32,
    pub height: u32,
    pub color_mask: ColorMask,
    pub primary: [u8; 3],
    pub thumb: String,
}
#[derive(Clone, Debug, Default)]
pub struct FilterState {
    pub query: String,
    pub color: ColorBucket,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Browse,
    Search,
}

macro_rules! choices {
    ($name:ident, $($v:ident),+) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum $name { $($v),+ }
    }
}
choices!(TransitionKind, CircleWipe, Fade, WipeLeft, WipeRight, None);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionLayer {
    #[default]
    Auto,
    Topmost,
    BehindWindows,
}
choices!(WallpaperPosition, Fill, Fit, Stretch, Center, Span);
choices!(OrganizeMode, Flat, AspectRatio);
choices!(TargetFormat, Auto, Jpg, Png);
choices!(Origin, Cursor, Center, Random);
