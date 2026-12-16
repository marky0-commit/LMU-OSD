# PLAN — LMU-OSD (compact, current state)

Status: **working — v1.0.0 released 2026-12-14.** `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (verified working)

- Overlay pill: trace (time-based, smoothed, ABS yellow), brake/throttle bars, gear+speed, wheel icon. Plain rectangle pill.
- Settings window opens with the overlay and reopens from tray → Settings (always on top, focused): size / locked / auto-hide / opacity / background dim. Custom `bg.bmp` (whole pill) + `wheel.bmp` skins, live reload. Tray menu: Show/Hide, Settings, Quit. Single exe total.
- Portable config beside the exe (`lmu-osd-config.txt`; pre-rename `lmu-overlay-config.txt` still loads and migrates). Single-instance. Auto-hide off-track (draw-nothing, window never moves).

## Next queue (post-v1.0.0, surveyed 2026-12-16 — one feature at a time)

1. **Pedal bars customization** (FEATURES item 11) — built 2026-12-16 (§108): "Show pedal %" toggle default hidden → full-canvas-height bars + 0%/100% ticks; owner test pending.
2. **Gear RPM shift indicator** (FEATURES item 12) — gear white → red at ~95% max RPM + thin red RPM bar above gear; max RPM from telemetry with learned-upshift fallback.
3. **Performance pass** (FEATURES item 13) — adaptive fps (30 changing / ~15 steady), fix Settings-open idle repaint (~26% of a core measured), draw cuts, RAM best effort; target GPU <1% driving.
- Deferred past v1: ABS/TC labels, trace source toggle (only if owner approves later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
