# TASKS.md — Phased Implementation Plan: WinQuickPaper

> **Execution Rule:** Kerjakan setiap fase secara berurutan (`Phase 0` → `Phase 7`). Jangan lanjut ke fase berikutnya sebelum **Verification Gate** fase berjalan lulus 100%.

---

## Phase 0 — Workspace & Build Guard Bootstrap
- [ ] Buat `.cargo/config.toml` dengan `[build] jobs = 4` (WAJIB untuk keamanan RAM 8 GB).
- [ ] Buat `Cargo.toml` (`name = "winquickpaper"`, `edition = "2021"`) dengan dependensi minimal sesuai `DESIGN.md` dan `[profile.release]` (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`).
- [ ] Buat `build.rs` + file manifest Windows (`assets/winquickpaper.manifest`) yang mendeklarasikan `dpiAwareness = PerMonitorV2` serta icon resource sederhana (`assets/icon.ico` yang digenerate secara programatis atau embedded).
- [ ] Buat kerangka modul kosong (`src/main.rs` dengan `#![windows_subsystem = "windows"]` untuk build release atau conditional, plus modul stub) yang bisa dikompilasi.
- **Verification Gate 0:**
  - `cargo check` lulus tanpa error.
  - Verifikasi `.cargo/config.toml` aktif dan tidak ada dependensi C/C++ atau crate terlarang (`wgpu`, `tauri`, `gtk`, dll.).

---

## Phase 1 — Core Pure Logic (Config, Model, Color Engine, Filter, Spring Math)
- [ ] Implementasikan `src/model.rs`: `WallpaperEntry`, `ColorBucket` (All + 9 kategori), `ColorMask(u16)`, `FilterState`, `InputMode` (`Browse` | `Search`), `TransitionKind`, `WallpaperPosition`, `OrganizeMode`.
- [ ] Implementasikan `src/config.rs`: load/save `config.toml` di `%LOCALAPPDATA%\WinQuickPaper\` (atau `.\data\` jika `portable.flag` ada), nilai default lengkap sesuai `DESIGN.md`, parser keybind (`"Alt+Shift+W"` → Win32 modifiers + VK code), serta sanitasi nilai (clamp `skew_deg`, validasi `visible_cards`).
- [ ] Implementasikan `src/color.rs`: ekstraksi warna dominan dari buffer RGB 32×32 ke HSV, bobot achromatic vs vibrant, `ColorMask` hingga 2 bucket dominan + primary RGB.
- [ ] Implementasikan `src/filter.rs`: filter gabungan Search (filename + subfolder tags, case-insensitive) AND ColorMask, wrap-around index math, edge case 0/1/2 wallpaper, aspect-fill center-crop rect math (dipakai bersama oleh carousel & transition!).
- [ ] Implementasikan `src/spring.rs`: *damped harmonic oscillator* + `ease_out_cubic`, deteksi *settled* untuk on-demand stop rendering, dan hit-testing poligon jajar genjang 2D.
- **Verification Gate 1:**
  - Tulis unit test lengkap untuk `config`, `color`, `filter`, `spring`, `crop_rect`, dan `parallelogram_hit_test`.
  - `cargo test` lulus 100%, `cargo clippy --all-targets -- -D warnings` bersih.

---

## Phase 2 — Indexer, Thumbnail Cache, Binary Persistence & `_Inbox` Auto-Ingest
- [ ] Implementasikan `src/indexer.rs`:
  - Recursive scan `library_dirs` (otomatis abaikan folder `inbox.dir` agar tidak double-scan).
  - Ekstraksi subfolder relative path menjadi `tags`.
  - Incremental sync berdasarkan `(path, file_size, mtime_secs)` agar startup ulang sangat cepat.
  - Generate thumbnail 420px via `fast_image_resize` + simpan JPEG q=85 di `thumbs/<hash16>.jpg`.
  - Hitung `ColorMask` + simpan/muat `index.bin` via `postcard` secara atomic (`.tmp` → `rename`).
  - Auto-cleanup thumbnail yatim (*orphan thumbs*) untuk wallpaper yang sudah dihapus user.
- [ ] Implementasikan `src/ingest.rs`:
  - Debounced file watcher (`notify`) untuk `library_dirs` dan `inbox.dir`.
  - Abaikan file sementara (`.tmp`, `.part`, `.crdownload`, `.opdownload`) dan subfolder `_Skipped` / `_Processed`.
  - Validasi gambar + resolusi minimum (`min_width`, `min_height`).
  - Deduplikasi konten menggunakan `blake3` terhadap library index.
  - Normalisasi format (`auto` / `jpg` / `png`) dengan atomic write (`.tmp` → `rename`), tanpa re-encode `.jpg`/`.png` valid pada mode `auto`.
  - Dukungan `organize_mode` (`flat` & `aspect_ratio`) + anti-overwrite suffix `_<hash6>`.
- **Verification Gate 2:**
  - Tulis integration/unit test di tempdir yang menguji:
    1. Indexing folder bersubfolder + pembuatan thumbnail + reload dari `index.bin`.
    2. `_Inbox` ingest file `.webp` → terkonversi ke `.jpg`/`.png` di library tujuan.
    3. `_Inbox` file duplikat → dipindah ke `_Skipped`, tidak menduplikasi di library.
    4. `_Inbox` gambar terlalu kecil (mis. 100×100) atau file korup → dipindah ke `_Skipped` tanpa panic.
  - `cargo test` lulus 100%, `cargo clippy --all-targets -- -D warnings` bersih.

---

## Phase 3 — Win32 Shell Infrastructure (Tray, Hotkey, Autostart, Fullscreen Guard, `IDesktopWallpaper`)
- [ ] Implementasikan `src/win32/mod.rs`:
  - RAII wrappers (`OwnedHandle`, `OwnedHwnd`, `OwnedHmenu`, `OwnedHicon`) dengan `Drop`.
  - Single-instance `CreateMutexW` guard.
  - Startup DPI awareness (`SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`).
  - Active monitor lookup dari kursor (`GetCursorPos` + `MonitorFromPoint` + `GetMonitorInfoW` + `GetDpiForMonitor`).
  - Fullscreen Game Guard (`SHQueryUserNotificationState`).
  - Registry Autostart getter/setter (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
  - Rolling file logger (`%LOCALAPPDATA%\WinQuickPaper\logs\winquickpaper.log`, cap 2 MB).
- [ ] Implementasikan `src/hotkey.rs`:
  - Registrasi Win32 `RegisterHotKey` dengan `MOD_NOREPEAT` (**DILARANG `WH_KEYBOARD_LL`**).
  - Fallback otomatis ke `fallback_hotkey` jika error `1409` (`ERROR_HOTKEY_ALREADY_REGISTERED`), plus info untuk balloon tray.
- [ ] Implementasikan `src/tray.rs`:
  - `Shell_NotifyIconW` (klik kiri = toggle picker, klik kanan = menu: Open Picker, Open Wallpapers, Open _Inbox, Re-index, Pause in Fullscreen Games, Start with Windows, Open config.toml, Exit).
  - Helper balloon notification untuk info error/conflict/ingest.
- [ ] Implementasikan `src/wallpaper.rs`:
  - COM `IDesktopWallpaper` wrapper (cocokkan `GetMonitorRECT` dengan monitor target).
  - Mendukung single monitor (`Enter`), all monitors (`Shift+Enter`), `GetWallpaper` untuk simpan/restore `Space` preview.
  - Helper format-safe apply: jika path asli `.webp`/`.bmp`, ekspor PNG ke `applied\monitor_<idx>.png` sebelum `SetWallpaper`.
- [ ] Implementasikan `src/win32/window.rs`: hidden host message loop menangani `WM_HOTKEY`, `WM_TRAYICON`, `WM_SETTINGCHANGE`, dan custom `WM_APP_*` wakeup messages.
- **Verification Gate 3:**
  - `cargo check`, `cargo test`, `cargo clippy --all-targets -- -D warnings` bersih.
  - Audit mandiri: pastikan tidak ada `WH_KEYBOARD_LL`, tidak ada `0x052C`/`WorkerW`, dan setiap blok `unsafe` memiliki komentar `// SAFETY:`.

---

## Phase 4 — Direct3D 11 + Direct2D 1 + DirectComposition Per-Pixel Alpha Engine
- [ ] Implementasikan `src/render/mod.rs` & `src/render/dcomp.rs`:
  - Inisialisasi D3D11 (`BGRA_SUPPORT`, fallback WARP), DXGI Factory2, D2D1 Device/DeviceContext, DirectWrite Factory, `DCompositionCreateDevice2`.
  - Pembuatan borderless `WS_POPUP` + `WS_EX_NOREDIRECTIONBITMAP` window + `CreateSwapChainForComposition` (`DXGI_FORMAT_B8G8R8A8_UNORM`, `DXGI_ALPHA_MODE_PREMULTIPLIED`, `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`, `BufferCount = 2`).
  - Binding visual ke `IDCompositionTarget` + `Commit()`.
  - Device-lost detection (`DXGI_ERROR_DEVICE_REMOVED` / `DXGI_ERROR_DEVICE_RESET`) & recovery.
  - Full teardown/drop method untuk melepaskan seluruh GPU surface, bitmap, dan swapchain saat window ditutup.
- **Verification Gate 4:**
  - `cargo check` & `cargo clippy --all-targets -- -D warnings` bersih.

---

## Phase 5 — Skewed Parallelogram Carousel & Floating Pill Bar UI
- [ ] Implementasikan `src/render/carousel.rs`:
  - Render 7 kartu jajar genjang miring (~15°) berpusat vertikal di monitor aktif.
  - **WAJIB:** Gunakan `ID2D1PathGeometry` + `PushLayer(geometricMask)` untuk memotong gambar tegak (*upright aspect-fill*), **JANGAN pernah skew bitmap transform**.
  - Kartu tengah membesar mulus mengikuti `spring.rs`, digambar paling terakhir di atas kartu samping dengan border terang + drop shadow halus; kartu samping sedikit diredupkan.
  - LRU cache `ID2D1Bitmap` dibatasi maksimal ~15 kartu di sekitar posisi aktif; pemuatan thumbnail dari disk berjalan di worker pool & di-upload asinkron via `WM_APP_THUMB_READY`.
  - On-demand render loop: hentikan repaint segera setelah spring settled & tidak ada animasi (0% CPU/GPU saat diam).
  - Full keyboard handling (`Browse Mode` vs `Search Mode`), mouse wheel, klik kartu samping (scroll ke tengah), klik kartu tengah (apply), klik area transparan luar (dismiss), `WM_ACTIVATE(WA_INACTIVE)` (auto-dismiss), `Space` live preview + `Esc` restore.
- [ ] Implementasikan `src/render/pill.rs`:
  - Floating translucent dark pill melayang di atas kartu tengah.
  - Search box (ikon kaca pembesar, teks DirectWrite, placeholder, kursor berkedip saat `Search Mode`).
  - 10 tombol swatch warna (`All`, `Red`, `Orange`, `Yellow`, `Green`, `Cyan`, `Blue`, `Purple`, `Pink`, `Monochrome`) dengan ring aktif & hit-testing klik.
  - Counter hasil (`N/Total`) + tampilan *empty state* yang rapi saat 0 hasil.
- **Verification Gate 5:**
  - `cargo test` & `cargo clippy --all-targets -- -D warnings` lulus bersih.
  - Pastikan semua GPU bitmap & swapchain Carousel langsung di-drop saat overlay ditutup.

---

## Phase 6 — Zero-Flicker `HWND_BOTTOM` Circle Wipe Transition
- [ ] Implementasikan `src/render/transition.rs`:
  - Dismiss Carousel & bebaskan resource GPU Carousel terlebih dahulu.
  - Decode & center-crop/fill full-res wallpaper target pada worker thread agar cocok 1:1 dengan `IDesktopWallpaper` `DWPOS_FILL` di ukuran monitor target.
  - Buat jendela `HWND_BOTTOM` DirectComposition (`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`).
  - Implementasikan animasi VSync:
    - `CircleWipe`: `ID2D1RadialGradientBrush` sebagai `opacityBrush` di `PushLayer` dengan tepi feathered (`feather_px`) dari titik asal (`cursor` / `center` / `random`).
    - `Fade`: opacity penuh 0.0 → 1.0.
    - `WipeLeft` / `WipeRight`: linear gradient opacity mask horizontal.
    - `None`: langsung panggil `IDesktopWallpaper`.
  - Saat `t >= 1.0`: render 1 frame opaque penuh → panggil `IDesktopWallpaper::SetWallpaper` → tunggu `WM_SETTINGCHANGE` (`SPI_SETDESKWALLPAPER`) atau max timeout 350 ms → jalankan `FadeOut` 120 ms → destroy window & drop semua GPU resource segera!
  - Tangani pembatalan / rapid re-trigger dengan aman (batalkan transisi sebelumnya secara bersih jika user cepat mengganti lagi).
- **Verification Gate 6:**
  - `cargo test` & `cargo clippy --all-targets -- -D warnings` lulus bersih.

---

## Phase 7 — Release Build, Self-Audit & `EXECUTION_REPORT.md`
- [ ] Pastikan tidak ada `.unwrap()`/`.expect()`/`panic!()` tersisa di kode non-test (`src/`).
- [ ] Jalankan verifikasi penuh:
  1. `cargo test`
  2. `cargo clippy --all-targets -- -D warnings`
  3. `cargo build --release`
- [ ] Ukur ukuran file `target\release\winquickpaper.exe` (target ≤ 5 MB).
- [ ] Lakukan smoke-test eksekusi binary (cek startup, pembuatan `config.toml`, penggunaan RAM idle di PowerShell `Get-Process winquickpaper`, exit bersih tanpa orphan process).
- [ ] Tulis `EXECUTION_REPORT.md` secara jujur & faktual berisi:
  - Ringkasan modul yang dibangun & keputusan teknis (jika ada penyesuaian minor dari `DESIGN.md`, jelaskan alasannya).
  - Output riil `cargo test`, `cargo clippy`, `cargo build --release`, dan ukuran `.exe` (dalam bytes & MB).
  - Pengukuran RAM idle riil dan status self-check terhadap `AUDIT_CHECKLIST.md`.
  - Daftar item visual/interaktif yang perlu diverifikasi langsung oleh user & auditor.
