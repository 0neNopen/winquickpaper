# AGENTS.md — Engineering Constitution for WinQuickPaper

> **Mandatory Reading:** Every AI agent or contributor working on this repository MUST read and obey every rule in this file before writing a single line of code. Violations of **Hard Rules** result in an automatic audit failure.

---

## 1. Host & Target Environment (Verified)

- **Target OS:** Windows 10 (1903+) & Windows 11 (verified host: **Windows 11 Home 26H2, Build `26300` x86_64**).
- **Host Hardware Profile:** Intel Core i5-1335U (12 logical threads), Intel Iris Xe Graphics (integrated shared VRAM), **8 GB Total System RAM** (tight memory headroom), `1920x1200` (16:10, HiDPI).
- **Rust Toolchain:** `stable-x86_64-pc-windows-msvc` (`rustc 1.100+`, `cargo`), Rust `edition = "2021"` (chosen for maximum Win32 FFI & macro ergonomics across tooling).
- **Project Path:** `D:\winquickpaper`

---

## 2. Hard Rules (Zero Exceptions — Auto-Fail Audit If Violated)

1. **NO `WorkerW` Desktop Injection Hacks:**
   - **FORBIDDEN:** Sending undocumented `0x052C` to `Progman` or reparenting windows into `WorkerW` behind `SHELLDLL_DefView`. Windows 11 24H2/26H2 changed desktop layering and breaks `WorkerW` hacks.
   - **REQUIRED:** Custom transitions MUST render in an `HWND_BOTTOM` DirectComposition window (`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) and hand off atomically to the official COM `IDesktopWallpaper` interface.

2. **NO Low-Level Keyboard Hooks (`WH_KEYBOARD_LL`):**
   - **FORBIDDEN:** `SetWindowsHookExW(WH_KEYBOARD_LL, ...)` or polling `GetAsyncKeyState` in a background loop. Low-level hooks trigger antivirus heuristics, add global input latency, and conflict with kernel game anti-cheats present on the host.
   - **REQUIRED:** Global hotkey registration MUST use Win32 `RegisterHotKey` (`WM_HOTKEY`) ONLY.

3. **NO Bloated UI/Web Runtimes:**
   - **FORBIDDEN:** Electron, Tauri/WebView2, Python, GTK4, Qt, CEF, or heavy multi-hundred-crate GPU frameworks (`wgpu`, `iced`, `slint`) unless explicitly approved by the architect.
   - **REQUIRED:** Native Rust + Win32 + Direct3D 11 + Direct2D 1 + DirectComposition + DirectWrite via the official `windows` crate (enabling ONLY the exact Win32 features needed).

4. **8 GB RAM Build Guard (MANDATORY in Phase 0):**
   - The host laptop has 8 GB RAM and 12 logical CPUs. Default parallel compilation can OOM or freeze the system.
   - **REQUIRED:** Create `.cargo/config.toml` in Phase 0 with `[build] jobs = 4`. Use `lto = "thin"` for dev/test checks and enable full size optimization (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`) under `[profile.release]` ONLY.

5. **NEVER Skew Bitmap Pixels (Geometric Clip Only!):**
   - In the parallelogram carousel, wallpaper images MUST remain **100% upright** (horizontal horizons, undistorted aspect ratio via center-crop / Aspect-Fill).
   - **REQUIRED:** Slant ONLY the card shape by clipping with an `ID2D1PathGeometry` parallelogram polygon (`PushLayer` with `geometricMask` for smooth antialiasing). NEVER apply a skew matrix to the image bitmap itself.

6. **Strict Memory & Resource Lifecycle (Idle ≤ 5 MB RAM / 0 MB VRAM):**
   - While minimized/hidden in the System Tray, the process MUST consume `≤ 5–8 MB` working set RAM and `0%` CPU / `0` GPU swapchains.
   - **REQUIRED:** Destroy/release carousel GPU textures, D2D bitmaps, and swapchain surfaces upon overlay dismissal (or keep strictly an LRU budget of `≤ 15` small thumbnail bitmaps only while visible, dropping all GPU surfaces on dismiss). Release the transition window & full-res bitmap immediately after `IDesktopWallpaper` handoff completes.

7. **Safe Wallpaper Storage & Non-Destructive Handling:**
   - **FORBIDDEN:** Silently deleting, overwriting, or modifying user wallpapers inside normal library folders (`library_dirs`).
   - **REQUIRED:** Format auto-conversion and moving happen ONLY inside the dedicated `_Inbox` folder (when `inbox.enabled = true`) using atomic writes (`write .tmp` → `rename`). If a `.webp`/`.avif` file lives directly in a library folder, transparently export a Windows-safe `.png` into `%LOCALAPPDATA%\WinQuickPaper\applied\` right before calling `IDesktopWallpaper::SetWallpaper`.

8. **Zero Panics / Zero `.unwrap()` in Runtime Code:**
   - **FORBIDDEN:** `.unwrap()`, `.expect()`, or `panic!()` in runtime code paths (only permitted inside `#[cfg(test)]`).
   - **REQUIRED:** Use structured error handling (`anyhow::Result` or `thiserror`), write diagnostics to a size-capped log file (`%LOCALAPPDATA%\WinQuickPaper\logs\winquickpaper.log`, max 2 MB rotation), and gracefully recover from corrupt images, missing folders, or hotkey registration conflicts (`ERROR_HOTKEY_ALREADY_REGISTERED` / `1409`).

