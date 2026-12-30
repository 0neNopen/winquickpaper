# How WinQuickPaper works

The tray app owns the message loop. A picker or transition owns its graphics resources for just the time it is visible.

```mermaid
flowchart TD
    F[Library folders and _Inbox] --> I[Index and import worker]
    I -->|Entries and cached thumbnails| S[Session]
    W[Win32 hotkey and tray messages] --> S
    S --> B[Browser state, filters and spring]
    B --> P[Carousel and search pill]
    S --> D[Image decoder]
    D --> P
    D --> T[Transition]
    P --> G[Direct2D and DirectWrite on D3D11]
    T --> G
    G --> C[DXGI swap chain and DirectComposition]
    T -->|Reveal complete| A[IDesktopWallpaper]
    A -->|Change notification or timeout| S
```

## From shortcut to frame

`RegisterHotKey` delivers `WM_HOTKEY` to the hidden host window. The fullscreen guard checks Windows notification state. The session opens the picker on the monitor under the pointer, with per-monitor DPI scaling. Background workers handle indexing and decoding so the UI thread can keep processing input.

The index stores filenames, folder tags, thumbnail keys and a compact color mask. The color engine classifies sampled pixels by HSV hue, giving saturated pixels more weight. Low-saturation, near-black and near-white samples can vote for Monochrome. The strongest bucket sets one bit. A runner-up with at least 22% of total weight sets another. Search combines a bit test with a case-insensitive match on the filename or folder tags.

A damped spring moves a fractional selection index toward the requested card. Each card has an `ID2D1PathGeometry` parallelogram. Direct2D pushes that shape as a layer mask and draws an upright, aspect-filled center crop through it. Hit testing uses the same four vertices. Drawing from farthest to nearest leaves the enlarged center card, shadow and outline on top.

## Graphics lifetime

`Surface` creates a BGRA-capable Direct3D 11 device, falling back to WARP when needed. Direct2D draws into a premultiplied-alpha DXGI swap chain. DirectComposition binds it to a transparent window. The picker allocates only the visible strip and caches at most 15 thumbnail bitmaps.

Closing the picker drops its cache and surface. A transition owns a separate full-monitor surface and image. After the handoff or cancellation, the context unbinds its target, the composition root detaches and the swap chain and device are released before window destruction. The tray keeps no rendering surfaces or textures. With no animation running the message loop can sleep.

## Circle Wipe and Smart Z-Order

The renderer expands a feathered radial opacity mask to the farthest corner. For Fill, the crop matches the Windows aspect-fill calculation. Once the reveal is opaque, the app applies the image through `IDesktopWallpaper`, waits for `WM_SETTINGCHANGE` or a bounded timeout, then fades the overlay away.

On Windows 11 24H2 and 26H2, desktop stacking matters. **Win+D** can raise the shell above ordinary windows. In `auto` mode the app walks the Z-order to the shell, ignoring its own windows, minimized, hidden and cloaked windows, tools, topmost windows and windows outside the target monitor.

| Visible state on the target monitor | Placement | Explicit setting |
| --- | --- | --- |
| Desktop showing | `TopmostBelowShell` places the overlay above the raised desktop and below existing topmost bars and docks. | `topmost` |
| An ordinary app covers part of the desktop | `AboveDesktop` places the overlay just above the desktop, behind apps. | `behind_windows` |

Shell inspection is read-only. The transition window is click-through and never takes focus.

## Atomic imports

The watcher debounces changes in the dedicated `_Inbox`, ignores partial downloads and waits for a stable file. The worker checks BLAKE3 hashes, decodes the image, validates dimensions and normalizes its format. It checks the output hash again before writing a temporary file in the destination directory. After a flush, a non-replacing rename publishes the finished file. Name collisions receive a suffix.

Only a successful import consumes the inbox source or moves it to `_Processed`. Duplicates, unreadable images and undersized inputs go to `_Skipped`. Normal library files stay untouched. A WebP selected directly from a library gets a separate PNG in the application cache for Windows.

## Reproducing the gallery

[The sandbox example](../examples/sandbox_demo.rs) binds the same Direct2D context to an offscreen bitmap. It uses synthetic monitor geometry and procedural images. Readback converts premultiplied BGRA to straight RGBA for compositing over a simulated desktop. This exercises real drawing code without opening the picker, registering a hotkey or applying wallpaper. The simulated taskbar illustrates layering. Live shell placement is covered separately by Win32 tests.
