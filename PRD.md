# PRD.md — Product Requirements Document: WinQuickPaper (v1.0)

## 1. Product Summary

**WinQuickPaper** adalah aplikasi *wallpaper switcher* visual ultra-ringan untuk **Windows 10 & Windows 11** yang dibangun 100% dengan **Rust native**. Aplikasi ini membawa pengalaman *skewed parallelogram carousel* dari `HyprQuickPaper-GNOME` / `ilyamiro` serta efek transisi *circle wipe* ala Hyprland (`swww`) ke ekosistem Windows tanpa overhead Electron/WebView2/Python/GTK dan tanpa peretasan undocumented `WorkerW` yang rawan rusak di Windows 11 24H2/26H2.

---

## 2. Target Pengguna & Masalah yang Diselesaikan

- **Masalah:** Mengganti wallpaper di Windows lewat *Settings → Personalization* lambat, tidak punya preview cepat ala overlay, tidak memiliki filter warna dominan, tidak mendukung format modern seperti `.webp` secara mulus, dan aplikasi wallpaper pihak ketiga umumnya berat (RAM puluhan–ratusan MB) atau merusak desktop di update Windows 11 terbaru.
- **Solusi:** Satu tombol pintas global memunculkan overlay carousel jajar genjang transparan secara instan (< 16 ms), memungkinkan pencarian teks + filter warna dominan, lalu menerapkan wallpaper statis dengan animasi *circle wipe* GPU mulus dan kembali tidur di System Tray dengan RAM ≤ 5 MB.

---

## 3. Target Metrik Kinerja & Sumber Daya (Hard Budgets)

| Metrik | Target v1 | Catatan Audit |
| :--- | :--- | :--- |
| Ukuran Binary Release (`.exe`) | **≤ 5 MB** (ideal 2–4 MB) | Single standalone `.exe`, tanpa installer/DLL eksternal |
| Idle RAM (Tray, overlay tertutup) | **≤ 8 MB** (target ideal ≤ 5 MB) | Working Set di Windows Task Manager |
| Idle CPU / GPU | **0% CPU, 0 MB VRAM** | Semua swapchain & tekstur dilepas saat tertutup |
| Active RAM (Overlay terbuka, 500 koleksi) | **≤ 45 MB** | LRU window hanya memuat ~15 thumbnail aktif |
| Trigger-to-First-Frame Latency | **≤ 35 ms** (ideal < 16 ms) | Dari global hotkey ditekan sampai frame pertama tampil |
| Animasi Carousel & Circle Wipe | **60–144 FPS VSync** | Mengikuti refresh rate monitor aktif tanpa stutter |
| Ukuran Cache Thumbnail (500 wallpaper 4K) | **≤ 25 MB** | Thumbnail ~420px JPEG q=85 di `%LOCALAPPDATA%` |

---

## 4. Fitur Wajib v1 (Functional Requirements)

### F1 — Skewed Parallelogram Carousel Overlay
- **Layout:** Strip horizontal penuh (*full-width*) yang berada tepat di tengah vertikal monitor aktif (monitor tempat kursor mouse berada). Latar belakang di luar strip & pill **100% transparan** (*per-pixel alpha*) sehingga desktop dan wallpaper saat ini tetap terlihat jelas.
- **Kartu Jajar Genjang:**
  - Menampilkan **7 kartu terlihat** sekaligus (configurable: `5`, `7`, atau `9`, default `7`).
  - Sudut kemiringan (*skew*) ke kanan/maju sekitar **`15°`** (configurable `10°–22°`).
  - **Framing Tegak:** Gambar di dalam kartu **TIDAK BOLEH ikut miring/distorsi** — gambar dipotong *aspect-fill center-crop* dalam posisi tegak lurus, hanya bingkai/mask-nya yang berbentuk jajar genjang.
  - **Focus Tengah:** Kartu yang terpilih berada di tengah, membesar secara mulus (*spring animation*, ~1.18× lebih tinggi & ~1.12× lebih lebar dibanding kartu samping), diberi border terang `1.5–2px` dan *drop shadow* halus. Kartu samping sedikit lebih redup (~88% kecerahan) agar fokus visual langsung tertuju ke kartu tengah.
  - **Wrap-around & Persistent Selection:** Navigasi melingkar (*wrap-around*) saat koleksi ≥ 3 item, dan mengingat wallpaper terakhir yang dipilih saat overlay dibuka kembali.

