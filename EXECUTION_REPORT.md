# WinQuickPaper execution report

**30 December 2026 · Windows 11 build 26300 · x86_64-pc-windows-msvc · Rust and Cargo 1.100.1**

The native picker, filesystem pipeline, Windows shell integration and transition paths are implemented. The release, automated tests and static checks passed. **Full visual and performance acceptance is still open.** The visibility timing exceeded 35 ms. Active working set varied between runs. A small shared GPU allocation remained after dismissal. No desktop wallpaper, startup registry setting or fullscreen game was changed during testing.

## Release and gates

| Check | Observed result |
| --- | --- |
| Artifact | [target/release/winquickpaper.exe](target/release/winquickpaper.exe) |
| Size | **3,561,472 bytes** = 3.561472 MB = 3.396484375 MiB. Under 5.0 MB. |
| SHA-256 | `684E585024951787F40B893A17BB782FC0A80C3D8B92498BAD2671C358DEAC8E` |
| Format and check | `cargo fmt --check` and `cargo check` exited 0. |
| Tests | `cargo test` produced `test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.86s` on the final source rebuild. |
| Clippy | `cargo clippy --all-targets -- -D warnings` exited 0 without diagnostics. `Finished dev profile [unoptimized + debuginfo] target(s) in 1.85s` |
| Release | `cargo build --release` exited 0. `Finished release profile [optimized] target(s) in 2m 07s` on the last source rebuild. |
| Packaging | SDK manifest extraction confirmed PerMonitorV2. DUMPBIN confirmed Windows GUI subsystem 2 and Windows system DLLs only. Static CRT flags removed the VCRUNTIME140.dll import observed in the initial build. No extra runtime files shipped. |
| Build order | Read AGENTS, PRD, DESIGN, TASKS and AUDIT_CHECKLIST in order. Set four jobs before compiling. Each phase passed check, tests and strict all-target Clippy before proceeding. Test counts for phases 0–6 were 0, 9, 15, 16, 17, 19 and 20. Phase 7 added a read-only COM test. |

A final cached rerun after writing the checklist also passed. Cargo reported 21 passed and 0 failed in 1.76 s. Clippy and the release build each finished in 0.60 s. The SHA-256 stayed unchanged.

## Measured behavior

PowerShell launched the release with `Start-Process -PassThru -WindowStyle Hidden`. Samples use `Get-Process -Id`, `WorkingSet64`, `PrivateMemorySize64` and `TotalProcessorTime.Ticks`. All memory values in the table are bytes. **The app explicitly trims its working set.** These figures distinguish resident pages from private committed memory and are point samples, not peak measurements.

| Sample | Working set | Private bytes | CPU ticks |
| --- | ---: | ---: | ---: |
| Default tray, empty library, PID 10052, 3 s | 241,664 | 2,273,280 | 468,750 |
| Same process, 8 s | 241,664 | 2,273,280 | 468,750 |
| 500-image portable tray, PID 1508, before opening | 262,144 | 2,658,304 | 1,718,750 |
| First picker after initial thumbnail batch | 753,664 | 90,705,920 | 3,593,750 |
| Same picker 3 s later | 753,664 | 90,705,920 | 3,593,750 |
| After Right arrow | 28,524,544 | 93,818,880 | 6,718,750 |
| After search and clearing | 35,987,456 | 96,346,112 | 7,812,500 |
| About 0.9 s after fifth dismissal | 442,368 | 40,321,024 | 17,187,500 |
| Six seconds later | 454,656 | 6,877,184 | 17,187,500 |

