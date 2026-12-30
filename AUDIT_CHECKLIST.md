# AUDIT_CHECKLIST.md — Lead Architect Review & Audit Rubric

Dokumen ini digunakan sebagai standar penilaian objektif setelah AI eksekutor menyelesaikan implementasi **WinQuickPaper** dan mengembalikannya untuk review & audit.

---

## A. Auto-Fail Red Flags (Harus 100% Bersih)

- [ ] **RF-1 (No `WorkerW` Hack):** Tidak ada pemanggilan `0x052C`, pencarian `WorkerW`, atau `SetParent` ke desktop shell di seluruh `src/`.
- [ ] **RF-2 (No Keyboard Hook):** Tidak ada `WH_KEYBOARD_LL`, `SetWindowsHookEx`, atau polling `GetAsyncKeyState` background. Global shortcut murni via `RegisterHotKey` + `MOD_NOREPEAT`.
- [ ] **RF-3 (No Bloated Runtime):** Tidak ada Electron, WebView2/Tauri, Python, GTK, Qt, atau `wgpu` di `Cargo.toml`.
- [ ] **RF-4 (8 GB RAM Build Guard):** `.cargo/config.toml` ada dan menetapkan `jobs = 4`.
- [ ] **RF-5 (Upright Images Only):** Kartu jajar genjang menggunakan `ID2D1PathGeometry` clipping (`PushLayer`/`geometricMask`), **BUKAN** `Matrix3x2::skew` pada transform bitmap gambar.
- [ ] **RF-6 (Zero Runtime Panics):** Tidak ada `.unwrap()`, `.expect()`, `todo!()`, `unimplemented!()`, atau `panic!()` di luar modul `#[cfg(test)]`.
- [ ] **RF-7 (`unsafe` Safety Audit):** Seluruh blok `unsafe` terisolasi di modul FFI/render dan setiap blok memiliki komentar `// SAFETY:` yang valid dan faktual.

---

## B. Build, Binary Size & Resource Hygiene

- [ ] **B-1:** `cargo test` lulus 100% (mencakup color extraction, filter/search, spring/hit-test, crop parity, config parser, indexer, dan `_Inbox` ingest/dedup).
- [ ] **B-2:** `cargo clippy --all-targets -- -D warnings` lulus dengan **0 warnings**.
- [ ] **B-3:** `cargo build --release` sukses menghasilkan `target\release\winquickpaper.exe` dengan ukuran **≤ 5.0 MB** (ideal 2–4 MB).
- [ ] **B-4:** Idle RAM (System Tray, overlay tertutup) terukur **≤ 8 MB** (ideal ≤ 5 MB) dan 0% CPU.
- [ ] **B-5:** Verifikasi kode bahwa saat Carousel ditutup dan saat Transition selesai, seluruh `IDXGISwapChain1`, `IDCompositionTarget`, `ID2D1Bitmap` thumbnail, dan full-res transition bitmap benar-benar di-`Drop` (tidak ditahan permanen di memori).
- [ ] **B-6:** LRU thumbnail cache dibatasi (≤ 15 tekstur GPU saat overlay terbuka) — membuka folder berisi ratusan wallpaper tidak membuat RAM/VRAM meledak.
- [ ] **B-7:** Tidak ada Win32 handle leak (`HWND`, `HICON`, `HMENU`, `HANDLE` semuanya dibungkus RAII `Drop`).

---

## C. Visual Parity & Interaksi UI/UX (Perbandingan dengan Video Referensi)

- [ ] **C-1 (Per-Pixel Alpha):** Jendela Carousel memakai `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW` + `CreateSwapChainForComposition` (`DXGI_ALPHA_MODE_PREMULTIPLIED`) dan `Clear(0, 0, 0, 0)` — tidak ada kotak hitam/putih di sekitar kartu miring.
- [ ] **C-2 (7 Parallelogram Cards & Active Focus):** Menampilkan 7 kartu miring (~15°), kartu tengah membesar lebih tinggi & lebar, digambar paling akhir di atas kartu tetangga dengan border kontras + drop shadow; kartu tetangga sedikit lebih redup.
- [ ] **C-3 (Floating Pill Bar):** Pill gelap semi-transparan melayang rapi di atas kartu tengah berisi Search Box, 10 swatch warna (`All` + 9 kategori) dengan ring aktif, dan counter hasil.
- [ ] **C-4 (Dual Input Mode):** `Browse Mode` (`←/→`, `A/D`, `H/L`, `Space`, `R`, `Tab`, `0–9`, `Enter`, `Esc`) terpisah bersih dari `Search Mode` (`/` atau `Ctrl+F` atau klik search box) sehingga mengetik huruf `a`/`d`/`r` saat mencari tidak salah memicu shortcut.
- [ ] **C-5 (Mouse & Dismiss UX):** Mouse wheel menggulir carousel; klik kartu samping memindahkannya ke tengah; klik kartu tengah menerapkan wallpaper; klik area transparan luar atau kehilangan fokus (`WA_INACTIVE`) otomatis menutup overlay.
- [ ] **C-6 (On-Demand Render Loop):** Animasi spring berhenti melakukan repaint (`Present`) ketika sudah *settled* sehingga CPU/GPU 0% saat overlay diam.
- [ ] **C-7 (`Space` Live Preview & Restore):** Menekan `Space` menampilkan preview ke desktop; menekan `Esc` setelahnya mengembalikan wallpaper sebelumnya secara akurat.