### F2 — Floating Pill Bar (Pencarian + Filter Warna Dominan)
- **Posisi & Estetika:** Pill gelap semi-transparan (`rgba(20, 20, 24, 0.86)`) bersudut membulat dengan border halus `1px`, melayang ~16px tepat di atas kartu aktif tengah.
- **Search Box (Sisi Kiri Pill):**
  - Menampilkan ikon kaca pembesar dan teks pencarian.
  - Memfilter secara *real-time* (case-insensitive) berdasarkan **nama file** DAN **nama subfolder/tag** (mis. wallpaper di `D:\Wallpapers\Anime\cyber.jpg` cocok dengan pencarian `anime` maupun `cyber`).
- **Visual Color Swatch Filter (Sisi Kanan Pill):**
  - Deretan tombol swatch warna dominan:
    1. `All` (reset filter warna)
    2. `Red`
    3. `Orange`
    4. `Yellow`
    5. `Green`
    6. `Cyan`
    7. `Blue`
    8. `Purple`
    9. `Pink`
    10. `Monochrome` (hitam / abu-abu / putih)
  - Swatch yang aktif ditandai cincin/border putih kontras.
  - Mendukung kombinasi filter **Search + Color** secara bersamaan (AND logic).
- **Badge Jumlah & Empty State:**
  - Menampilkan indikator ringkas jumlah hasil (mis. `14/120`).
  - Jika hasil = 0, tampilkan pesan halus di tengah (`"No wallpapers match filter — press Esc to clear"`).

### F3 — Penerapan Wallpaper Statis (`IDesktopWallpaper`)
- Menerapkan wallpaper menggunakan Windows COM **`IDesktopWallpaper`**:
  - Default mode: terapkan ke **monitor aktif** tempat kursor berada (`Enter` / Klik kartu tengah).
  - Multi-monitor override: `Shift + Enter` menerapkan ke **semua monitor** sekaligus.
  - Scaling default: `DWPOS_FILL` (configurable: `fill | fit | stretch | center | span`).
- **Live Preview (`Space`):** Menekan `Space` langsung mempratinjau wallpaper ke desktop tanpa menutup overlay; jika user menekan `Esc` setelah preview, wallpaper dikembalikan ke wallpaper semula sebelum overlay dibuka.
- **Kompatibilitas Format Otomatis:** Jika wallpaper asli berformat `.webp` (atau format yang bermasalah pada `IDesktopWallpaper`), aplikasi otomatis mengekspor salinan `.png` lossless ke `%LOCALAPPDATA%\WinQuickPaper\applied\monitor_<n>.png` sebelum menyerahkannya ke Windows — file asli user tidak pernah diubah.

### F4 — Efek Transisi Custom (Circle Wipe ala Hyprland)
- Saat wallpaper dipilih, overlay carousel segera ditutup dan digantikan animasi transisi GPU mulus sebelum (dan menyembunyikan) pergantian wallpaper Windows:
  - **`circle_wipe` (Default):** Lingkaran bertepi halus (*feathered soft edge*) yang mengembang dari titik asal (`cursor` default, atau configurable `center` / `random`) menutupi seluruh monitor dalam ~500 ms dengan kurva `ease-out-cubic` / `ease-out-quint`.
  - **`fade`:** Cross-fade halus wallpaper baru di atas desktop lama.
  - **`wipe_left` / `wipe_right`:** Sapuan horizontal bertepi halus.
  - **`none`:** Terapkan langsung melalui `IDesktopWallpaper`.
- **Perilaku Layer & Zero Flicker:**
  - `wallpaper.transition_layer` bernilai `auto` secara default, termasuk untuk konfigurasi lama. Setelah `Win + D` atau saat desktop monitor aktif kosong, animasi terlihat di atas desktop dan di bawah Taskbar serta dock yang selalu di atas. Jika ada jendela aplikasi biasa yang menutupi monitor itu, animasi berjalan di belakang aplikasi.
  - Pilih `topmost` untuk selalu menampilkan animasi di atas aplikasi biasa, atau `behind_windows` untuk menempatkannya tepat di atas desktop. Transisi tidak mengambil fokus dan klik tetap diteruskan.
  - `IDesktopWallpaper::SetWallpaper` dipanggil tepat saat frame transisi mencapai 100% penuh (menutupi layar secara utuh), menunggu konfirmasi `WM_SETTINGCHANGE` (`SPI_SETDESKWALLPAPER`, max timeout 350 ms), lalu memudarkan (*fade-out* 120 ms) jendela transisi agar ikon desktop muncul kembali dengan mulus tanpa kedipan (*zero flicker*).

### F5 — Sistem Keyboard Shortcut & Navigasi

