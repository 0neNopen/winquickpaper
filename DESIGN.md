# DESIGN.md — Technical Architecture & System Specification: WinQuickPaper

Dokumen ini adalah cetak biru arsitektur teknis untuk **WinQuickPaper** (Rust native, Windows 10/11, terverifikasi untuk **Windows 11 26H2 Build 26300**, 8 GB RAM, Intel Iris Xe).

---

## 1. System Architecture & Threading Model

WinQuickPaper berjalan sebagai satu proses Windows GUI tanpa konsol (`#![windows_subsystem = "windows"]`) dengan 3 peran thread terpisah agar UI selalu 60–144 FPS tanpa pernah terblokir I/O disk atau decode gambar:

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ 1. MAIN WIN32 UI / MESSAGE THREAD (STA COM: COINIT_APARTMENTTHREADED)      │
│   - Single-Instance Named Mutex                                            │
│   - Hidden Message-Only / Tray Window (WM_HOTKEY, WM_TRAYICON,             │
│     WM_SETTINGCHANGE, WM_APP_INDEX_UPDATED, WM_APP_THUMB_READY,            │
│     WM_APP_TRANSITION_DONE)                                                │
│   - RegisterHotKey & System Tray (Shell_NotifyIconW)                       │
│   - Carousel Overlay HWND (created/shown on trigger, GPU dropped on hide)  │
│   - Transition DirectComposition (created on apply, dropped after handoff) │
│   - COM IDesktopWallpaper::SetWallpaper calls                              │
└──────────────▲───────────────────────────────────────────────┬─────────────┘
               │ PostMessageW(WM_APP_*) + mpsc::Receiver       │ mpsc::Sender
               │                                               ▼
┌──────────────┴───────────────────────────┐  ┌──────────────────────────────┐
│ 2. BACKGROUND INDEXER & DECODER POOL     │  │ 3. FILE WATCHER THREAD       │
│   - Max 2–3 worker threads (8GB RAM safe)│  │   - Watches library_dirs     │
│   - Recursive directory scan             │  │   - Watches _Inbox folder    │
│   - Fast thumbnail gen (420px JPEG q=85) │  │   - 500 ms write debounce    │
│   - Dominant color extraction (32x32)    │  │   - Ignores .tmp/.part/      │
│   - On-demand full-res decode for        │  │     .crdownload partials     │
│     transition & .webp -> .png cache     │  │   - Dispatches ingest jobs   │
└──────────────────────────────────────────┘  └──────────────────────────────┘
```

### Prinsip Sinkronisasi
- **JANGAN pernah blocking I/O atau decode gambar di Main Win32 Thread.**
- Ketika overlay dibuka, daftar metadata sudah ada di RAM (`Vec<WallpaperEntry>`, ~200 bytes/item → 500 wallpaper ≈ hanya 100 KB!).
- Decode thumbnail dari disk cache (`thumbs/<hash>.jpg`) untuk ~11–15 kartu sekitar kursor dilakukan di worker pool dan dikirim kembali sebagai raw `BGRA8` premultiplied bytes → UI thread langsung upload ke `ID2D1Bitmap` dan menggambar ulang.
- Saat overlay ditutup, **semua `ID2D1Bitmap` kartu, swapchain, dan `IDCompositionTarget` dilepas (`Drop`)** sehingga pemakaian VRAM kembali **0 MB** dan RAM kembali ke baseline idle.

---

## 2. Crate Selection & Cargo Configuration (Zero C/C++ Toolchain Bloat)

Gunakan **100% pure-Rust crates + system Windows DLLs** (tanpa `wgpu`, tanpa `libwebp-sys`, tanpa C/C++ build scripts) agar kompilasi cepat & aman di laptop 8 GB RAM dan ukuran `.exe` tetap **≤ 5 MB**.

### `.cargo/config.toml` (WAJIB dibuat di Phase 0)
```toml
[build]
jobs = 4
```

### `Cargo.toml` (Minimal Dependency Plan)
- `windows = { version = "0.61", features = [...] }` *(atau `0.62` terbaru di crates.io — verifikasi signature lewat `cargo check`)*:
  - `Win32_Foundation`
  - `Win32_System_Com`
  - `Win32_System_Threading`
  - `Win32_System_LibraryLoader`
  - `Win32_System_Performance`
  - `Win32_System_Registry`
  - `Win32_UI_WindowsAndMessaging`
  - `Win32_UI_Input_KeyboardAndMouse`
  - `Win32_UI_Shell`
  - `Win32_UI_HiDpi`
  - `Win32_Graphics_Gdi`
  - `Win32_Graphics_Dwm`
  - `Win32_Graphics_Dxgi`
  - `Win32_Graphics_Dxgi_Common`
  - `Win32_Graphics_Direct3D`
  - `Win32_Graphics_Direct3D11`
  - `Win32_Graphics_Direct2D`
  - `Win32_Graphics_Direct2D_Common`
  - `Win32_Graphics_DirectComposition`
  - `Win32_Graphics_DirectWrite`
  - `Win32_Security`
- `image = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp", "bmp"] }` — pure-Rust decoding `.jpg/.jpeg/.png/.webp/.bmp` & encoding `.jpg`/`.png` (tanpa C dependency!).
- `fast_image_resize = "5"` — SIMD-accelerated Lanczos3/CatmullRom downscaling untuk thumbnail tajam & cepat.
- `blake3 = "1"` — hashing super cepat untuk deduplikasi `_Inbox` dan cache key thumbnail.
- `serde = { version = "1", features = ["derive"] }`
- `toml = "0.8"` — `config.toml` yang mudah dibaca & diedit manusia.
- `postcard = { version = "1", features = ["alloc"] }` *(atau `bincode`)* — serialisasi `index.bin` sangat ringkas & cepat.
- `notify = "7"` *(atau `"8"`)* — wrapper Win32 `ReadDirectoryChangesW` untuk library & `_Inbox` watcher.
- `anyhow = "1"` & `thiserror = "2"` — error handling terstruktur tanpa `.unwrap()`.

