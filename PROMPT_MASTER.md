# PROMPT_MASTER.md — Master Execution Brief for WinQuickPaper

Salin dan berikan seluruh prompt di bawah garis pemisah ini kepada AI eksekutor (dengan working directory diarahkan ke **`D:\winquickpaper`**).

---

You are the **Principal Windows Systems & Rust Implementation Engineer** assigned to build **WinQuickPaper** inside `D:\winquickpaper`.

Before writing ANY code or running Cargo commands, you MUST read all specification documents already prepared in `D:\winquickpaper` in this exact order:
1. `AGENTS.md` (Engineering Constitution — **contains Hard Rules; violating any Hard Rule is an automatic audit failure**)
2. `PRD.md` (Product Requirements, UX, Keyboard Shortcuts, Wallpaper Storage & `_Inbox` Pipeline, Acceptance Criteria)
3. `DESIGN.md` (Technical Architecture: Win32 + Direct3D11 + Direct2D1 + DirectComposition, Upright Parallelogram Geometry, Zero-Flicker `HWND_BOTTOM` Circle Wipe, Color Engine, Config Schema)
4. `TASKS.md` (Phased Implementation Plan from Phase 0 to Phase 7 with mandatory verification gates)
5. `AUDIT_CHECKLIST.md` (The exact objective rubric your final delivery will be audited against)

## Non-Negotiable Engineering Constraints (Quick Summary)
- **Workspace:** `D:\winquickpaper` on **Windows 11 26H2 (Build 26300, x86_64, 1920x1200, Intel Iris Xe, 8 GB RAM)** with `rustc` (`stable-x86_64-pc-windows-msvc`) already installed.
- **8 GB RAM Build Guard:** Immediately create `.cargo/config.toml` with `[build] jobs = 4` in Phase 0 before compiling anything so Cargo does not exhaust system RAM.
- **Pure Native Rust + Win32/D3D11/D2D1/DirectComposition ONLY:** Use the official `windows` crate with minimal features + pure-Rust lightweight crates (`image`, `fast_image_resize`, `blake3`, `serde`, `toml`, `postcard`, `notify`, `anyhow`, `thiserror`). NO Electron, NO Tauri/WebView2, NO GTK/Python/Qt, NO `wgpu`, NO C/C++ build dependencies.
- **ZERO `WorkerW` (`0x052C`) Hacks:** Custom Circle Wipe transition MUST use a DirectComposition `HWND_BOTTOM` window (`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) + pixel-parity `DWPOS_FILL` crop + atomic COM `IDesktopWallpaper` handoff + `WM_SETTINGCHANGE` wait + short fade-out.
- **ZERO Keyboard Hooks (`WH_KEYBOARD_LL`):** Global shortcut MUST use Win32 `RegisterHotKey` with `MOD_NOREPEAT` (`Alt+Shift+W` default, automatic fallback `Alt+Shift+P` on conflict error `1409`).
- **STRICT `main` Branch Protection:** You are **FORBIDDEN** from committing to, merging into, or pushing to `main` (and from bypassing/modifying `.git/hooks/`). Always create and work on a feature/fix branch (`git checkout -b feat/<name>` or `fix/<name>`); only the Lead Architect commits and pushes to `main`.
- **Upright Parallelogram Cards:** NEVER skew bitmap pixels. Clip upright center-cropped images using `ID2D1PathGeometry` + `PushLayer(geometricMask)` for crisp antialiased parallelogram edges, drawing the enlarged center card last on top with a luminous border and drop shadow.
- **Strict Memory Hygiene:** Target release binary **≤ 5 MB**, idle Tray RAM **≤ 8 MB (ideal ≤ 5 MB)**, **0 MB VRAM** when dismissed (explicitly drop swapchains, DirectComposition targets, and GPU bitmaps whenever the carousel closes or a transition completes; cap active carousel thumbnail cache to ≤ 15 GPU bitmaps).
- **Zero `.unwrap()` / `.expect()` / `panic!()` in Runtime Code:** Only allowed inside `#[cfg(test)]`. Every `unsafe` block must include a concise `// SAFETY:` comment explaining soundness invariants, and all Win32 handles must be RAII-wrapped.
- **Safe Wallpaper Storage & `_Inbox` Auto-Ingest:** Keep library directories (`D:\Wallpapers` default) strictly non-destructive; implement the debounced `D:\Wallpapers\_Inbox` watcher that ignores partial browser downloads, validates min resolution, deduplicates via `blake3`, normalizes `.webp`/`.jfif`/`.bmp` into Windows-native `.jpg`/`.png` atomically (`.tmp` → `rename`), and keeps valid `.jpg`/`.png` without re-encoding in `"auto"` mode. Also support transparent `.webp` → cached `.png` apply fallback for files placed directly in library folders.

## Execution Protocol
1. Execute `TASKS.md` **strictly phase by phase (Phase 0 through Phase 7)**.
2. After completing each phase, run its **Verification Gate** (`cargo check`, `cargo test`, `cargo clippy --all-targets -- -D warnings`) and fix every error or warning before advancing.
3. Verify `windows` crate APIs directly against compiler diagnostics / installed crate definitions rather than guessing outdated signatures.
4. Keep modules clean, focused, and well-tested (following the repository layout in `AGENTS.md`).
5. After Phase 7 completes, run the full final verification suite:
   - `cargo test`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo build --release`
   - Record exact `target\release\winquickpaper.exe` file size, verified smoke-test idle RAM measurement, and a candid item-by-item self-check against `AUDIT_CHECKLIST.md` in **`D:\winquickpaper\EXECUTION_REPORT.md`**.
6. Do NOT fabricate any check, screenshot, or metric. Clearly distinguish automated/verified checks from interactive desktop visual tests that the user and auditor will inspect.

Begin with **Phase 0** now.