#### 1. Global Trigger Shortcut (OS-wide via `RegisterHotKey`)
- **Default Primer:** **`Alt + Shift + W`** (nyaman 1 tangan kiri, konflik nyaris nol di Windows 10/11, aman anti-cheat).
- **Fallback Otomatis:** **`Alt + Shift + P`** (otomatis dicoba jika primer bentrok dengan aplikasi lain, disertai notifikasi tray; menggantikan `Win+Alt+W` yang terkonfirmasi sudah dipesan oleh Windows 11 26H2).
- **Configurable:** User dapat mengubah shortcut kapan saja di `config.toml` (mis. `hotkey = "Alt+Shift+P"`).
- **Toggle Behavior:** Menekan shortcut saat overlay sedang terbuka akan langsung menutup overlay.

#### 2. Local Navigation Shortcuts (Aktif hanya saat Overlay Fokus)
Untuk mencegah bentrok antara shortcut navigasi huruf (`A`/`D`/`R`) dengan mengetik pencarian, interaksi dibagi menjadi 2 mode yang sangat jelas:

| Mode | Tombol | Aksi |
| :--- | :--- | :--- |
| **Browse (Default)** | `←` / `→`, `A` / `D`, `H` / `L`, `Mouse Wheel` | Geser ke kartu sebelumnya / berikutnya |
| **Browse** | `Shift + ←/→`, `PgUp` / `PgDn` | Lompat ±5 kartu |
| **Browse** | `Home` / `End` | Ke kartu pertama / terakhir |
| **Browse** | `Enter` atau Klik Kiri kartu tengah | Terapkan ke monitor aktif + transisi & tutup |
| **Browse** | Klik Kiri kartu samping | Geser mulus kartu tersebut ke tengah |
| **Browse** | `Shift + Enter` | Terapkan ke semua monitor + transisi & tutup |
| **Browse** | `Space` | Live preview tanpa menutup overlay |
| **Browse** | `R` | Pilih wallpaper acak (*random*) |
| **Browse** | `Tab` / `Shift+Tab` | Pindah filter warna berikutnya / sebelumnya |
| **Browse** | `1–9` / `0` | Langsung pilih swatch warna 1–9 / `0` untuk reset (`All`) |
| **Browse** | `/` atau `Ctrl + F` atau Klik Search Box | Masuk ke **Search Mode** |
| **Search Mode** | Karakter cetak / `Backspace` | Ketik / hapus kueri pencarian (filter real-time) |
| **Search Mode** | `←` / `→` / `Mouse Wheel` | Tetap bisa menggeser carousel sambil mencari |
| **Search Mode** | `Enter` | Terapkan wallpaper yang sedang di tengah & tutup |
| **Search Mode** | `Esc` | Pertama: hapus query & kembali ke Browse Mode; Kedua: tutup overlay |
| **Global/Overlay** | `Esc` (Browse Mode) / Klik area transparan / Kehilangan fokus | Tutup overlay (dan kembalikan wallpaper jika sedang `Space` preview) |

