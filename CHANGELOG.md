# Changelog

This project follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- A reproducible, offscreen Direct2D gallery and demo, plus an overview of the rendering and import pipelines.

## [1.0.1] - 2026-12-30

### Fixed

- Circle Wipe stays visible after **Win+D** raises the desktop. Smart Z-Order places the transition below existing topmost windows when the desktop is showing.

### Added

- `wallpaper.transition_layer` accepts `auto` (default), `topmost` and `behind_windows`. Existing configurations use automatic placement.
- Regression tests check window order and read back the Circle Wipe mask after presenting an empty first frame.

## [1.0.0] - 2026-12-30

### Added

- Native Rust tray app for Windows with a global shortcut, portable mode and per-monitor wallpaper selection.
- A Direct2D carousel with spring scrolling, text search and color filters, composited through DirectComposition.
- Circle Wipe, fade and directional transitions with a Windows desktop wallpaper handoff.
- Recursive folder indexing, cached thumbnails and optional `_Inbox` imports with duplicate detection.
