<div align="center">

# WinQuickPaper

**Pick a wallpaper by color, folder or filename, right from your keyboard.**

[![Rust](https://img.shields.io/badge/Rust-native-b7410e?logo=rust)](https://www.rust-lang.org/)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%2F%2011-0078d4)
[![Latest release](https://img.shields.io/github/v/release/0neNopen/winquickpaper?label=latest%20release)](https://github.com/0neNopen/winquickpaper/releases/latest)
[![MIT License](https://img.shields.io/badge/license-MIT-238636)](LICENSE)
![Binary size](https://img.shields.io/badge/binary-~3.5%20MB-6741a5)

</div>

![WinQuickPaper Demo](docs/media/demo.gif)

*Rendered by WinQuickPaper’s Direct2D engine in an isolated sandbox with procedural wallpapers and a simulated taskbar.*

## Key features

- **One native Rust executable.** About 3.5 MB. The tray sleeps between events, targeting 0% idle CPU and near-zero idle VRAM. Closing the picker releases its GPU surfaces.
- **Seven upright previews.** Direct2D clips each image to a slanted card. DirectComposition blends the carousel into the desktop, and a damped spring smooths scrolling.
- **Search and color together.** Combine a filename or subfolder tag with one of nine color swatches. The result count updates as you type.
- **Win+D-safe Circle Wipe.** Smart Z-Order keeps the reveal visible on Show Desktop, below existing topmost docks and bars. With apps open, the transition stays behind them.
- **Game-friendly shortcuts.** Win32 `RegisterHotKey` avoids low-level keyboard hooks that can conflict with anti-cheat software. The fullscreen guard is on by default.
- **Optional `_Inbox` imports.** Drop in new downloads for resolution checks, duplicate detection and conversion. Your existing library files stay untouched.

## Visual gallery

| Browse | Filter by color |
| :---: | :---: |
| [![Seven wallpaper cards in the picker](docs/media/carousel-overview.png)](docs/media/carousel-overview.png) | [![Purple swatch selected with three matches](docs/media/color-filter.png)](docs/media/color-filter.png) |
| **Seven previews** · The center card is ready to apply. | **Purple** · Three of twelve images match. |
| **Search by tag** | **Circle Wipe** |
| [![Search for cyber in the floating pill](docs/media/search-mode.png)](docs/media/search-mode.png) | [![A neon waterfront appears over a moonlit forest](docs/media/circle-wipe.png)](docs/media/circle-wipe.png) |
| **`cyber`** · Find a whole folder as you type. | **Mid-reveal** · The taskbar stays above the image. |

## Quick start and download

1. [Download the latest Windows x64 release](https://github.com/0neNopen/winquickpaper/releases/latest) and run `winquickpaper.exe` on Windows 10 (1903+) or Windows 11.
2. Right-click the tray icon and choose **Open Wallpapers Folder**. Add some images there, or choose **Open config.toml** to point the picker at an existing collection. Restart after editing the file.
3. Press **Alt+Shift+W** on the monitor you want to change. Scroll to a card and press **Enter**. If the shortcut is taken, try **Alt+Shift+P**.

**Portable mode** — Create an empty `portable.flag` beside the executable before launching. The app stores settings and caches in the adjacent `data` folder. Choose a writable location.

## Keyboard shortcuts

| Keys or gesture | Action |
| --- | --- |
| `Alt+Shift+W` | Open or close the picker on the monitor under the pointer |
| `←` / `→`, `A` / `D`, `H` / `L` or wheel | Browse backward or forward |
| `Shift+←` / `Shift+→` or `PgUp` / `PgDn` | Jump five cards |
| `Home` / `End` · `R` | First / last · random wallpaper |
| `Tab` / `Shift+Tab` or `0`–`9` | Cycle or select a color. `0` shows all colors |
| `/`, `Ctrl+F` or click the search field | Search filenames and folder tags. Type to filter and use the arrows to browse |
| `Space` | Preview while browsing. Dismissing the picker restores the prior wallpaper |
| `Enter` or click the center card | Apply to the active monitor |
| `Shift+Enter` | Apply to all monitors |
| `Esc` | Leave search or dismiss the picker |

## Smart `_Inbox` wallpaper pipeline

Use a dedicated `_Inbox` folder for files you want WinQuickPaper to process. Ordinary library folders are indexed in place.

1. The watcher ignores partial downloads and waits for writes to settle.
2. It checks BLAKE3 hashes and resolution. Duplicates, undecodable images and images below the minimum go to `_Skipped`.
3. In `auto` mode, valid JPEG and PNG files pass through byte-for-byte. WebP, JFIF and BMP imports become JPEG or PNG, preserving transparency where needed.
4. A temporary file is flushed and renamed into the first library folder. Name collisions get a suffix. After success the inbox copy is removed by default. Set `keep_originals = true` to archive it in `_Processed`.

A WebP file already in your library stays where it is. The app prepares a cached PNG when you apply it.

## Configuration

Use the tray menu to open `%LOCALAPPDATA%\WinQuickPaper\config.toml`. The example below shows the main defaults. Replace the folder paths with absolute paths on your system. TOML literal strings keep backslashes intact.

```toml
[general]
hotkey = "Alt+Shift+W"
fallback_hotkey = "Alt+Shift+P"
pause_in_fullscreen = true
autostart = false

[library]
dirs = ['D:\Wallpapers']
recursive = true

[inbox]
enabled = true
dir = 'D:\Wallpapers\_Inbox'
target_format = "auto"        # auto, jpg, png
min_width = 1280
min_height = 720
jpeg_quality = 95
keep_originals = false
organize_mode = "flat"        # flat, aspect_ratio

[ui]
visible_cards = 7             # 5, 7, 9
skew_deg = 15.0
wrap_around = true
show_counter = true

[wallpaper]
position = "fill"             # fill, fit, stretch, center, span
transition = "circle_wipe"    # circle_wipe, fade, wipe_left, wipe_right, none
transition_layer = "auto"     # auto, topmost, behind_windows
transition_ms = 520
transition_origin = "cursor"  # cursor, center, random
feather_px = 48.0
```

Leave `transition_layer` on `auto` to adapt to the desktop. Choose `topmost` to reveal over ordinary apps or `behind_windows` to keep the transition at desktop level.

## Building from source

Use stable Rust for `x86_64-pc-windows-msvc`, the MSVC build tools and the Windows SDK with `rc.exe`. Run the tests in an interactive Windows session with the tray app closed so the shortcut test can register both bindings.

```powershell
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release --bin winquickpaper
```

The executable is `target\release\winquickpaper.exe`. To regenerate the gallery, install FFmpeg on your `PATH` and run `cargo run --release --example sandbox_demo`. The example creates its own images in memory and writes the finished media to `docs/media/`. Only the example uses FFmpeg.

## Architecture

[Explore the rendering and import pipelines](docs/ARCHITECTURE.md), including the DirectComposition surface lifetime, upright card geometry and Windows desktop handoff.

## License

[MIT](LICENSE) © 2026 0neNopen