### Release Profile (`Cargo.toml`)
```toml
[profile.dev]
debug = 1

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

---

## 3. Direct3D 11 + Direct2D 1 + DirectComposition Pipeline (`src/render/dcomp.rs`)

Untuk mendapatkan **per-pixel alpha transparency sejati** pada Windows 10 & Windows 11 (26H2) tanpa kotak hitam di sekitar kartu miring maupun di luar lingkaran transisi, WAJIB gunakan **DirectComposition + `CreateSwapChainForComposition` + `WS_EX_NOREDIRECTIONBITMAP`**.

### Window Styles
- **Carousel Window:**
  - `dwStyle`: `WS_POPUP` (borderless, tanpa titlebar/shadow bawaan Win32)
  - `dwExStyle`: `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`
  - Ukuran: lebar penuh monitor aktif (`mon_width`), tinggi mencakup strip + kartu tengah yang membesar + ruang pill bar + drop shadow (sekitar ~52–58% tinggi monitor atau full monitor agar klik di luar area strip langsung tertangkap `WM_LBUTTONDOWN` untuk auto-dismiss!).
    - **Rekomendasi Layout Window Carousel:** Jadikan ukuran HWND Carousel **full monitor aktif** (`mon_rect`) dengan background `Clear(0, 0, 0, 0)`. Keuntungannya: (1) Klik di mana saja di luar kartu/pill otomatis terdeteksi di `WM_LBUTTONDOWN` untuk dismiss instan; (2) Ruang *drop shadow* kartu dan posisi floating pill bar tidak pernah terpotong batas jendela!
- **Transition Window:**
  - `dwStyle`: `WS_POPUP`
  - `dwExStyle`: `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`
  - Setelah picker ditutup dan frame siap, `wallpaper.transition_layer = "auto"` memeriksa urutan jendela dari atas sampai desktop. Hanya jendela aplikasi lain yang terlihat, tidak diminimalkan, tidak *cloaked*, bukan *topmost* atau *tool window*, dan beririsan dengan monitor target yang dihitung.
  - Jika desktop tampil (termasuk setelah `Win + D`) atau mode `topmost` dipilih, tambahkan `WS_EX_TOPMOST` dan sisipkan transisi setelah jendela *topmost* terakhir. Taskbar dan dock *topmost* tetap di atasnya.
  - Jika aplikasi menutupi desktop atau mode `behind_windows` dipilih, sisipkan transisi tepat di atas desktop dalam kelompok non-topmost. Gunakan `HWND_TOP` bila desktop memimpin kelompok itu, dan `HWND_BOTTOM` hanya bila shell tidak ditemukan. Kedua jalur memakai `SWP_NOACTIVATE | SWP_SHOWWINDOW`.

### Urutan Inisialisasi GPU (Terverifikasi `windows-rs` 0.61+)
1. **D3D11 Device:** `D3D11CreateDevice` dengan `D3D_DRIVER_TYPE_HARDWARE` dan flag `D3D11_CREATE_DEVICE_BGRA_SUPPORT` (fallback ke `D3D_DRIVER_TYPE_WARP` jika hardware gagal).
2. **DXGI Device & Factory:** Cast ke `IDXGIDevice` → `GetAdapter()` → `GetParent::<IDXGIFactory2>()`.
3. **D2D1 Factory & Device:** `D2D1CreateFactory::<ID2D1Factory1>` → `factory.CreateDevice(&dxgi_device)` → `d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)`.
4. **DirectComposition Device:** `let dcomp: IDCompositionDesktopDevice = DCompositionCreateDevice2(&d2d_device)?;`
5. **Composition SwapChain:**
   ```rust
   let desc = DXGI_SWAP_CHAIN_DESC1 {
       Width: width,
       Height: height,
       Format: DXGI_FORMAT_B8G8R8A8_UNORM,
       SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
       BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
       BufferCount: 2,
       SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
       AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
       ..Default::default()
   };
   let swap_chain = dxgi_factory.CreateSwapChainForComposition(&d3d_device, &desc, None)?;
   ```
6. **Bind Visual ke HWND:**
   - `let target = dcomp.CreateTargetForHwnd(hwnd, true)?;`
   - `let visual = dcomp.CreateVisual()?;`
   - `visual.SetContent(&swap_chain)?;`
   - `target.SetRoot(&visual)?;`
   - `dcomp.Commit()?;`
7. **D2D Render Target dari BackBuffer:**
   - Ambil `IDXGISurface` dari `swap_chain.GetBuffer::<IDXGISurface>(0)?`
   - Buat `ID2D1Bitmap1` via `CreateBitmapFromDxgiSurface` dengan `D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW`, format `DXGI_FORMAT_B8G8R8A8_UNORM`, alpha `D2D1_ALPHA_MODE_PREMULTIPLIED`.
   - `dc.SetTarget(&target_bitmap)`.
8. **Frame Render Loop:**
   - `dc.BeginDraw()` → `dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }))` → gambar elemen → `dc.EndDraw()?` → `swap_chain.Present(1, DXGI_PRESENT(0))` (VSync).
   - **Device Lost Recovery:** Jika `EndDraw` atau `Present` mengembalikan `DXGI_ERROR_DEVICE_REMOVED` atau `DXGI_ERROR_DEVICE_RESET`, buang seluruh objek GPU dan inisialisasi ulang tanpa panic.
9. **Memory Teardown saat Dismiss:**
   - Tutup/sembunyikan HWND dan `Drop` struct renderer (swapchain, target, visual, semua `ID2D1Bitmap` thumbnail, serta D2D/D3D device) → VRAM turun ke **0 MB** dan working set RAM turun kembali ke baseline idle.

---

## 4. Skewed Parallelogram Carousel & Spring Physics (`src/render/carousel.rs`, `src/spring.rs`)

### Geometri Kartu (Responsif terhadap Resolusi & DPI — Teruji untuk 1920×1200 & 1920×1080)
Misal ukuran fisik monitor adalah `(W, H)` dengan `dpi_scale = dpi / 96.0`:
- `visible_count = config.ui.visible_cards` (default `7`, rentang ganjil `5 | 7 | 9`).
- `skew_rad = config.ui.skew_deg.to_radians()` (default `15.0°`).
- `strip_center_y = H * 0.50`.
- `base_h = H * 0.34` (tinggi kartu samping), `active_h = base_h * 1.18` (kartu tengah membesar ke atas & bawah!).
- `gap = 8.0 * dpi_scale`.
- `base_w = (W * 0.94) / (visible_count as f32)` (dikurangi proporsi gap & ekspansi tengah), `active_w = base_w * 1.16`.
- Untuk setiap kartu dengan jarak kontinu `offset = slot_pos - animated_scroll`:
  - `focus = (1.0 - offset.abs()).clamp(0.0, 1.0)` (halus, `1.0` tepat di tengah, `0.0` pada tetangga).
  - `card_h = lerp(base_h, active_h, smoothstep(focus))`
  - `card_w = lerp(base_w, active_w, smoothstep(focus))`
  - `dx = (card_h * skew_rad.tan()) * 0.5` (pergeseran horizontal atas/bawah untuk miring ke kanan/maju).
  - Titik poligon jajar genjang berpusat di `(cx, cy)`:
    - Top-Left: `(cx - card_w/2 + dx, cy - card_h/2)`
    - Top-Right: `(cx + card_w/2 + dx, cy - card_h/2)`
    - Bottom-Right: `(cx + card_w/2 - dx, cy + card_h/2)`
    - Bottom-Left: `(cx - card_w/2 - dx, cy + card_h/2)`

### ATURAN EMAS RENDER GAMBAR (TEGAK / UPRIGHT, BUKAN MIRING!)
1. Bangun `ID2D1PathGeometry` dari 4 titik jajar genjang di atas.
2. Buat bounding box pembungkus poligon: `bbox = [cx - card_w/2 - dx, cy - card_h/2, cx + card_w/2 + dx, cy + card_h/2]`.
3. Hitung `src_rect` **Aspect-Fill Center-Crop** dari ukuran asli thumbnail `(img_w, img_h)` agar mengisi penuh `bbox` tanpa distorsi rasio aspek:
   ```rust
   let dst_aspect = bbox_w / bbox_h;
   let src_aspect = img_w / img_h;
   // Jika gambar lebih lebar, potong kiri-kanan; jika lebih tinggi, potong atas-bawah
   ```
4. Panggil `dc.PushLayer(&D2D1_LAYER_PARAMETERS1 { contentBounds: bbox, geometricMask: Some(path_geom), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, opacity: 1.0, .. })`.
5. Panggil `dc.DrawBitmap(thumb_bitmap, Some(&bbox), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&src_rect), None)`. *(Tanpa skew transform pada bitmap!)*
6. Jika `focus < 1.0`, gambar overlay gelap transparan `rgba(0, 0, 0, 0.22 * (1.0 - focus))` di dalam layer yang sama agar kartu tengah langsung menonjol.
7. `dc.PopLayer()`.
8. Gambar border jajar genjang (`DrawGeometry`):
   - Kartu aktif (`focus > 0.5`): stroke terang `rgba(255, 255, 255, 0.92)` lebar `1.75 * dpi_scale` + subtle outer glow/shadow layer di belakang sebelum kartu aktif digambar.
   - Kartu samping: stroke tipis `rgba(255, 255, 255, 0.14)` lebar `1.0 * dpi_scale`.
9. **Urutan Z-Order Gambar Kartu:** Gambar kartu samping dari terluar ke terdalam, dan gambar **kartu tengah paling akhir** supaya *drop shadow* & border kartu aktif selalu bersih berada di atas kartu kiri-kanannya.

### Spring Physics (`src/spring.rs`)
- Gunakan integrasi *damped harmonic oscillator* per frame dengan `dt` dari `QueryPerformanceCounter` (di-clamp `dt <= 0.05` detik):
  - `stiffness = 280.0`, `damping = 30.0` (snappy, halus, nyaris tanpa overshoot berlebih).
  - Saat `|pos - target| < 0.001 && |vel| < 0.005`, snap ke `target` dan **hentikan timer/render loop** (on-demand rendering!) agar CPU/GPU turun ke **0%** bahkan saat overlay sedang terbuka diam!

### Hit-Testing Mouse pada Jajar Genjang
- Gunakan *2D cross-product / half-plane test* terhadap 4 sisi poligon jajar genjang (cek kartu aktif terlebih dahulu sebelum kartu samping).
- Klik kiri kartu tengah → Apply; Klik kiri kartu samping → set `target_index` ke kartu itu agar meluncur mulus ke tengah.

---

## 5. Floating Pill Bar (`src/render/pill.rs`)

- **Posisi:** Tepat di atas tepi atas kartu tengah (`pill_bottom = active_card_top - 16.0 * dpi_scale`), terpusat horizontal (`cx = W * 0.5`).
- **Struktur Visual:**
  - Rounded rectangle (`radius = height / 2.0`), fill `rgba(18, 18, 22, 0.86)`, border `1px rgba(255, 255, 255, 0.16)`.
  - **Kiri (Search Box, lebar ~165px * dpi):** Ikon kaca pembesar vektor D2D + teks kueri (DirectWrite `Segoe UI`) atau placeholder `"Search (/)"` dengan alpha rendah + garis kursor berkedip saat `Search Mode` aktif + highlight border lembut saat fokus.
  - **Pemisah vertikal tipis** `1px rgba(255, 255, 255, 0.15)`.
  - **Tengah-Kanan (10 Color Swatches):** Kotak kecil rounded (`14×14 px * dpi`, gap `6px`) berwarna:
    1. `All` (ikon lingkaran/grid netral abu-putih)
    2. `Red` (`#E5484D`)
    3. `Orange` (`#F76B15`)
    4. `Yellow` (`#F5D90A`)
    5. `Green` (`#30A46C`)
    6. `Cyan` (`#12A594`)
    7. `Blue` (`#3B82F6`)
    8. `Purple` (`#8E4EC6`)
    9. `Pink` (`#E93D82`)
    10. `Monochrome` (gradien/split hitam-putih `#A1A1AA`)
    - Swatch aktif mendapat ring putih `1.5px` + scale `1.15×`.
  - **Kanan (Counter):** Teks mungil `14/248` (`rgba(255, 255, 255, 0.65)`).

