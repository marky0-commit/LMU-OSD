# PLAN — LMU-OSD (compact, current state)

Status: **working, v1.0.0 release in prep (owner-directed 2026-12-14), private repo until release.** `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (verified working)

- Overlay pill: trace (time-based, smoothed, ABS yellow), brake/throttle bars, gear+speed, wheel icon. Plain rectangle pill.
- Settings window opens with the overlay and reopens from tray → Settings (always on top, focused): size / locked / auto-hide / opacity / background dim. Custom `bg.bmp` (whole pill) + `wheel.bmp` skins, live reload. Tray menu: Show/Hide, Settings, Quit. Single exe total.
- Portable config beside the exe (`lmu-osd-config.txt`; pre-rename `lmu-overlay-config.txt` still loads and migrates). Single-instance. Auto-hide off-track (draw-nothing, window never moves).

## Next queue (priority order)

1. **Settings guide + outline toggle** (FEATURES item 6) — build, polish, owner-test.
2. **Settings organization pass** (FEATURES item 7) — build, polish, owner-test.
3. **Rename to LMU-OSD + minimal logo** (FEATURES item 8) — build, polish, owner-test.
4. **Cleanup pass** (FEATURES item 9) — remove redundant/useless code + stale docs, full verification, nothing breaks.
5. **Final perf numbers** (owner in LMU): CPU/GPU/RAM driving vs PRIORITIES budgets.
6. **Release v1.0.0**: version bump to `1.0.0`, README final + owner screenshots, final clippy/test/release verification, tag `v1.0.0`, GitHub release with the single exe.
- Deferred past v1: ABS/TC labels, trace source toggle (only if owner approves later).

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
