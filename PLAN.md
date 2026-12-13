# PLAN — LMU Telemetry Overlay (compact, current state)

Status: **working, private repo, no release.** `TASKS.md` = history log. `PRIORITIES.md` = locked principles (do not edit without owner instruction).

## Now (verified working)

- Overlay pill: trace (time-based, smoothed, ABS yellow), F/B/T bars, gear+speed, wheel icon. Semicircle cap via window region.
- Settings window inside the overlay exe (tray → Settings): size / locked / auto-hide / opacity. Tray menu: Show/Hide, Settings, Quit. Single exe total.
- Portable config beside exes (`lmu-overlay-config.txt`). Single-instance. Auto-hide off-track (draw-nothing, window never moves).

## Next queue (priority order)

1. **Live verification leftovers** (owner in LMU): FFB bar saturation at 12 Nm scale; GPU/CPU numbers while driving vs PRIORITIES budgets.
2. **ABS/TC active labels** — tiny `ABS`/`TC` indicators fed by `abs_active` @746 / `tc_active` @747. Only if owner approves.
3. **Trace source toggle** — unfiltered (feet) vs filtered (applied). Only if owner approves.
4. **Release prep (only when owner says go)**: version bump, README screenshots, tag `v0.1.0`, GitHub release with the single exe.

## Known limits (accepted)

- Exclusive fullscreen may hide overlay — use borderless/windowed.
- FFB scale fixed 12 Nm (may saturate; rescale after live data).
- Scale presets only (no free resize); pill restores to saved position.

## Parked / rejected

- Off-screen parking (restore unreliable) — replaced by draw-nothing hide.
- Hotkey controls (removed §22; tray/settings only).
- Lap delta / tyres / fuel / standings — scope creep, out.