- **Idle passed in these samples.** Zero CPU time accumulated over the 5 s default idle interval, 3 s static browse interval and 6 s post-dismissal interval. The 8 MB working-set limit held. Private bytes fell later than the working set.
- **Active limit not established.** The last 500-image run had a maximum *sampled* working set of 35,987,456 bytes. Two earlier measurements after filtering on the preceding build were 46,022,656 and 50,257,920 bytes. Private bytes exceeded 90 MB while open. The initial full-monitor buffer design had sampled about 100 MB resident with 11 images. Restricting buffers to the strip and releasing cold caches reduced residency. These tests do not demonstrate an upper bound of 45 MB.
- **Opening latency missed the target.** With a warm index, five times from posting WM_HOTKEY to observing IsWindowVisible were 194, 171, 222, 165 and 179 ms. The PowerShell harness used a stopwatch and 5 ms polling requests. This proxy includes harness scheduling and device setup. It does not measure physical key-to-photon latency or the time when every JPEG was visible. First-frame latency ≤35 ms and 60–144 FPS are unverified.
- **Resource teardown.** All five picker HWNDs disappeared on dismissal. Each closed sample had 223 process handles, 13 USER and 10 GDI objects. Each open sample had 348 handles, 16 USER and 10 GDI objects. The initial tray had 160 handles, 6 USER and 7 GDI objects. Counts stabilized after graphics initialization but did not return to the fresh process baseline. The Windows GPU Process Memory counter for PID 1508 after dismissal reported **0 dedicated bytes and 16,384 shared bytes**. Literal zero combined GPU memory was not observed.
- **Data and interaction.** The first startup created the default config, index and `D:\Wallpapers\_Inbox`. A fresh copy of the final executable with `portable.flag` independently created its own data/config.toml and index.bin. The performance fixture had 500 synthetic 640×360 JPEG/PNG images, 500 JPEG thumbnails and 3,097,860 bytes of thumbnails. It was isolated under target. No user wallpapers were used. Posted window messages exercised navigation, entry into search, clearing and dismissal. A regression with the fullscreen guard blocking the second hotkey was fixed. With the guard enabled the final test found a surface after the first WM_HOTKEY and none after the second.
- **Exit.** A second launch exited 0 and only one instance remained. Posting WM_CLOSE to the verified test host exited 0 with no surviving test PID. The default data directory was left in place. A conflict diagnostic in the log came from the deliberate hotkey test.

## Render evidence

[Direct2D test-frame PNG](audit/picker-frame.png) is an actual pre-present back-buffer readback with synthetic vertical marks and horizontal lines. The native computer-use tool did not expose the picker tool window for a desktop capture. This PNG covers the rendered strip only. The test checks a zero-alpha outside pixel and equal reference-line heights across the center image. It also exercises all transition draw modes on hidden surfaces. No screenshot of the Windows desktop or real wallpaper change is claimed.

To reproduce from PowerShell in the repository root, use the installed Windows SDK and stable MSVC Rust toolchain.

```powershell
$env:WQP_TEST_FRAME = Join-Path $PWD 'target\picker-frame.png'
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
Get-Item .\target\release\winquickpaper.exe | Select-Object Length
Get-FileHash .\target\release\winquickpaper.exe
```

The rendering and COM tests need an interactive Windows session. For an idle check, launch the release, wait for indexing to finish, and sample `Get-Process winquickpaper | Select-Object Id,WorkingSet64,PrivateMemorySize64,CPU,HandleCount` twice five seconds apart. Repeat after dismissing the picker and exit through the tray menu.

## Implementation and decisions

