# LMU-OSD

<p align="center"><img src="assets/logo.png" width="128" alt="LMU-OSD logo"></p>

Ultra-lightweight, standalone Windows desktop telemetry overlay for
**Le Mans Ultimate** (`LMU_Data` shared memory), written in Rust with
native **Win32 + Direct2D + DirectWrite** (`windows` crate). No WebView, no OpenGL, no heavy dependencies.

Status: **v2.1.0 released 2026-12-17** (native Win32 + Direct2D; v2.0.0 released 2026-12-16, v1.0.0 released 2026-12-14).

## Screenshot

![LMU-OSD overlay in Le Mans Ultimate](assets/screenshot.png)

## Features

- Compact horizontal HUD pill (frameless, transparent, always-on-top,
  click-through): scrolling throttle/brake trace (unfiltered driver input or
  optional TC/ABS-filtered trace; brake turns yellow while ABS is actively
  intervening), brake / throttle bars, gear + speed (`km/h` or `mph`; forward
  gears white, turn red with a thin RPM shift bar above near max RPM — uses
  car max RPM from telemetry, or learned from your upshifts as fallback; gear,
  speed, and unit turn yellow when pit speed limiter is active), auto-synced
  steering-wheel icon (raw steering + per-car lock range with fallback slider)
  + optional FFB clip dot.
- Reads `LMU_Data` shared memory in a background thread at 60Hz under the
  SDK spin-lock; graceful waiting state when LMU is not running.
- Built-in dark-mode native Win32 settings window + system-tray icon/menu
  (Show/Hide, Settings, Quit): size, locked/click-through, auto-hide off-track,
  opacity, background dim, steering lock fallback, text outline, panel borders
  (thin dark outline around the trace canvas and each bar segment), pedal %
  numbers toggle (off = full-height bars; caps mark 1%-used / 100%), speed in
  mph, filtered trace (TC/ABS), FFB clip dot, and Reset position. Changes apply
  instantly. Single exe — no separate settings app.
- Portable config: `lmu-osd-config.txt` stored beside the exe. Optional
  custom wheel image: drop a 32-bit BMP named `wheel.bmp` beside the exe
  (square, centered - rules in `FEATURES.md`); embedded wheel is the default.
  Optional background: drop a BMP named `bg.bmp` beside the exe (whole pill,
  top-cropped, never stretched; dim slider in Settings).
- Release profile tuned (`lto`, `codegen-units = 1`, `strip`) — overlay
  exe is **~490 KB**. Event-driven Win32 loop (`GetMessageW`): 0% CPU/GPU
  when idle/hidden; live in LMU **<1% GPU**, **~0.5% avg CPU**, **~36 MB RAM**
  (adaptive 30 fps while inputs change, 15 fps steady, 0 fps when paused/frozen).

## Build

Requirements: Windows, Rust (stable).

```powershell
cargo build --release
```

Output in `target\release\`:

- `lmu-osd.exe` — HUD + settings + tray, all in one exe

Config is stored beside the exe (`lmu-osd-config.txt`), so the exe
stays portable — copy it anywhere and settings travel with it.

## Usage

1. Launch `lmu-osd.exe` — the settings window opens with the
   overlay. It reopens from the tray icon → **Settings** at any time (icon may
   sit under the `^` overflow in the taskbar tray area).
2. Start Le Mans Ultimate (borderless/windowed recommended so the overlay
   can composite on top), enter a session and drive — the pill shows live
   trace, pedals, gear and speed.
3. The pill auto-hides off-track (menu/desktop) and returns when driving.
   Drag it into place while unlocked (uncheck "Locked" in settings).

## Project structure

| Path | Purpose |
|---|---|
| `src/main.rs` | Win32 pill window + event loop + auto-hide/topmost/watcher |
| `src/render.rs` | Direct2D + DirectWrite HUD renderer |
| `src/settings.rs` | Native Win32 Settings window |
| `src/tray.rs` | System-tray icon & menu |
| `src/telemetry.rs` | `LMU_Data` 60 Hz shared-memory reader |
| `src/bmp.rs` | Custom `bg.bmp` / `wheel.bmp` decoder, crop, downscale |
| `src/layout.rs` | Pure layout, pixel-snapping & color math |
| `src/lib.rs` | Shared portable config load/save |
| `assets/wheel.rgba` | Embedded steering-wheel texture (128×128 RGBA) |
| `assets/logo.ico` / `assets/logo.png` | Minimal logo (exe + tray + window icon + docs) |
| `REWRITE_PLAN.md` | v2.0 Direct2D rewrite blueprint |
| `TASKS.md` | Development task log |
| `FEATURES.md` | Custom-image guide + feature work list |

## License

MIT — see [LICENSE](LICENSE). Copyright (c) 2026 Mark Harvey Dolera.
