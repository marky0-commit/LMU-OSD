# PLAN — LMU-OSD (compact, current state)

Status: **v1.0.0 released 2026-12-14 (`eframe`/OpenGL). Planning v2.0 native Win32 + Direct2D rewrite** — see `REWRITE_PLAN.md`. `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (verified working on `main` — `eframe`/OpenGL)

- Overlay pill: trace (time-based, smoothed, ABS yellow), 3-segment brake/throttle bars (optional `%`, 1-physical-px panel borders), gear+speed+RPM shift indicator, wheel icon. Plain rectangle pill.
- Settings window opens with the overlay and reopens from tray → Settings (always on top, focused): size / locked / auto-hide / opacity / background dim / text outline / show pedal % / panel borders. Custom `bg.bmp` (whole pill) + `wheel.bmp` skins, live reload. Tray menu: Show/Hide, Settings, Quit. Single exe total.
- Portable config beside the exe (`lmu-osd-config.txt`; pre-rename `lmu-overlay-config.txt` still loads and migrates). Single-instance. Auto-hide off-track (`LWA_ALPHA=0` + `WS_EX_TOOLWINDOW`, window never moves).

## Next queue — v2.0 Native Win32 + Direct2D Rewrite (planned 2026-12-16, one phase at a time)

Full blueprint in `REWRITE_PLAN.md`. Target: **<1% GPU driving, <1% CPU driving, 0% idle, ~10–25 MB RAM, <1 MB exe**, 100% feature + config parity, zero `winit`/OpenGL interruption while playing LMU. Developed on branch `v2-d2d`.

1. **Phase 1 — Core extraction** — decouple `src/lib.rs` from `egui`, extract `telemetry.rs`, `bmp.rs` (with load-time downscale), `layout.rs` + migrate unit tests.
2. **Phase 2 — Native Win32 pill + Direct2D/DirectWrite renderer** — drop `eframe`/`raw-window-handle`, implement Win32 layered/topmost/click-through pill + full Direct2D HUD + tray + adaptive 30/15/0 fps + batched ABS polylines.
3. **Phase 3 — Native Win32 Settings window** — native Win32 controls (zero GPU/OpenGL context), instant live apply, `force_foreground`, DPI-aware.
4. **Phase 4 — Verification, perf benchmark & cleanup** — before/after perf numbers in LMU, docs aligned, merge `v2-d2d` → `main` after owner sign-off.
- Deferred past v2.0: ABS/TC labels, trace source toggle (only if owner approves later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