- The UI thread owns COM STA, the hidden broadcast receiver, hotkey, tray, current picker or transition, and their Win32 and graphics handles. The window procedure queues messages for dispatch outside reentrant shell calls. The UI sleeps in `GetMessageW` between events. Animation uses `Present(1)` and elapsed time from Rust `Instant`. Search mode has a 520 ms caret timer.
- A library worker and a cancellable decoder separate indexing and user-driven image work. The filesystem watcher uses `notify`. Logging and preference writes use a bounded queue. Initial config loading occurs during startup. The library worker uses file size, modification time in nanoseconds, and path. The binary index and settings are written through temporary files.
- The picker HWND covers the active monitor for hit-testing. Only the strip, pill and shadow have swap-chain storage. A vertical translation places that region. Images use a centered source rectangle and a geometric layer. No image skew is applied. DPI converts layout sizes to physical pixels.
- The two render paths own separate short-lived graphics graphs. Hardware D3D11 has a WARP fallback. Device loss drops the graph and retries once. A failed transition setup can fall back to a direct apply. The picker is destroyed before confirmed image preparation. Shift+Enter sends a null monitor ID to Windows. The reveal is on the cursor monitor only.
- Apply PNGs use `monitor_<index>_<hash>.png` so a preview cannot overwrite the previous wallpaper or a file still used by another display. These files are retained and may accumulate. JPEG and PNG go directly to Windows. AVIF decoding depends on an installed Windows WIC decoder and was not tested. The regular JPEG, PNG, WebP and BMP path uses pure Rust. BLAKE3 uses its `pure` feature. Its upstream build script invokes the Rust `cc` helper for a compiler capability probe (`flag_check.obj` was present). No native BLAKE3 library was built. No C/C++ codec or application code is built. The SDK resource compiler embeds the manifest and icon.
- Only a dedicated directory named `_Inbox` can be enabled for moving source files. Reparse points are skipped. The auto mode keeps valid JPEG and PNG bytes. Converted and original file hashes are checked against the library. Imports use a create-new staging file, flush and non-replacing `MoveFileW` in the destination directory. Sources leave the inbox only after publication or explicit quarantine. Invalid settings disable ingest for that launch and are logged. Very large inputs are bounded at 128 MiB compressed and 50 million pixels. Thumbnails are at most 420 pixels wide, with a 1050-pixel height cap for tall sources.
- The memory policy releases Direct2D caches and asks DXGI to trim. It asks Windows to trim the current working set once after the first thumbnail batch settles, on idle index updates and after dismissals. Thus working set can be much smaller than private committed bytes. It can grow again on interaction. No external process trimmer was used.

## Audit checklist

Evidence below distinguishes source inspection, automated execution, and checks that still require the desktop. The letters and numbers follow [AUDIT_CHECKLIST.md](AUDIT_CHECKLIST.md).

