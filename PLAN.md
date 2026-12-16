# PLAN — LMU-OSD (compact, current state)

Status: **v2.0 native Win32 + Direct2D rewrite built on branch `v2-d2d` (2026-12-16); v1.0.0 remains on `main`.** See `REWRITE_PLAN.md`. `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (v2.0 on `v2-d2d` — verified locally, owner live LMU test pending)

- Native Win32 + Direct2D + DirectWrite (`windows 0.58`), zero `eframe`/`egui`/OpenGL/`winit`. Release exe **488.5 KB** (was 4.19 MB).
- Measured locally (125% DPI, isolated temp copy): idle with Settings open **0.0156 s CPU / 6 s** (was 1.55 s — 100× drop), auto-hidden **0.0000 s CPU / 4 s**, RAM **52–56 MB WS / 58–60 MB private** (was 113 MB WS / 222 MB private).
- Full feature + config parity: trace (time-based, smoothed, batched ABS yellow), 3-segment pixel-snapped brake/throttle bars (optional `%`, 1-physical-px panel borders), gear + speed + RPM shift indicator, rotated wheel, custom `bg.bmp`/`wheel.bmp` (load-time downscaled, live reload), `LWA_ALPHA` opacity/hide, `WS_EX_TOOLWINDOW` off-track hide, `Win+D` restore, `WS_EX_NOACTIVATE` (no focus theft), tray icon/menu, native Win32 Settings window (zero GPU context).

## Next

- Owner live LMU driving test on `v2-d2d` (`target\release\lmu-osd.exe`): verify driving CPU/GPU/RAM in Task Manager, trace smoothness, ABS yellow, RPM shift bar, custom `bg.bmp`/`wheel.bmp`, drag/lock, `Win+D`, tray Settings.
- Merge `v2-d2d` → `main` after owner sign-off; tag/release `v2.0.0` only when owner explicitly says go.
- Deferred past v2.0: ABS/TC labels, trace source toggle (only if owner approves later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
