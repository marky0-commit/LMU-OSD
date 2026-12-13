# LMU Telemetry Overlay

Ultra-lightweight, standalone Windows desktop telemetry overlay for
**Le Mans Ultimate** (`LMU_Data` shared memory), written in Rust with
`eframe` (`egui`) + `windows-sys`. No WebView, no heavy dependencies.

Status: **work in progress** — no releases yet.

## Features

- Compact horizontal HUD pill (frameless, transparent, always-on-top,
  click-through): scrolling throttle/brake trace (brake turns yellow while
  ABS is actively intervening), FFB / brake / throttle bars, gear + speed,
  steering-wheel icon.
- Reads `LMU_Data` shared memory in a background thread at 60Hz under the
  SDK spin-lock; graceful waiting state when LMU is not running.
- Separate settings app (`lmu-settings.exe`): size, locked/click-through,
  auto-hide off-track, opacity. Changes apply to the running overlay live.
- Portable config: `lmu-overlay-config.txt` stored beside the exes.
- Release profile tuned (`lto`, `codegen-units = 1`, `strip`) — overlay
  exe is ~3.9 MB. Near-zero CPU/GPU when idle; repaint only on new
  telemetry samples, capped at 30fps while driving.

## Build

Requirements: Windows, Rust (stable).

```powershell
cargo build --release
```

Outputs in `target\release\`:

- `lmu-telemetry-overlay.exe` — the HUD
- `lmu-settings.exe` — settings app

Keep both exes in the **same folder** (config is stored next to them).

## Usage

1. Launch `lmu-settings.exe`, pick size/lock/opacity, click
   **Launch / restart overlay**.
2. Start Le Mans Ultimate (borderless/windowed recommended so the overlay
   can composite on top), enter a session and drive — the pill shows live
   trace, pedals/FFB, gear and speed.
3. The pill auto-hides off-track (menu/desktop) and returns when driving.
   Drag it into place while unlocked (uncheck "Locked" in settings).

## Project structure

| Path | Purpose |
|---|---|
| `src/main.rs` | Overlay app + LMU shared-memory reader |
| `src/bin/settings.rs` | Settings app |
| `src/lib.rs` | Shared portable config load/save |
| `assets/wheel.rgba` | Embedded steering-wheel texture (256×256 RGBA) |
| `TASKS.md` | Development task log |

## License

MIT — see [LICENSE](LICENSE). Copyright (c) 2026 Mark Harvey Dolera.