---

## 6. Zero-Flicker Circle Wipe Transition (`src/render/transition.rs` + `src/wallpaper.rs`)

### State Machine Transisi
```text
Idle
  │ (user confirms wallpaper B at origin (ox, oy) on target monitor M)
  ▼
Preparing
  - Dismiss Carousel immediately (free carousel GPU resources first to save RAM on 8GB host!)
  - Decode full-res wallpaper B on worker thread & pre-crop/scale to monitor M physical size (W x H)
    matching IDesktopWallpaper DWPOS_FILL pixel-for-pixel!
  - If B is .webp/.bmp (non-native safe), write cached .png to %LOCALAPPDATA%\WinQuickPaper\applied\
  ▼
Animating (duration default 520 ms, VSync 60–144 FPS)
  - Resolve transition_layer, then show the DirectComposition window on monitor M
    (WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)
  - Each frame:
      t = (elapsed / duration).clamp(0.0, 1.0)
      eased = 1.0 - (1.0 - t).powi(3)   // ease_out_cubic
      max_r = hypot(ox.max(W - ox), oy.max(H - oy)) + feather
      r = eased * max_r
      Render wallpaper B with ID2D1RadialGradientBrush opacity mask:
        center = (ox, oy), radiusX = r, radiusY = r
        stops: [ (0.0, alpha=1.0), ((1.0 - feather/r).clamp(0.0, 0.99), alpha=1.0), (1.0, alpha=0.0) ]
      (Window is 100% transparent outside radius r -> old desktop & wallpaper A show cleanly!)
  ▼
ApplyingToWindows (exact frame when t >= 1.0)
  - Render 1 final 100%-opaque frame of wallpaper B (no mask) so monitor M is fully covered by B
  - Call IDesktopWallpaper::SetPosition(config_pos) & IDesktopWallpaper::SetWallpaper(monitor_device_path, safe_path)
  ▼
WaitingConfirm (timeout max 350 ms)
  - Wait for WM_SETTINGCHANGE (wParam == SPI_SETDESKWALLPAPER) OR 350 ms safety timer
  ▼
FadeOut (120 ms)
  - Smoothly fade transition window opacity 1.0 -> 0.0 over 120 ms
    (real wallpaper B underneath is identical pixel-for-pixel -> ZERO flicker; desktop icons gently reappear!)
  ▼
Cleanup -> Idle
  - Destroy transition HWND & Drop all DirectComposition/D2D/full-res bitmap resources (VRAM -> 0 MB)
```