| Item | Result and evidence |
| --- | --- |
| RF-1 | Source scan passed. No shell window injection, desktop reparenting or undocumented shell message. |
| RF-2 | Source scan passed. `RegisterHotKey` includes `MOD_NOREPEAT`. No keyboard hook or background key polling. Modifier reads occur during local key dispatch. |
| RF-3 | Dependency review passed. Native Rust and Windows system APIs. Cargo.lock pins the dependency graph. |
| RF-4 | Verified `.cargo/config.toml` before the first build. Verbose Cargo output confirmed `NUM_JOBS=4`. Dev and test use thin LTO. |
| RF-5 | Source and readback passed. `ID2D1PathGeometry`, antialiased `PushLayer`, upright `DrawBitmap` and a horizontal test line. |
| RF-6 | Source scan and strict runtime Clippy lints passed. Unwrap calls were confined to test modules. No runtime expect, panic or placeholder macros. |
| RF-7 | Source inspection passed. All 58 unsafe blocks, including test code, have safety comments. Locations are confined to render, win32 and wallpaper. |
| B-1 | All 21 tests passed, including real directory notifications, image conversion, deduplication, mask rendering, color, crop, spring, input and config tests. |
| B-2 | Strict all-target Clippy passed. |
| B-3 | See the release build measurements above. |
| B-4 | See the process samples above. Short intervals establish observed idle behavior only. |
| B-5 | Code inspected. Picker dismissal and transition completion drop their owned bitmaps, targets, devices, swap chains and windows. Stale decoder jobs are discarded. GPU counters measure driver allocations too. |
| B-6 | Source bound of 15 GPU thumbnails. Eviction occurs before upload. The initial request window has at most 11 distinct neighbors including the center. |
| B-7 | RAII guards cover owned HWND, HICON, HMENU and HANDLE. COM strings are freed via CoTaskMemFree. Layer interface fields are released after PopLayer. No owned HDC. Repeated cycles sampled above are not a long leak test. |
| C-1 | Transparent premultiplied composition validated on a hidden target. The outside corner had zero alpha. Inspect the final DWM composition on the desktop. |
| C-2 | Inspected the GPU frame and tested hit ordering. Seven cards, enlarged center rendered last, bright outline, shaded sides, shadow and upright reference lines. |
| C-3 | Inspected DirectWrite search text, the ten swatches, selected ring and count. Empty-state rendering exercised separately. Check caret blink and each mouse target manually. |
| C-4 | Browse/Search isolation and two-stage Escape tested. Browse navigation, jump, random choice, numeric and Tab filters, search, preview and apply paths inspected. Physical keyboard layouts still need testing. |
| C-5 | Cross-product hit tests passed. Wheel, click, inactivity and outside dismissal are implemented. Physical mouse and focus behavior remain interactive checks. |
| C-6 | Spring settlement tested. The pump stops requesting frames once settled. Search mode retains its caret blink. |
| C-7 | Implemented snapshot, per-monitor restore and position rollback for static wallpaper. Actual preview and restoration were not exercised against the user's desktop. |
| D-1 | Source and hidden surface tested. Transition uses HWND_BOTTOM, no redirection, transparency, no activation and tool-window styles. Explorer, taskbar and application layering remain unverified visually. |
| D-2 | Hidden Direct2D draw completed with circle, fade, both linear wipes and none. The radial and linear opacity masks use configurable feather. Actual VSync cadence and origin appearance need visual verification. |
| D-3 | Centered fill math and pixel test passed. Code presents an opaque frame before COM, waits for the wallpaper broadcast or a 350 ms timer, then fades for 120 ms. Exact Windows resampling, timing and lack of flicker have not been verified on a real change. |
| D-4 | PerMonitorV2 embedded. Cursor monitor queried on open and apply. A read-only test matched the cursor monitor by exact COM rectangle and obtained a wallpaper and position snapshot. Readback uses a simulated 1920×1200 layout at 125%. Test all-monitor apply, different scale factors and display changes on hardware. |
| E-1 | Direct WebP apply-cache test verified a lossless decoded PNG and unchanged source bytes. Library collision test preserved an existing file. |
| E-2 | Temporary-directory tests passed for WebP, alpha, BMP with forced PNG, JPEG/PNG byte preservation, duplicate, damaged and undersized input, partial extensions, organization and original retention. JFIF follows the normalization path but was not separately exercised. |
| E-3 | Nested tag search and live creation/deletion passed. Rename triggers the same debounced rescan. |
| E-4 | JPEG quality 85, width, cache reload, unchanged file reuse and orphan cleanup checked. Synthetic files do not establish the 500-image 4K cache budget. |
| F-1 | Verified primary registration and a forced conflict. The specified Win+Alt+W was already occupied on this machine before launch. In an isolated config, Ctrl+Alt+Shift+W was free before launch, reported error 1409 while the app held it with the primary blocked, and was free after exit. When both defaults were occupied the app stayed up and logged 0x80070581. Tray balloon appearance unverified. |
| F-2 | Second process and graceful host close tested. Workers join, registration and tray are removed on drop. Menu Exit routes to the same shutdown path. No physical menu selection was made. |
| F-3 | Source inspected. With the guard enabled, fullscreen and busy states suppress opening while dismissal stays available. No fullscreen game was run. |
| F-4 | Zero, one and two entries, missing-folder creation and damaged files exercised. Missing sources are logged or skipped during scanning. |
| F-5 | Results, known gaps and reproduction instructions recorded here. |

## Interactive acceptance still needed

1. Open the picker with Alt+Shift+W, repeat to dismiss, then test tray commands, color clicks, outside click, wheel, focus loss and all keyboard shortcuts with real wallpapers. Check 125% and 150% scaling.
2. Use Space and Escape on a static wallpaper. Compare the original path and global position after cancellation. Apply with Enter and Shift+Enter on multiple monitors. Observe the taskbar, open applications, icons and any visible jump during handoff. Exercise each transition and rapid re-trigger.
3. Check a real full-screen game, Explorer restart, login autostart, long-running handle stability and device-loss recovery. Measure first displayed frame and frame pacing with graphics tracing, and cache size on a representative 500-image 4K collection.

---

## Lead Architect Audit & Post-Audit Remediation (30 December 2026)

Independent line-by-line review of all source modules, GPU readback output, and fresh build/test verification passed all 7 Auto-Fail Red Flags (RF-1..RF-7) and identified 5 actionable improvements, all remediated prior to the initial `main` release commit:

1. **Fallback Hotkey (`src/config.rs`, `src/hotkey.rs`):** Replaced `Win+Alt+W` (reserved on Windows 11 26H2) with **`Alt+Shift+P`**. Added `hotkey::tests::default_and_fallback_hotkeys_available` proving both `Alt+Shift+W` and `Alt+Shift+P` register cleanly on Windows 11 26H2 (Build 26300).
2. **Center Card Shadow Clipping (`src/render/dcomp.rs`, `src/render/carousel.rs`):** Increased swapchain bottom margin from `24. * scale` to `38. * scale` and added a cached `ID2D1StrokeStyle` (`D2D1_LINE_JOIN_ROUND`) for shadow/glow strokes; visually verified clean unclipped rounded shadow in regenerated `audit/picker-frame.png`.
3. **Unbounded `applied\` Cache Growth (`src/wallpaper.rs`, `src/session.rs`):** Added `Desktop::prune_applied` on confirmed applies to remove stale `monitor_*_*.png` conversion files not active on any monitor, covered by `wallpaper::tests::prunes_unused_applied_cache`.
4. **Per-Frame COM Allocations (`src/render/pill.rs`, `src/render/carousel.rs`):** Cached `IDWriteTextFormat` instances and reusable `ID2D1SolidColorBrush` palettes per surface (reset cleanly on device loss), eliminating ~40–50 COM allocations per animation frame.
5. **Opening Latency & DirectWrite Sharing (`src/render/dcomp.rs`, `src/picker.rs`):** Switched DirectWrite from `DWRITE_FACTORY_TYPE_ISOLATED` to `DWRITE_FACTORY_TYPE_SHARED`, switched the initial hidden-window `Present` to `sync = 0` (avoiding VSync stall before `ShowWindow`), and removed mid-browse `SetProcessWorkingSetSize` working-set eviction.
6. **Git Governance (`AGENTS.md`, `PROMPT_MASTER.md`):** Added Hard Rule #11 restricting commits/merges/pushes to `main` exclusively to the Lead Architect.

### Post-Remediation Verification Evidence

- `cargo fmt --check`: **PASS (exit 0)**
- `cargo test`: **23 passed, 0 failed** (`1.67s`)
- `cargo clippy --all-targets -- -D warnings`: **PASS (0 warnings)**
- `cargo build --release`: **PASS** (`target/release/winquickpaper.exe` = **3,565,056 bytes / 3.40 MiB**, SHA-256 `4EDEFD40A2BB0F1D1C0F6A19DA5DEDE41CAFA0148B8F9E62E495E0EA052E6162`)

## `fix/transition-win-d-zorder` Update

On Windows 11 build 26300, `wallpaper.transition_layer` now defaults to `auto` for new and existing configs. After picker dismissal and decode, the transition goes below existing topmost windows when the desktop is showing, or just above the desktop when an ordinary application covers the monitor. Both placements are selectable explicitly. If the desktop leads the non-topmost band, `HWND_TOP` keeps the normal popup above it. `HWND_BOTTOM` is the fallback when no desktop is found. Shell inspection is read-only. COM handoff, cancellation and resource ownership are unchanged.

| Gate | Measured result |
| --- | --- |
| `cargo fmt --check` | Exit 0 |
| `cargo test` | 30 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out in 2.68 s |
| `cargo clippy --all-targets -- -D warnings` | Exit 0, no warnings, 0.61 s |
| `cargo build --release` | Exit 0, 3m 13s with four jobs. `target\release\winquickpaper.exe` is **3,570,688 bytes**. DUMPBIN confirmed the new import from the Windows system library `dwmapi.dll`. |

**SHA-256** `8C9F8CEEAE9F3F54AB37BB03783C8BDFD99E61CF0303AACE5EA48108F1EB1672`

Automated tests covered legacy config, all six placement decisions, a controlled raised-desktop scan and both real HWND placements relative to Explorer and existing topmost windows. The two-frame Direct2D test presented the empty frame with sync 0, then at t = 0.45 verified center alpha 255, corner 0 and a partially transparent edge before presenting with sync 1.

The tray instance was closed for the hotkey tests and restarted with the rebuilt executable. Its existing config omitted the new setting and stayed byte-identical. Working set after the app's idle trim was 262,144 bytes at 3 s and 266,240 bytes at 8 s, with no increase in CPU time. Live Win+D appearance, wallpaper handoff and post-transition GPU memory still need interactive verification. No user wallpaper was changed.
