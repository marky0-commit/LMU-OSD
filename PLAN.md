# PLAN — LMU-OSD (compact, current state)

Status: **v2.0.0 native Win32 + Direct2D rewrite complete and verified live in LMU (2026-12-16).** See `REWRITE_PLAN.md`. `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (v2.0.0 on `main` — verified live in LMU)

- Native Win32 + software Direct2D + DirectWrite (`windows 0.58`), zero `eframe`/`egui`/OpenGL/`winit`. Release exe **~490 KB** (was 4.19 MB).
- Verified live in LMU (16 cores): **0.05–1.07% CPU** (avg 0.51%), **0.69–0.85% GPU** (<1% target hit; avg 0.77%), **35.5–36.1 MB WS / 67–68.5 MB private** (was 113 / 222 MB), auto-hidden **0.00% CPU**.
- Full feature + config parity: trace (time-based, smoothed, batched ABS yellow), 3-segment pixel-snapped brake/throttle bars (optional `%`, 1-physical-px panel borders), gear + speed + RPM shift indicator, rotated wheel, custom `bg.bmp`/`wheel.bmp` (load-time downscaled, live reload), `LWA_ALPHA` opacity/hide (skipped at 100% visible), `WS_EX_TOOLWINDOW` off-track hide, `Win+D` restore, `WS_EX_NOACTIVATE` (no focus theft), tray icon/menu, native Win32 Settings window (zero GPU context).

## Next

- v2.0.0 released 2026-12-16 (`https://github.com/marky0-commit/LMU-OSD/releases/tag/v2.0.0`).
- Deferred past v2.0: ABS/TC labels, trace source toggle (only if owner approves later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