### Matching Monitor ke `IDesktopWallpaper`
- Ambil `RECT` monitor target via `GetMonitorInfoW(hmonitor)` (`rcMonitor`).
- Iterasi `desktop_wallpaper.GetMonitorDevicePathCount()` → `GetMonitorDevicePathAt(i)` → `GetMonitorRECT(&path)`.
- Cocokkan `RECT` yang sama persis (`left, top, right, bottom`) → gunakan `device_path` tersebut pada `SetWallpaper(&device_path, &file_path)`.
- Untuk mode `Shift + Enter` (semua monitor): kirim `PCWSTR::null()` sebagai `monitor_id` ke `SetWallpaper` (atau iterasi semua monitor aktif).

### Exact Pixel-Parity Aspect Fill
Untuk memastikan **tidak ada loncatan 1 piksel pun** saat handoff ke `DWPOS_FILL`, rumus cropping gambar di jendela transisi wajib persis sama dengan `DWPOS_FILL` Windows:
- Scale factor `s = max(mon_w / img_w, mon_h / img_h)`.
- Center crop tepat di titik tengah `(img_w / 2, img_h / 2)`.

---

## 7. Dominant Color Extraction (`src/color.rs`)

Tujuan: cepat (`< 0.2 ms` per gambar), akurat untuk anime maupun pemandangan, dan tahan terhadap warna latar gelap/terang.
1. Ambil thumbnail kecil yang sudah di-decode, downsample cepat ke **`32 × 32` RGB** (1.024 piksel).
2. Konversi setiap piksel ke HSV (`H ∈ [0°, 360°)`, `S ∈ [0, 1]`, `V ∈ [0, 1]`).
3. Klasifikasi piksel:
   - Jika `S < 0.14` atau `V < 0.12` atau (`S < 0.20 && V > 0.88`) → masukkan ke bucket **`Monochrome`** dengan bobot `0.55` (supaya gambar berwarna dengan langit putih/bayangan hitam tidak kalah dominan oleh Monochrome, kecuali memang mayoritas monokrom!).
   - Selain itu → bobot piksel `w = 0.5 + S * 0.5` (memprioritaskan warna yang kaya/vibrant) masuk ke 8 bucket Hue:
     - `Red`: `[345°, 360°)` ∪ `[0°, 18°)`
     - `Orange`: `[18°, 42°)`
     - `Yellow`: `[42°, 68°)`
     - `Green`: `[68°, 160°)`
     - `Cyan`: `[160°, 200°)`
     - `Blue`: `[200°, 255°)`
     - `Purple`: `[255°, 305°)`
     - `Pink`: `[305°, 345°)`