### F6 — Penyimpanan Wallpaper, Indexing, & `_Inbox` Auto-Convert Pipeline
- **Lokasi Koleksi Utama (`library_dirs`):**
  - Default: **`D:\Wallpapers`** (agar tidak membebani Disk C; otomatis dibuat saat pertama kali jalan jika belum ada).
  - User dapat menambahkan beberapa folder sekaligus di `config.toml` (mis. `["D:\\Wallpapers", "C:\\Users\\user\\Pictures\\Wallpapers"]`).
  - Subfolder di dalam library secara otomatis dibaca sebagai **tag pencarian** (mis. `D:\Wallpapers\Anime\`, `D:\Wallpapers\Minimal\`).
- **Lokasi Data & Cache Aplikasi:**
  - Default: **`%LOCALAPPDATA%\WinQuickPaper\`** berisi `config.toml`, `index.bin`, `thumbs\`, `applied\`, `logs\`.
  - Mode Portable: Jika ada file kosong `portable.flag` di folder yang sama dengan `winquickpaper.exe`, semua data & cache disimpan di `.\data\` di samping `.exe`.
- **Fitur Smart `_Inbox` Auto-Convert & Organize (`D:\Wallpapers\_Inbox`):**
  - Aktif secara default (`inbox.enabled = true`), memantau file baru yang disimpan/diunduh user ke `D:\Wallpapers\_Inbox` (bukan memantau `C:\Users\...\Downloads` mentah agar tidak salah impor screenshot/dokumen!).
  - **Pipeline otomatis (debounce 500 ms, abaikan `.tmp`/`.part`/`.crdownload`):**
    1. Validasi gambar dapat di-decode dan memenuhi resolusi minimum (`min_width = 1280`, `min_height = 720`, configurable).
    2. **Deduplikasi Konten (`blake3`):** Jika gambar identik sudah ada di library, hindari duplikasi (pindahkan ke `_Inbox\_Skipped` atau hapus sesuai config + log).
    3. **Normalisasi Format Otomatis:**
       - `.webp`, `.jfif`, `.bmp` → otomatis dikonversi ke **`.png`** atau **`.jpg` (q=95)** sesuai `inbox.target_format` (`"auto"` default: `.webp`/`.jfif`/`.bmp` tanpa transparansi → `.jpg` q=95 agar hemat disk & 100% kompatibel Windows; `.jpg`/`.png` asli yang sudah valid langsung dipindahkan tanpa re-encode agar kualitas 0% turun!).
    4. **Organisasi Rapi (`inbox.organize_mode`):**
       - `"flat"` (default, direkomendasikan): simpan rapi di `D:\Wallpapers\` dengan nama file bersih (anti-bentrok via suffix hash pendek jika nama sama); pengelompokan warna ditangani secara virtual oleh Color Filter.
       - `"aspect_ratio"` (opsional): sortir otomatis ke subfolder `16x9`, `16x10`, `Ultrawide`, `Portrait`.
    5. **Atomic Write:** Tulis ke file sementara `.tmp` lalu `rename`, sehingga tidak pernah menghasilkan file korup.
    6. Langsung mengindeks thumbnail + warna dominan sehingga muncul di carousel dalam hitungan milidetik.
- **Live File Watcher:** Perubahan langsung (tambah/hapus/rename) di `library_dirs` juga dipantau otomatis di background.

### F7 — System Tray, Autostart & Fullscreen Game Guard
- **System Tray Icon:** Klik kiri = buka picker; klik kanan = menu ringkas (`Open Picker`, `Open Wallpapers Folder`, `Open _Inbox Folder`, `Re-index Library`, `Pause in Fullscreen Games`, `Start with Windows`, `Open config.toml`, `Exit`).
- **Start with Windows:** Toggle lewat Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (tanpa butuh Administrator).
- **Fullscreen Game Guard:** Memeriksa `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN` / `QUNS_BUSY`). Bila toggle aktif dan user sedang menjalankan game fullscreen, trigger shortcut diabaikan secara aman agar tidak mengganggu gameplay.

---

## 5. Non-Goals (Eksplisit di Luar Scope v1)

- Wallpaper video / live animated wallpaper (MP4/WebM/Shader desktop permanen).
- Auto-theming warna aksen Windows / aplikasi pihak ketiga (`pywal`/`matugen`).
- Integrasi API pengunduh wallpaper online (Wallhaven/Unsplash).
- Jendela GUI Settings penuh (v1 memakai `config.toml` yang terdokumentasi rapi + menu Tray).

---

## 6. Acceptance Criteria (Definisi Sukses v1)

1. Menjalankan `winquickpaper.exe` menampilkan ikon di System Tray tanpa membuka jendela console, dengan RAM idle ≤ 8 MB.
2. Menekan `Alt + Shift + W` memunculkan strip carousel 7 kartu miring transparan secara halus di monitor tempat kursor berada; gambar di dalam kartu tegak lurus (tidak miring/gepeng) dan tidak ada kotak hitam/putih di sekitar sudut miring.
3. Klik swatch warna (mis. Red / Blue / Monochrome) dan mengetik di search bar memfilter carousel secara instan dan akurat.
4. Dalam mode `auto`, menekan `Enter` menampilkan *circle wipe* GPU setelah `Win + D` maupun di belakang jendela aplikasi yang terbuka. Taskbar tetap di atas animasi dan wallpaper berganti melalui `IDesktopWallpaper` tanpa kedipan pada Windows 11 26H2.
5. Menaruh file `.webp` ke `D:\Wallpapers\_Inbox` secara otomatis memvalidasi, mengonversi ke `.jpg`/`.png` Windows-native, memindahkannya ke `D:\Wallpapers\`, mencegah duplikasi jika ditaruh ulang, dan langsung memunculkannya di carousel.
6. Menutup overlay mengembalikan pemakaian VRAM ke ~0 dan RAM kembali ke baseline idle.
7. Seluruh unit test lulus, `cargo clippy --all-targets -- -D warnings` bersih, dan ukuran `winquickpaper.exe` release ≤ 5 MB.
