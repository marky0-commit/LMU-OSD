# PLAN — LMU-OSD (compact, current state)

Status: **v2.0.0 native Win32 + Direct2D rewrite complete and verified live in LMU (2026-12-16).** See `REWRITE_PLAN.md`. `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (v2.0.0 on `main` — verified live in LMU)

- Native Win32 + software Direct2D + DirectWrite (`windows 0.58`), zero `eframe`/`egui`/OpenGL/`winit`. Release exe **~490 KB** (was 4.19 MB).
- Verified live in LMU (16 cores): **0.05–1.07% CPU** (avg 0.51%), **0.69–0.85% GPU** (<1% target hit; avg 0.77%), **35.5–36.1 MB WS / 67–68.5 MB private** (was 113 / 222 MB), auto-hidden **0.00% CPU**.
- Full feature + config parity: trace (time-based, smoothed, batched ABS yellow), 3-segment pixel-snapped brake/throttle bars (optional `%`, 1-physical-px panel borders), gear + speed + RPM shift indicator, rotated wheel, custom `bg.bmp`/`wheel.bmp` (load-time downscaled, live reload), `LWA_ALPHA` opacity/hide (skipped at 100% visible), `WS_EX_TOOLWINDOW` off-track hide, `Win+D` restore, `WS_EX_NOACTIVATE` (no focus theft), tray icon/menu, native Win32 Settings window (zero GPU context).

## Next (post-v2.0.0 queue — planned 2026-12-16, one item at a time, zero perf regression)

- v2.0.0 released 2026-12-16 (`https://github.com/marky0-commit/LMU-OSD/releases/tag/v2.0.0`).
1. **Fix steering wheel sync** (FEATURES item 19, done 2026-12-16 §122, owner checked) — raw `unfiltered_steering` (@404) + auto per-car `mPhysicalSteeringWheelRange` (@692, `180–1080°`) with `steer_deg` fallback (`540°`, Settings slider).
2. **Speed unit toggle (`km/h` ↔ `mph`)** (FEATURES item 20, built 2026-12-16 §123, owner test pending) — `mph=0/1` (default `0`), Settings checkbox, 1 multiply + cached label.
3. **Filtered vs unfiltered trace toggle** (FEATURES item 21, built 2026-12-16 §124, owner test pending) — `filtered=0/1` (default `0`), reads existing `Vehicle` @420/@428, shows TC/ABS-applied vs raw pedals.
4. **FFB clip dot** (FEATURES item 22, built 2026-12-17 §125, owner test pending) — reads existing `Vehicle` @452 (`steering_shaft_torque`), tiny red dot near wheel when `|torque| >= 12 Nm`, toggleable `ffb_clip=0/1`.
5. **Settings polish** (FEATURES item 23, built 2026-12-17 §126, owner test pending) — Win32 dark mode (`DWMWA_USE_IMMERSIVE_DARK_MODE` + dark brush/text) + "Reset position" button (bottom-center of work area, zero driving cost).
6. **Pit speed limiter yellow gear + speed + unit** (FEATURES item 24, built 2026-12-17 §128, owner test pending) — reads `mSpeedLimiter` (`u8` @604); gear + speed + `km/h`/`mph` turn `YELLOW` when active, zero perf cost.
- Deferred: TC/ABS badges, clutch bar (only if owner asks later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
