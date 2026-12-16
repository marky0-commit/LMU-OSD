# PLAN — LMU-OSD (compact, current state)

Status: **working — v1.0.0 released 2026-12-14.** `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (verified working)

- Overlay pill: trace (time-based, smoothed, ABS yellow), brake/throttle bars, gear+speed, wheel icon. Plain rectangle pill.
- Settings window opens with the overlay and reopens from tray → Settings (always on top, focused): size / locked / auto-hide / opacity / background dim. Custom `bg.bmp` (whole pill) + `wheel.bmp` skins, live reload. Tray menu: Show/Hide, Settings, Quit. Single exe total.
- Portable config beside the exe (`lmu-osd-config.txt`; pre-rename `lmu-overlay-config.txt` still loads and migrates). Single-instance. Auto-hide off-track (draw-nothing, window never moves).

## Next queue (post-v1.0.0, surveyed 2026-12-16 — one feature at a time)

1. **Pedal bars customization** (FEATURES item 11) — built 2026-12-16 (§108/§109/§113): "Show pedal %" toggle default hidden → full-canvas-height 3-segment bars (top 100% cap, body, bottom 1%-used cap; 4px logical caps, 1 physical px show-through gaps at any DPI); owner test pending.
2. **Panel borders** (FEATURES item 12) — built 2026-12-16 (§112): dark ~50% black 1-physical-px crisp-snapped outline around graph canvas + each bar segment; Settings "Panel borders" toggle default ON; owner test pending.
3. **Gear RPM shift indicator** (FEATURES item 13) — built 2026-12-16 (§114): gear white → red at ≥95% max RPM + thin red RPM bar above gear (fills with RPM); max RPM from telemetry @532 with learned-upshift fallback; owner test pending.
4. **Performance pass** (FEATURES item 14) — adaptive fps (30 changing / ~15 steady), fix Settings-open idle repaint (~26% of a core measured), draw cuts, RAM best effort; target GPU <1% driving.
- Deferred past v1: ABS/TC labels, trace source toggle (only if owner approves later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