9. **Strict `unsafe` Hygiene:**
   - Isolate Win32/COM FFI inside dedicated modules (`src/win32/`, `src/render/`, `src/wallpaper.rs`).
   - Every `unsafe` block MUST have a concise `// SAFETY: ...` comment stating the invariants that make it sound.
   - Wrap raw Win32 handles (`HWND`, `HICON`, `HMENU`, `HANDLE`, `HDC`) in RAII guard structs implementing `Drop` so handles NEVER leak across repeated open/close cycles.

10. **HiDPI & Multi-Monitor Correctness:**
    - Set `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` at process startup (and via embedded Windows application manifest if included).
    - Always query the active monitor from current cursor position (`GetCursorPos` + `MonitorFromPoint`) when spawning the carousel and applying the wallpaper.

11. **Git & `main` Branch Governance (STRICT — Auto-Fail If Violated):**
    - **ONLY the Lead Architect (Antigravity)** is authorized to commit to, merge into, or push to branch `main`.
    - **FORBIDDEN for Executing AIs:** Running `git commit` while on `main`, `git merge` into `main`, `git push` to `main`, or bypassing/editing local `.git/hooks/` guards.
    - **REQUIRED for Executing AIs:** Always work on a dedicated branch (`git checkout -b feat/<name>` or `fix/<name>`), commit only to that working branch, and hand off for Lead Architect audit and merge into `main`.

---

## 3. Repository & Module Layout

Keep modules clean, focused, and under ~450 LOC each. Do NOT dump everything into `main.rs`.

```text
D:\winquickpaper\
├── .cargo/config.toml        # jobs = 4 (8 GB RAM build guard)
├── Cargo.toml                # Minimal pinned dependencies & release profile
├── build.rs                  # Optional: embed app manifest (PerMonitorV2 DPI + visual styles) & icon
├── src/
│   ├── main.rs               # Entrypoint (#![windows_subsystem = "windows"]), single-instance mutex, logging, orchestrator
│   ├── config.rs             # TOML config load/save/defaults, keybind parsing, validation
│   ├── model.rs              # WallpaperEntry, ColorBucket, FilterState, TransitionKind, AppEvent
│   ├── color.rs              # Fast OKLab/HSV dominant color extraction & swatch classification
│   ├── indexer.rs            # Multi-dir recursive scanner, thumbnail WebP/JPEG generator, binary cache index
│   ├── ingest.rs             # Optional _Inbox watcher, debounce, min-res check, blake3 dedup, format normalization
│   ├── filter.rs             # Pure search + color filter + carousel index math & unit tests
│   ├── spring.rs             # Pure damped spring physics & easing math (carousel scroll + circle wipe)
│   ├── wallpaper.rs          # COM IDesktopWallpaper wrapper, multi-monitor lookup, .webp->.png apply cache
│   ├── hotkey.rs             # RegisterHotKey manager, conflict fallback, keybind parser
│   ├── tray.rs               # Win32 Shell_NotifyIconW system tray, context menu, balloon notifications
│   ├── win32/
│   │   ├── mod.rs            # RAII handle guards, monitor/DPI helpers, fullscreen guard (SHQueryUserNotificationState)
│   │   └── window.rs         # Win32 window classes, message loop dispatch, WM_HOTKEY / WM_SETTINGCHANGE / tray messages
│   └── render/
│       ├── mod.rs            # Shared D3D11 + D2D1 + DirectComposition + DirectWrite device context manager
│       ├── dcomp.rs          # Per-pixel alpha DirectComposition surface & swapchain lifecycle
│       ├── carousel.rs       # Parallelogram path geometry, upright aspect-fill clipping, center card highlight, hit-testing
│       ├── pill.rs           # Floating pill bar (search box text rendering, caret, color swatch buttons, reset button)
│       └── transition.rs     # HWND_BOTTOM Circle Wipe (radial gradient opacity mask) + Fade + Wipe + zero-flicker handoff
└── EXECUTION_REPORT.md       # Generated by executing AI upon completion for final audit
```

---

## 4. Coding & Verification Workflow

1. **Follow `TASKS.md` strictly in order (Phase 0 → Phase 7).** Do NOT skip phases or bundle unverified phases together.
2. **Compile continuously:** Run `cargo check` after every new module or significant edit. Never write > 300 lines without compiling.
3. **Verify crate APIs from real sources:** Never guess `windows` crate signatures from outdated memory. Check compiler diagnostics or `cargo doc --no-deps` when binding Win32/COM calls.
4. **Unit test all pure modules:** `color.rs`, `filter.rs`, `spring.rs`, `config.rs`, `ingest.rs`, `indexer.rs` (crop math, color bucketing, search filtering, deduplication, format conversion) MUST have deterministic unit tests runnable via `cargo test`.
5. **Pre-handoff Quality Gates (ALL must pass before finishing):**
   - `cargo test` → 0 failures
   - `cargo clippy --all-targets -- -D warnings` → 0 warnings
   - `cargo build --release` → builds cleanly with `jobs = 4`, binary size recorded
   - Smoke-test launch & runtime checks documented honestly in `EXECUTION_REPORT.md` (distinguishing automated checks from interactive visual checks).

---

## 5. Out of Scope for v1 (Do NOT Gold-Plate)

Do NOT spend time adding unrequested features that bloat binary size or complexity:
- ❌ Video / animated / live wallpapers (MP4/WebM/HTML)
- ❌ Windows accent color / terminal theme patching (`pywal`/`matugen`)
- ❌ Cloud wallpaper downloading / Wallhaven API scraping
- ❌ Full GUI settings window (v1 uses clean `config.toml` + Tray menu "Open Config / Open Wallpapers / Reload Index / Toggle Autostart / Toggle Fullscreen Guard")
- ❌ Custom installer (v1 is a clean standalone portable `.exe`)
