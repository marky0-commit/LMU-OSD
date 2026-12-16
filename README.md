# LMU-OSD

<p align="center"><img src="assets/logo.png" width="128" alt="LMU-OSD logo"></p>

Ultra-lightweight, standalone Windows desktop telemetry overlay for
**Le Mans Ultimate** (`LMU_Data` shared memory), written in Rust with
`eframe` (`egui`) + `windows-sys`. No WebView, no heavy dependencies.

Status: **v1.0.0 released 2026-12-14**.

## Screenshot

![LMU-OSD overlay in Le Mans Ultimate](assets/screenshot.png)

## Features

- Compact horizontal HUD pill (frameless, transparent, always-on-top,
  click-through): scrolling throttle/brake trace (brake turns yellow while
  ABS is actively intervening), brake / throttle bars, gear + speed
  (forward gears white, turn red with a thin RPM shift bar above near max
  RPM — uses car max RPM from telemetry, or learned from your upshifts as
  fallback), steering-wheel icon.
- Reads `LMU_Data` shared memory in a background thread at 60Hz under the
  SDK spin-lock; graceful waiting state when LMU is not running.
- Built-in settings window + system-tray icon/menu (Show/Hide, Settings,
  Quit): size, locked/click-through, auto-hide off-track, opacity,
  background dim, text outline, panel borders (thin dark outline around the
  trace canvas and each bar segment), pedal % numbers toggle (off = full-height
  bars; caps mark 1%-used / 100%). Changes apply instantly. Single exe — no separate settings app.
- Portable config: `lmu-osd-config.txt` stored beside the exe. Optional
  custom wheel image: drop a 32-bit BMP named `wheel.bmp` beside the exe
  (square, centered - rules in `FEATURES.md`); embedded wheel is the default.
  Optional background: drop a BMP named `bg.bmp` beside the exe (whole pill,
  top-cropped, never stretched; dim slider in Settings).
- Release profile tuned (`lto`, `codegen-units = 1`, `strip`) — overlay
  exe is ~4.2 MB. Near-zero CPU/GPU when idle; repaint only on new
  telemetry samples, capped at 30fps while driving.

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
| `src/main.rs` | Overlay app + tray + settings window + LMU reader |
| `src/lib.rs` | Shared portable config load/save |
| `assets/wheel.rgba` | Embedded steering-wheel texture (128×128 RGBA) |
| `assets/logo.rgba` / `assets/logo.png` | Minimal logo (tray icon + docs) |
| `TASKS.md` | Development task log |
| `FEATURES.md` | Custom-image guide + feature work list |

## License

MIT — see [LICENSE](LICENSE). Copyright (c) 2026 Mark Harvey Dolera.