4. Simpan `ColorMask` (bitflag `u16` hingga maksimal **2 bucket dominan**: bucket #1 selalu dimasukkan; bucket #2 dimasukkan jika porsinya ≥ `22%` dari total bobot) + rata-rata RGB utama (`[u8; 3]`).
5. **Hasil:** Pencocokan filter warna di runtime cukup 1 operasi bitwise `(entry.color_mask & selected_bit) != 0` — waktu filter 1.000 wallpaper < **0.01 ms**!

---

## 8. Wallpaper Storage, Cache Index, & `_Inbox` Auto-Ingest (`src/indexer.rs`, `src/ingest.rs`)

### Struktur Direktori Runtime
- **Library User (default):**
  - `D:\Wallpapers\` (koleksi wallpaper utama; subfolder = tag otomatis)
  - `D:\Wallpapers\_Inbox\` (folder drop/download otomatis; di-exclude dari scan carousel langsung agar hanya file terproses yang masuk koleksi)
- **Data Aplikasi (`%LOCALAPPDATA%\WinQuickPaper\` atau `.\data\` jika `portable.flag` ada):**
  - `config.toml`
  - `index.bin` (cache metadata: path, file_size, mtime_secs, content_hash, width, height, tags, color_mask, thumb_filename)
  - `thumbs\<blake3_hex_16>.jpg` (thumbnail lebar 420px, JPEG quality 85, ~20–35 KB/file)
  - `applied\monitor_<idx>.png` (konversi sementara hanya untuk wallpaper `.webp`/`.bmp` yang langsung ditaruh di library tanpa lewat `_Inbox`)
  - `logs\winquickpaper.log` (rolling max 2 MB)

### Algoritma `_Inbox` Auto-Ingest (`src/ingest.rs`)
1. File watcher memantau `inbox.dir` (`D:\Wallpapers\_Inbox`).
2. Abaikan ekstensi sementara browser: `.tmp`, `.part`, `.crdownload`, `.opdownload`, `.download`, dan subfolder internal `_Skipped` / `_Processed`.
3. Tunggu **debounce 500 ms** setelah event tulis terakhir; coba buka file dengan exclusive read/check sampai ukuran stabil (retry ringan 3× @ 250ms jika browser masih menulis).
4. Decode header & image penuh via `image`:
   - Jika gagal decode atau `width < min_width || height < min_height` → pindahkan ke `_Inbox\_Skipped\` dan catat alasan di log (jangan hapus diam-diam!).
5. Hitung hash `blake3` dari byte konten (atau piksel yang sudah di-decode agar duplikat beda format/re-save juga bisa dicek; minimal content hash `blake3` pada file sumber & target!).
   - Jika hash sudah ada di library index → pindahkan ke `_Inbox\_Skipped\` (log: duplicate) dan hentikan.
6. **Normalisasi Format:**
   - Jika `target_format == "auto"`:
     - File `.jpg` / `.jpeg` / `.png` → **JANGAN re-encode!** Langsung salin/pindah atomic agar kualitas 100% asli.
     - File `.webp` / `.jfif` / `.bmp` → encode ke `.jpg` (quality 95) jika tanpa alpha channel, atau `.png` jika memiliki alpha channel.
   - Jika `target_format == "png"` atau `"jpg"` → konversi sesuai pilihan user.
7. **Penentuan Lokasi Tujuan (`organize_mode`):**
   - `"flat"` (default) → `D:\Wallpapers\<clean_stem>.<ext>`
   - `"aspect_ratio"` → `D:\Wallpapers\<16x9|16x10|Ultrawide|Portrait>\<clean_stem>.<ext>`
   - Jika nama file tujuan sudah ada → tambahkan suffix `_<hash6>` (anti-overwrite!).
8. **Atomic Write:** Tulis ke `<dest>.<pid>.tmp` → flush → `std::fs::rename` → hapus file asal di `_Inbox` (atau pindahkan ke `_Inbox\_Processed` bila `keep_originals = true`).
9. Trigger indexer segera untuk membuat thumbnail + color mask & kirim `WM_APP_INDEX_UPDATED` ke UI thread.

---

## 9. Skema `config.toml` Default

```toml
[general]
hotkey = "Alt+Shift+W"
fallback_hotkey = "Alt+Shift+P"
autostart = false
pause_in_fullscreen = true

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

## 10. Hotkey, Tray, Autostart & Fullscreen Guard (`src/hotkey.rs`, `src/tray.rs`, `src/win32/`)

- **Hotkey (`RegisterHotKey`):**
  - Parse string `"Alt+Shift+W"` → `(MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, b'W' as u32)`.
  - Selalu sertakan `MOD_NOREPEAT` agar menahan tombol tidak men-trigger buka-tutup berkali-kali!
  - Jika gagal dengan `ERROR_HOTKEY_ALREADY_REGISTERED` (`1409`), coba `fallback_hotkey` dan tampilkan balloon notification Tray.
- **Single-Instance Guard:**
  - `CreateMutexW(None, true, w!("Local\\WinQuickPaper_SingleInstance_Mutex"))` → jika `GetLastError() == ERROR_ALREADY_EXISTS`, langsung keluar bersih (opsional: kirim pesan ke instance aktif untuk membuka picker!).
- **Fullscreen Game Guard:**
  - Sebelum membuka overlay saat `WM_HOTKEY`, jika `pause_in_fullscreen == true`, panggil `SHQueryUserNotificationState()`. Jika hasilnya `QUNS_RUNNING_D3D_FULL_SCREEN` atau `QUNS_BUSY`, abaikan trigger dengan aman.
- **Autostart Registry:**
  - Key: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, Value Name: `WinQuickPaper`, Data: `"\"<current_exe_path>\""`.
- **RAII Handle Safety:**
  - Semua `HWND`, `HICON`, `HMENU`, `HANDLE` (mutex) dibungkus struct Rust dengan `impl Drop` agar zero handle leak saat buka/tutup berulang kali.