---

## D. Custom Circle Wipe Transition & Windows 11 26H2 Safety

- [ ] **D-1 (Layering Safety):** Jendela transisi dibuat dengan `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` di `HWND_BOTTOM` — jendela aplikasi terbuka dan Taskbar tetap di atas animasi.
- [ ] **D-2 (Feathered Radial Reveal):** `CircleWipe` menggunakan `ID2D1RadialGradientBrush` sebagai opacity mask dengan *feather* lembut dan kurva ease-out dari origin (`cursor` / `center` / `random`), serta opsi `fade`, `wipe_left`, `wipe_right`, `none`.
- [ ] **D-3 (Zero-Flicker Handoff):** Crop full-res di transisi identik piksel-ke-piksel dengan `DWPOS_FILL`; `IDesktopWallpaper::SetWallpaper` dipanggil saat layar 100% tertutup wallpaper baru; menunggu `WM_SETTINGCHANGE` (timeout ≤ 350 ms) lalu melakukan fade-out ~120 ms sebelum destroy.
- [ ] **D-4 (Multi-Monitor & HiDPI):** Monitor dipilih berdasarkan posisi kursor (`MonitorFromPoint`), dicocokkan lewat `IDesktopWallpaper::GetMonitorRECT`, mendukung `Shift+Enter` untuk semua monitor, dan bekerja tajam pada `1920x1200` scaling 125%–150% (`PerMonitorV2`).

---

## E. Wallpaper Storage, Cache & `_Inbox` Auto-Ingest

- [ ] **E-1 (Non-Destructive Library):** File asli di `library_dirs` tidak pernah dihapus/dimodifikasi diam-diam; `.webp` yang langsung ditaruh di library tetap bisa diterapkan lewat salinan `.png` di `%LOCALAPPDATA%\WinQuickPaper\applied\`.
- [ ] **E-2 (`_Inbox` Pipeline):** Menaruh gambar baru di `D:\Wallpapers\_Inbox` mengabaikan ekstensi sementara (`.crdownload`, `.part`, `.tmp`), melakukan debounce, menolak gambar di bawah `min_width × min_height` ke `_Skipped`, mencegah duplikasi via `blake3`, mengonversi `.webp`/`.jfif`/`.bmp` ke `.jpg`/`.png` secara atomic (`.tmp` → `rename`), dan mempertahankan `.jpg`/`.png` valid tanpa re-encode di mode `auto`.
- [ ] **E-3 (Subfolder Tags & Live Watcher):** Subfolder di dalam library terbaca sebagai tag pencarian, dan perubahan file di library terindeks otomatis tanpa restart.
- [ ] **E-4 (Cache Footprint):** Thumbnail disimpan di `thumbs\` dengan lebar ~420px JPEG q=85 (bukan PNG uncompressed), dan thumbnail yatim dibersihkan saat file asli dihapus.

---

## F. Resilience, Shortcuts & Edge Cases

- [ ] **F-1 (Hotkey Conflict Handling):** Gagal registrasi primer (`1409`) otomatis mencoba `fallback_hotkey` (`Alt+Shift+P`) dan memunculkan notifikasi Tray tanpa crash.
- [ ] **F-2 (Single Instance & Clean Exit):** Menjalankan `.exe` kedua tidak menciptakan proses duplikat; menu Tray `Exit` mengakhiri semua worker thread & menghapus ikon Tray bersih.
- [ ] **F-3 (Fullscreen Game Guard):** Saat `pause_in_fullscreen = true` dan `SHQueryUserNotificationState` melaporkan game fullscreen, hotkey diabaikan dengan aman.
- [ ] **F-4 (Empty & Small Collection Edge Cases):** 0 wallpaper, 1 wallpaper, 2 wallpaper, folder belum ada, atau file gambar korup tidak pernah menyebabkan division-by-zero, index out-of-bounds, atau hang.
- [ ] **F-5 (Honest Reporting):** `EXECUTION_REPORT.md` menyajikan hasil test, ukuran binary, dan keterbatasan secara faktual dan dapat direproduksi ulang oleh auditor.
