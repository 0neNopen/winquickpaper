# WinQuickPaper

Ultra-lightweight native **Rust + Win32 + Direct2D + DirectComposition** visual wallpaper selector for **Windows 10 & Windows 11** (verified on Windows 11 26H2), inspired by `HyprQuickPaper-GNOME` / `ilyamiro`'s skewed parallelogram carousel and Hyprland `swww`'s custom **Circle Wipe** transition.

![WinQuickPaper Direct2D Render Preview](audit/picker-frame.png)

---

## Highlights

- **Ultra-Lightweight Native Binary:** Single standalone statically-linked `.exe` (**~3.5 MB**, zero Electron/WebView2/Python/GTK/VCRUNTIME overhead), `0%` idle CPU, and `~0` idle GPU memory (swapchains and GPU textures are explicitly released upon dismissal).
- **Skewed Parallelogram Carousel:** Borderless per-pixel transparent overlay centered on the active monitor displaying 7 slanted cards (`15°` default) with **100% upright aspect-fill images** (geometric `ID2D1PathGeometry` clipping — never distorted/skewed pixels), enlarged active center card with soft rounded shadow, and smooth damped spring scrolling.
- **Floating Pill Bar (Search + Color Filter):** Real-time filename & subfolder tag search (`/` or `Ctrl+F`) combined with 10 dominant-color swatches (`All`, `Red`, `Orange`, `Yellow`, `Green`, `Cyan`, `Blue`, `Purple`, `Pink`, `Monochrome`).
- **Hyprland-Style Custom Transitions (Windows 11 24H2/26H2 & `Win+D` Safe):** GPU-accelerated **Circle Wipe** (feathered radial reveal from cursor/center/random), `Fade`, `WipeLeft`, `WipeRight`, or `None` with smart desktop-aware Z-order (`transition_layer = "auto"` stays above raised `Progman` during `Win+D` Show Desktop while staying strictly below Taskbar/custom docks) and pixel-parity atomic handoff to Windows COM `IDesktopWallpaper` — **zero `WorkerW` (`0x052C`) hacks**.
- **Anti-Cheat Safe Shortcuts:** Uses official Win32 `RegisterHotKey` with `MOD_NOREPEAT` (**zero `WH_KEYBOARD_LL` hooks**) plus a toggleable **Fullscreen Game Guard** (`SHQueryUserNotificationState`).
- **Smart Library & `_Inbox` Auto-Ingest:** Recursive multi-folder library (default `D:\Wallpapers`, subfolder names become automatic tags) + dedicated `D:\Wallpapers\_Inbox` watcher that debounces downloads, validates min resolution, deduplicates via `blake3`, converts `.webp`/`.jfif`/`.bmp` into Windows-safe `.jpg`/`.png` atomically, and preserves valid `.jpg`/`.png` byte-for-byte.

---

## Default Keyboard Shortcuts

| Context | Shortcut | Action |
| :--- | :--- | :--- |
| **Global (OS-wide)** | **`Alt + Shift + W`** *(fallback: **`Alt + Shift + P`**)* | Open / close wallpaper picker on cursor monitor |
| **Browse Mode** | `←` / `→`, `A` / `D`, `H` / `L`, `Mouse Wheel` | Previous / next wallpaper |
| **Browse Mode** | `Shift + ←/→`, `PgUp` / `PgDn`, `Home` / `End` | Jump ±5 / first / last |
| **Browse Mode** | `Enter` / Left-Click center card | Apply to active monitor with transition |
| **Browse Mode** | `Shift + Enter` | Apply to all monitors |
| **Browse Mode** | `Space` | Live preview without closing (`Esc` restores original) |
| **Browse Mode** | `Tab` / `Shift + Tab` / `0–9` | Cycle or select color swatch (`0` = All) |
| **Browse Mode** | `R` | Jump to random wallpaper |
| **Browse Mode** | `/` or `Ctrl + F` or Click Search Box | Enter Search Mode |
| **Search Mode** | Type / `Backspace` / `←` / `→` / `Enter` / `Esc` | Live filter, navigate, apply, or clear & exit search |

---

## Configuration

On first launch, `config.toml` is created automatically in `%LOCALAPPDATA%\WinQuickPaper\config.toml` (or `.\data\config.toml` if an empty `portable.flag` file is placed next to `winquickpaper.exe`):

```toml
[general]
hotkey = "Alt+Shift+W"
fallback_hotkey = "Alt+Shift+P"
pause_in_fullscreen = true
autostart = false

[library]
dirs = ["D:\\Wallpapers"]
recursive = true

[inbox]
enabled = true
dir = "D:\\Wallpapers\\_Inbox"
target_format = "auto"        # "auto" | "jpg" | "png"
jpeg_quality = 95
min_width = 1280
min_height = 720
organize_mode = "flat"        # "flat" | "aspect_ratio"
keep_originals = false

[ui]
visible_cards = 7             # 5 | 7 | 9
skew_deg = 15.0               # 10.0 .. 22.0
wrap_around = true
show_counter = true

[wallpaper]
position = "fill"             # "fill" | "fit" | "stretch" | "center" | "span"
transition = "circle_wipe"    # "circle_wipe" | "fade" | "wipe_left" | "wipe_right" | "none"
transition_layer = "auto"     # "auto" | "topmost" | "behind_windows"
transition_ms = 520
transition_origin = "cursor"  # "cursor" | "center" | "random"
feather_px = 48.0
```

---

## Building from Source (Windows x64 MSVC)

Requirements: Rust stable (`x86_64-pc-windows-msvc`) and Windows 10/11 SDK (`rc.exe`).

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Output binary: `target\release\winquickpaper.exe`.

---

## Project Documentation & Governance

| Document | Purpose |
| :--- | :--- |
| [`AGENTS.md`](./AGENTS.md) | Engineering constitution, safety rules, & **`main` branch governance** (only Lead Architect commits/pushes to `main`) |
| [`PRD.md`](./PRD.md) | Product requirements, UX flows, shortcuts, & acceptance criteria |
| [`DESIGN.md`](./DESIGN.md) | Direct3D11/Direct2D1/DirectComposition architecture & algorithms |
| [`TASKS.md`](./TASKS.md) | Phased implementation milestones & verification gates |
| [`AUDIT_CHECKLIST.md`](./AUDIT_CHECKLIST.md) | Objective review & audit rubric |
| [`EXECUTION_REPORT.md`](./EXECUTION_REPORT.md) | Build, test, and audit verification record |
| [`PROMPT_MASTER.md`](./PROMPT_MASTER.md) | Master execution brief for contributor agents |
