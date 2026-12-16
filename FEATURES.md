# FEATURES — custom images guide + work list

Custom-image features are built (work-list items 1 + 3). This file is the
user guide for customizing plus the remaining work list. `PRIORITIES.md` still governs: no heavy deps, exe < 5 MB,
RAM ~50 MB, no behavior regressions.

---

## ⚠️ User guide — image requirements (read before customizing)

> **Built.** These are the rules custom images must follow. Files take effect
> live (~1s) when dropped beside the exe; removing them restores the default look.

### Background image (`bg.bmp`)

| Rule | Requirement |
|---|---|
| Filename | Exactly `bg.bmp`, in the **same folder as the exe** |
| Format | BMP, 24-bit or 32-bit, **static image only** (no GIF/video). PNG/JPEG only if a future build announces it — do not rename a `.png` to `.bmp` |
| Best ratio | **4.3:1** — the pill is 430×100. Good sizes: `1290×300`, `1720×400`, `2048×476` |
| Max size | 2,097,152 pixels total (~1080p), each side ≤4096. Larger files are rejected and the default background is used |
| Any other ratio | Accepted, **never stretched**. The image is cover-cropped anchored to the **upper third**: faces/subject near the top survive, the bottom is cropped (a 16:9 photo keeps roughly its top 41% band, portrait loses more). Keep the subject top-center; text/logos near the bottom **will be cut off** |
| Brightness | Busy/bright photos make the speed numbers and trace hard to read. Use the dim slider (default 60%) — don't set it near 0% on a photo |

### Wheel image (`wheel.bmp`)

| Rule | Requirement |
|---|---|
| Filename | Exactly `wheel.bmp`, in the **same folder as the exe** |
| Format | BMP **32-bit with transparent background** (locked decision). `BI_RGB` or `BI_BITFIELDS` with standard BGRA masks both accepted. A 24-bit BMP has no transparency, so it shows as a solid square box rotating over the pill |
| Best size | **Square, 1:1** — `512×512` recommended, `256×256` minimum usable. Smaller = blurry when enlarged |
| Max size | `1024×1024`. Larger files are rejected and the embedded wheel is used |
| Centered | The wheel's center **must be the image's center** — cropping and rotation use the image middle. Off-center wheels get cut or rotate around the wrong point |
| Non-square images | Center-cropped to a square, **never stretched**. A wide image loses its left/right edges — the rim can be cut |
| Background of the image | Transparent around the wheel, so the pill/background shows through. A full photo background rotates as a square plate — avoid |

### Do / Don't checklist

- ✅ Do: put `bg.bmp` / `wheel.bmp` next to the exe, exact names, recommended sizes above.
- ✅ Do: keep the important subject in place (background upper third, wheel dead center).
- ✅ Do: test at default dim first; raise dim if numbers wash out.
- ❌ Don't: rename files to fake the format (`.png` → `.bmp` will not load).
- ❌ Don't: put text, logos, or the wheel rim near any edge — edges are cropped.
- ❌ Don't: expect animation — one static frame only.
- ↩️ Removing `bg.bmp` / `wheel.bmp` at any time returns the default look — nothing breaks.
- If an image doesn't appear: check exact filename, folder, format, and size limits first — the overlay falls back to defaults instead of crashing.

---

## 1. Custom telemetry background image

**Ask:** replace the flat pill background / graph canvas color with a user-chosen image.

**Verdict: feasible.** The overlay already draws everything into one transparent,
always-on-top window and the whole window is dimmed with Win32 `LWA_ALPHA`
(`SetLayeredWindowAttributes`) every frame. Drawing a texture instead of a solid
`rect_filled` changes one draw call; opacity, auto-hide, click-through, drag and
30 fps repaint are untouched because they operate on the window, not on the fill.

Current fills that would be covered by the image:

| Element | Today |
|---|---|
| pill background | solid `rgb(18,18,20)` |
| trace canvas | solid `TRACK_C` `rgb(44,44,48)` |
| bar tracks | same `TRACK_C` |

### Design questions (owner decides)

1. **Scope (decided: whole pill):** one continuous image behind everything,
   semi-dark canvas/tracks over it (see Decisions at the end).
2. **Image format:** this is the only real cost.
3. **Dim amount:** text and the green/red trace need contrast over photos.

### Format options

| Option | File types | Extra exe | Effort | Notes |
|---|---|---|---|---|
| A. Raw RGBA beside exe | `.rgba` (headerless) | ~0 KB | tiny | same trick as `assets/wheel.rgba`; user must convert (irfanview/ffmpeg one-liner) |
| B. BMP only | `.bmp` 24/32-bit | ~20–40 KB | small | Paint "Save as → 24-bit BMP" works; trivial parser, no dep |
| C. Add `image` crate (png/jpg) | `.png`, `.jpg` | ~600–900 KB | medium | friendliest, but exe is ~4.2 MB today — may cross the 5 MB budget |
| D. Embedded preset images | built in | +size per image | medium | no user files, grows exe, least flexible |

Recommendation: **B first** (plus keep `.rgba` as a fallback). Ship C later only if the
owner accepts the exe size, or if the PNG-only slice of `image` stays under ~300 KB.

### How it would work

- Files beside the exe, portable, like the config:
  - `bg.bmp` — anything the user drops there
  - `wheel.bmp` (see feature 2)
- Missing / unreadable / wrong size → keep today's solid colors. Never crash.
- **Size limit (implemented):** decode cap 2,097,152 pixels total, each side
  ≤4096; anything larger → reject with fallback. Decode copy is transient
  (load/reload only); the cropped texture is what stays resident.
- **Aspect — never stretch (owner rule):** pill is ~4.3:1, most images won't match.
  The image keeps its own width:height ratio, always — it is never squeezed or
  stretched to the pill's shape. **Cover-crop:** scale proportionally until the pill
  is fully covered, crop the overflow off-screen (a UV window over the texture, not
  a pixel resize). Result: no distortion, no letterbox bands; the price is cropped
  edges. Pill aspect is fixed (430×100 at every scale preset), so the crop is computed
  once per image. An image smaller than the pill is upscaled proportionally (slightly
  soft, never warped). Rejected alternative: contain/fit — keeps the whole image but
  leaves empty bands over the pill color, which looks broken.
- **Dim/contrast:** draw image, then one translucent black scrim (slider 0–90%,
  default ~60%) under the text and trace. Without it, white speed text and the thin
  trace lines get lost on bright photos.
- **Opacity:** unchanged. The slider still dims the entire window through `LWA_ALPHA`,
  so the image dims exactly like the current background. Do not try per-pixel alpha for
  the image — that is what DWM discards over some fullscreen flip surfaces.
- **Live reload:** reuse the existing 1 s config-mtime poll; when `bg.bmp` / `wheel.bmp`
  changes, reload the texture. No restart needed.
- **Canvas/bar treatment (decided):** semi-dark translucent fills over the
  image (canvas ≈50% black, bar tracks translucent dark), under the 60%
  whole-pill dim. Telemetry drawn after stays opaque/vivid.

### Config sketch (portable, same file)

```text
bg=bg.bmp
bg_dim=0.60
outline=1
```

No `bg=` line → today's exact look (default path must stay byte-identical).

### Cost estimate (BMP path)

- Loader + texture upload + scrim: ~60–100 lines, ~20–40 KB exe.
- Per frame: one extra textured quad (~0 cost next to the trace polylines), 30 fps cap unchanged.
- RAM: image stays as one GPU texture; 2048×512 RGBA ≈ 4 MB VRAM, not Java heap.
- Startup: decode once, plain `Vec<u8>` then dropped.

### Acceptance checks

- No `bg.bmp` → pixel-identical to today.
- Corrupt/oversized/huge file → falls back, no crash, no freeze.
- **No distortion:** a 16:9 and a portrait test image both fill the pill with shapes
  unsqueezed (a circle/logo in the test image stays round); overflow is cropped, not
  squashed. Same at Small/Normal/Large.
- Opacity slider, auto-hide, Show/Hide, click-through, drag, tray — all unchanged.
- Reading the trace and the numbers is still easy over a photo at default dim.
- Live reload works while driving (new texture next frame, no hitch).

---

## 2. Custom steering-wheel image (skin)

**Ask:** use the user's own wheel picture instead of the embedded one.

**Verdict: easy.** The wheel is already a texture (`assets/wheel.rgba`, 256×256 RGBA)
mapped on a rotated quad; only the image source changes.

- File `wheel.bmp` beside the exe, any size — square preferred (256² or 512²).
  **Never stretch (same owner rule):** a non-square image is center-cropped to a
  1:1 square (UV window), so width:height is preserved — sides are cropped on a
  landscape image, top/bottom on a portrait one. The wheel in the source image
  should be centered, since the crop centers on the image middle. The cropped
  square rotates as a rigid body, so rotation never distorts it either.
- Transparency: 32-bit BMP alpha, or keep the existing grey-background keying.
- Fallback: missing/corrupt → embedded wheel (today's).
- Rotation math, size (`h/2 − 6`), and the red top marker stay exactly as they are.
- Reload: same mtime watcher as the background, or a "Reload images" button in settings.

### Config sketch

```text
wheel=wheel.bmp
```

Cost: shares the BMP loader from feature 1, ~10 extra lines. No measurable perf change
(one quad either way).

### Acceptance checks

- No `wheel.bmp` → embedded wheel unchanged.
- Non-square/odd image → center-cropped to square, still centered and rotates around
  its middle; a circle in the test image stays round at every steering angle (never
  stretched to fit the quad).
- Transparent background shows the pill/background image, not a grey box.

---

## Work list — one feature at a time (owner rule)

Do in this order. Finish, polish, verify, and owner-test each item completely
before touching the next. Never batch items (see `PRIORITIES.md` process rules).

- [x] **1. Wheel skin** — custom `wheel.bmp` (32-bit alpha, center-crop square,
      live reload). Smallest slice; shares the BMP loader with item 3.
      *(Built 2026-12-14; owner live test pending — do not start the next item yet.)*
- [x] **2. Settings redesign** — professional, bigger, easy-to-read settings
      window (spec below). Owner asked for this first: placed before background
      so the dim slider and guide land in the finished layout.
      *(Built 2026-12-14; owner test pending — do not start item 3 yet.)*
- [x] **3. Background image** — custom `bg.bmp`, BMP only first, whole-pill
      scope (semi-dark canvas/tracks over image), upper-third focal
      cover-crop + dim slider in Settings (default 60%), live reload.
      *(Owner checked 2026-12-14: works perfectly, incl. text-outline polish.)*
- [x] **4. Stay on top over LMU (focused bugfix, owner-directed priority)** —
      transition-only topmost (§78) was not enough: owner still alt-tabs to
      the overlay after menu→track. Diagnose raise timing/band (LMU may
      re-raise after our transition, or winit strips topmost), escalate to
      throttled periodic `HWND_TOPMOST|SWP_NOACTIVATE` re-assert while visible
      + reapply `WS_EX_TOPMOST` with the existing exstyle re-assert. Verify:
      3× menu→track with no alt-tab, focus stays in LMU. Exclusive fullscreen
      remains a documented limit.
      *(Root cause: Win+D minimizes pill — TASKS §81. Un-minimize fix built §82.
      Owner checked 2026-12-14: works perfectly.)*
- [x] **5. Tray Settings when pill minimized (focused bugfix, owner-directed)** —
      tray→Settings didn't appear until hovering the app: while minimized no
      redraws are delivered, so `update()` stalls and the deferred settings
      window is never created.
      Remaining build (owner scope added 2026-12-14):
      (a) taskbar toggle — `WS_EX_TOOLWINDOW` on hide transitions (auto-hide
      AND tray-hide): no taskbar/alt-tab while hidden, tray-only; restored
      automatically on show/track, no clicks;
      (b) tray paint-kick — in `tray_proc` on Settings/Show-Hide, after
      un-minimize, `UpdateWindow` + topmost `NOACTIVATE` raise so a frame
      runs even while LMU occludes the pill (hover-equivalent without hover).
      Already built (§83): un-minimize in `tray_proc`, focus retries burn only
      once window exists. Perf: transitions/user-clicks only, zero steady cost.
      *(Taskbar toggle + paint-kick + pre-created Settings window built
      2026-12-14, TASKS §85. Owner checked: works perfectly.)*
      *(Exe file icon added 2026-12-14, §98. Owner checked: works perfectly.)*
- [x] **6. Settings guide + image controls** — custom-image guide text inside
      Settings (filename/folder/format/ratio) + HUD text outline toggle
      (Display section, persisted `outline=1/0`, default on). Owner picked
      lean v1 (2026-12-14): open-folder button + previews deferred. (Reload
      button and image on/off toggles rejected: live reload + file-presence
      already do those jobs — see below.)
      *(Built 2026-12-14, TASKS §91. Owner checked: works perfectly.)*
- [x] **7. Settings organization pass** — after items 3+6 land in Settings,
      reorganize the window as a whole: logical order (Display incl. bg dim →
      Behavior → Images/guide → App), consistent spacing/labels, no duplicate
      controls, everything fits without clipping (window height adjusted only
      if owner approves then), most-used controls visible first. Polish on top
      of item 2's design — not a redo. Same perf guardrails (open-only draw,
      no new deps).
      *(Built 2026-12-14, TASKS §93: ScrollArea removed, spacing restored to
      §72 values, window 420×440 so all sections fit without scrolling.
      Owner checked: works perfectly — height approved.)*
- [x] **8. Rename to LMU-OSD + minimal logo (owner-directed, before cleanup)** —
      Rename everywhere: Cargo package/bin `lmu-osd` (+ lib crate import),
      window title `LMU-OSD`, settings title `LMU-OSD Settings`
      (incl. title-search string), tray tip + class, kill-other-process imagename,
      config file `lmu-osd-config.txt` (read legacy name as migration
      fallback, save new), README/PLAN/FEATURES headers (TASKS history keeps old name).
      Logo: monochrome circle + trace-line glyph as embedded `assets/logo.rgba` —
      README/GitHub display + runtime tray HICON built from embedded pixels (GDI,
      no decoder dep). LICENSE already MIT/`Copyright (c) 2026 Mark Harvey Dolera` — verified, unchanged.
      *(Built 2026-12-14, TASKS §96; owner visual check pending.)*
- [x] **9. Cleanup pass (last step before release)** — remove redundant/
      useless code, dead comments, stale docs; align FEATURES/PLAN/README/
      TASKS. Verify clippy clean, tests pass, release builds, full smoke
      (launch, settings, tray, hide/show, bg+wheel) — behavior identical,
      nothing breaks.
      *(Built 2026-12-14, TASKS §100. Owner then flagged stale build artifacts in target\release — purged + fresh-rebuilt §101; owner recheck pending.)*

### Finish-all to v1.0.0 (owner-directed 2026-12-14)

Sequence, one at a time with owner test between: item 6 (guide + outline
toggle) → item 7 (settings organization) → item 8 (rename + logo) → item 9
(cleanup pass) → final perf numbers (owner) → release prep (version bump
`1.0.0`, README + owner screenshots, final verification, tag `v1.0.0`,
GitHub release). Item 10 (perf fix) already built.
- [x] **10. Performance fix: settings-viewport repaint churn (owner-added last)** —
      always-registered Settings viewport defaulted to immediate repaint,
      spinning the root loop at vsync (owner saw ~5% CPU / 3% GPU).
      Fix: `request_repaint_after(500ms)` in the settings callback.
      *(Built 2026-12-14, TASKS §86: idle closed-Settings CPU 1.234s→0.016s
      per 10s locally; owner Task Manager driving check pending.)*

### Post-v1.0.0 update list (owner-directed, surveyed 2026-12-16)

Owner answers locked in survey (all recommended options). Order 11 → 12 → 13,
one at a time (owner rule). Work still obeys `PRIORITIES.md` (perf budgets, no
heavy deps, exe < 5 MB, never stretch, never crash). Existing configs must keep
loading (missing keys = defaults).

- [x] **11. Pedal bars customization** —
      (a) Settings checkbox **"Show pedal %"** in Display (new config key,
      default **hidden**; missing key in old configs = hidden). Numbers hidden:
      brake/throttle bars span the **full trace-canvas height** (top = canvas
      top, bottom = canvas bottom), same width `0.18h`, same gap/position.
      Numbers shown: previous layout restored (bar top `0.18h`, numbers above).
      (b) **3-segment bar** (owner reference 2026-12-16, supersedes the white
      ticks of §108): each bar = top cap (4px logical → 4px at 100%, 5px at
      125% DPI) + 1 physical px show-through gap + main body + 1 physical px
      gap + bottom cap (4px logical); edges snap to the physical pixel grid
      so the gap is always 1 physical px at any DPI; caps leave 2–3px colored
      fill inside the 1px segment border; gaps are undrawn (pill/bg shows
      through). Top cap lights when pedal rounds to
      **100%** (raw ≥ 0.995); bottom cap lights when pedal **used ≥ 1%**
      (raw ≥ 0.005); body fills proportionally; unlit = track color; colors
      follow fill incl. ABS yellow. Caps present in both layouts (numbers ON =
      shorter bars, same style).
      *(Built 2026-12-16, TASKS §108 + §109 revision; gap 2px→1px §110;
      physical-pixel snapping for the 1px gap at any DPI §111; cap 3px→4px
      logical + gap fixed at exactly 1 physical px §113: `bar_layout()`,
      `bar_parts()`, `bar_caps()` + tests; smoke-verified 3-segment look both
      layouts; owner live test pending.)*
- [x] **12. Panel borders** (owner asked 2026-12-16, surveyed) — thin outline
      around the **graph canvas** and around **each segment** of the
      throttle/brake bars (caps + body each boxed; gaps stay clean). Color
      **dark ~50% black**; **1 physical pixel**, snapped to the device pixel
      grid so it's crisp at 100%, 125%, 150%… DPI. New Settings checkbox
      **"Panel borders"** in Display, **default ON** (old configs load → on),
      live apply, persisted. Canvas + bars only (gear/speed/wheel untouched).
      *(Built 2026-12-16, TASKS §112: `borders` config key default on;
      `border_rects()` + `draw_border()` 1-physical-px strips snapped outward
      to the device pixel grid + test; Settings checkbox; smoke-verified
      borders on/off + live reload at 125% DPI; owner live test pending.)*
- [x] **13. Gear RPM shift indicator** — Read engine RPM (`f64` @356, currently
      skipped in `_unused3`) + car max RPM (rF2 `mEngineMaxRPM` @532,
      sanity-checked: finite, plausible 1,000–30,000; else **learned
      fallback**: record RPM just before each gear-up, threshold ≈ 0.95× peak,
      no warning until first upshift). Forward gears **white** normally (was
      yellow), turn **RED** at **~95%** of max RPM; a **thin red bar above the
      gear** appears in the warning zone, fills left→right with RPM (solid red
      at top end). No blinking. R stays red, N stays white, disconnected stays
      dim `-`; warning for forward gears only. Layout otherwise unchanged.
      *(Built 2026-12-16, TASKS §114: `engine_rpm` @356 + `engine_max_rpm` @532
      with offset asserts; `sane_max_rpm()`, `update_learned_peak()`,
      `effective_max_rpm()`, `shift_fill()`, `gear_color()` + tests; reader
      tracks learned upshift peak per session and resets on restart/disconnect;
      draw = forward gear white→red + thin red-over-track RPM bar above gear,
      95% threshold, fill = rpm/max. Smoke: idle render unchanged, no bar for
      N/disconnected; live driving test pending.)*
- [~] **14. Performance pass (`eframe` — superseded by v2.0 Direct2D rewrite)** —
      Partial `eframe` cuts prototyped in working tree (adaptive 30/15 fps,
      `trace_steps`, `history_buf` reuse, idle visible-Settings fix), then
      superseded by owner decision (2026-12-16) to rewrite on native Win32 +
      Direct2D + DirectWrite so GPU (<1%), CPU (<1%), RAM (~10–25 MB), and
      exe (<1 MB) break past the OpenGL/dual-viewport floor. All adaptive-fps,
      BMP-downscale, and ABS-batching optimizations carry directly into v2.0.

### v2.0 Native Win32 + Direct2D Rewrite (owner-directed 2026-12-16)

Full blueprint in `REWRITE_PLAN.md`. One phase at a time on branch `v2-d2d`;
100% feature + config parity; `PRIORITIES.md` rules unchanged.

- [x] **15. v2.0 Phase 1 — Core extraction** — decoupled `src/lib.rs` from
      `egui`, extracted `telemetry.rs`, `bmp.rs` (with load-time downscale),
      `layout.rs` + 16 unit tests.
- [x] **16. v2.0 Phase 2 — Native Win32 pill + Direct2D/DirectWrite renderer** —
      dropped `eframe`/`raw-window-handle`, built Win32 pill window, full
      Direct2D HUD, tray (`ICONDIR` multi-size ICO parser), adaptive 30/15/0 fps,
      batched ABS polylines.
- [x] **17. v2.0 Phase 3 — Native Win32 Settings window** — native Win32
      controls (zero GPU context), live apply, `force_foreground`, DPI-aware.
- [x] **18. v2.0 Phase 4 — Verification, perf benchmark & merge** — live LMU
      verified (0.05–1.07% CPU avg 0.51%, 0.69–0.85% GPU avg 0.77%,
      35.5–36.1 MB WS / 67–68.5 MB private, ~490 KB exe, 0.00% hidden CPU);
      unused `assets/logo.rgba` removed, version bumped `2.0.0`, merged to
      `main` and pushed.

### Post-v2.0.0 queue (owner-picked 2026-12-16, no code yet)

Strict zero-perf-regression rule: must keep v2.0.0 live LMU numbers (<1% GPU,
~0.5% avg CPU, 0.00% hidden CPU, ~36 MB WS, ~500 KB exe). No new threads,
timers, textures, or heavy deps. Order 19 → 20 → 21 → 22 → 23, **one item at a
time** (owner live test between each). Existing `lmu-osd-config.txt` loads
with missing keys defaulted.

- [x] **19. Fix steering wheel sync (focused bugfix, owner-reported priority)** —
      Confirmed root cause (owner live test: full turn only showed ~half turn):
      (a) reads `filtered_steering` (`@436`, game speed-sensitivity/rate-limited)
      instead of raw `unfiltered_steering` (`@404`, currently in `_unused4`);
      (b) hardcoded rotation `cur.steering * 2.2` rad (~126°/side = 252°
      lock-to-lock), roughly half of a real LMU car's ~360°–540° lock.
      Locked fix (auto per-car + fallback, same pattern as max RPM):
      - Expose `unfiltered_steering` (`f64` @404) + `physical_steering_range`
        (`mPhysicalSteeringWheelRange` @692, compile-time asserted).
      - Auto per-car range: use `mPhysicalSteeringWheelRange` when finite and
        plausible (`180°–1080°`), so each car automatically matches its own
        lock/stops.
      - Fallback: when LMU reports `0.0` (known LMU quirk on some LMGT3 cars),
        fall back to `steer_deg` config key (default `540°`, `180..=900°`
        slider in Settings Display).
      - Angle math: `rot = steering * (effective_range * 0.5).to_radians()` +
        unit tests (`sane_steer_range`, `effective_steer_range`, `steering_rad`).
      **Perf impact:** zero (same 1,888 B read, same single `SetTransform` +
      `DrawBitmap`). *(Built 2026-12-16, TASKS §122; owner checked: works fine.)*
- [x] **20. Speed unit toggle (`km/h` ↔ `mph`)** —
      New config key `mph=0/1` (default `0` = `km/h`), Settings checkbox
      **"Speed in mph"** in Display. Converts displayed speed (`kph * 0.621371`)
      and swaps unit label `"km/h"` ↔ `"mph"` (cached in DirectWrite layout
      cache). **Perf impact:** zero (1 multiply per frame, same draw calls).
      *(Built 2026-12-16, TASKS §123; owner live test pending.)*
- [x] **21. Filtered vs unfiltered trace toggle** —
      Expose `filtered_throttle` (`f64` @420) and `filtered_brake` (`f64` @428)
      from existing `Vehicle` padding (`_unused5`, compile-asserted offsets).
      New config key `filtered=0/1` (default `0` = unfiltered driver input),
      Settings checkbox **"Filtered trace (TC/ABS)"** in Display. Switches
      trace/bar source between raw driver pedals and TC/ABS-applied pedals.
      **Perf impact:** zero (same 1,888 B struct copy, same trace draw path).
      *(Built 2026-12-16, TASKS §124; owner live test pending.)*
- [x] **22. FFB clip indicator dot** —
      Expose `steering_shaft_torque` (`f64` @452, compile-asserted) from
      existing `Vehicle` padding (`_unused6a`). Small red dot at top-right of
      steering wheel when `|torque| >= 12.0 Nm`. Toggle `ffb_clip=0/1`
      (default `1`, Settings checkbox **"FFB clip dot"**). **Perf impact:**
      zero (one tiny `FillEllipse` only while clipping; no extra bars/buffers).
      *(Built 2026-12-17, TASKS §125; owner live test pending.)*
- [x] **23. Settings polish (dark mode + Reset position)** —
      (a) Dark mode on the native Win32 Settings window
      (`DwmSetWindowAttribute` `DWMWA_USE_IMMERSIVE_DARK_MODE` + dark brush
      `rgb(32,32,32)` / light text + tick-free sliders);
      (b) **"Reset position"** button beside "Quit overlay" to snap pill to
      bottom-center of primary monitor work area (`SPI_GETWORKAREA`) and save.
      **Perf impact:** zero while driving (Settings-only, closed during play).
      *(Built 2026-12-17, TASKS §126; owner live test pending.)*
- [x] **24. Pit speed limiter yellow gear + speed + unit** —
      Expose `speed_limiter` (`u8` @604, `mSpeedLimiter`, compile-asserted)
      from existing `Vehicle` padding (`_unused6b`). When `connected &&
      speed_limiter != 0`, **gear**, **speed**, and **`km/h`/`mph`** render in
      `YELLOW` (normal colors restore immediately when turned off). Included in
      `telemetry_changed` so toggle repaints instantly. No new Settings
      checkbox or config key needed. **Perf impact:** zero (1 byte from
      existing 1,888 B read, 1 color branch, same draw calls, 0 B exe growth).
      *(Built 2026-12-17, TASKS §128; owner live test pending.)*

### Settings integration — possible? (owner asked 2026-12-14)

Yes. Settings already hosts sliders/checkboxes, so:

- **Dim slider (item 3):** yes — same pattern as opacity, persisted as `bg_dim`.
- **Text outline toggle (item 6, owner added 2026-12-14):** yes — checkbox in
  Display (beside Background dim), persisted `outline=1/0`, default on. Off =
  previous single-pass `txt()` draws. Outline cost is negligible (see TASKS
  §76); toggle is preference/weak-PC insurance, not a budget requirement.
- **Guide text in Settings:** yes — plain labels, zero deps/cost: drop
  `bg.bmp`/`wheel.bmp` beside exe, formats, 4.3:1 / square, centered subject.
- **Open-folder button:** yes — stdlib `explorer.exe <exe folder>`, small.
- **Preview of current wheel/bg:** possible via egui `Image` on the loaded
  textures; optional polish inside item 6.
- **Reload button:** possible but redundant — live reload (~1 s) is decided. Skip.
- **On/off toggles for images:** possible (config keys) but skip — file
  presence already is the toggle; extra state only confuses users.

Item 6 starts only after item 5 (tray fix) is built, polished, and
owner-tested (one-at-a-time rule). A wheel-only guide shipped earlier would be a reorder —
owner decision, not assistant's.

### Settings redesign spec (owner, item 2 — professional + readable)

Current window is 340×250 — too small. Redesign is layout/text only: every
existing control and behavior (apply-on-change, always-on-top, focus,
close = hide window, Quit) stays identical.

- **Bigger window (owner-locked):** 420×320 logical, fixed-size (no resize
  handle), one screen of space for grouped sections below.
- **Clear sections with headings + separators:** *Display* (Size, Opacity),
  *Behavior* (Locked, Auto-hide), *App* (Quit overlay). Item 3/4 controls
  slot into these groups later without another redesign.
- **Readable text:** larger body/heading font sizes (egui text-style override,
  built-in fonts only — no new font assets), high-contrast labels, no tiny
  grey helper text for anything important.
- **Easy targets:** more padding/spacing around checkboxes, slider, and
  buttons; visible slider value; left-aligned labels with aligned controls.
- **Accessible:** descriptive labels on every control ("Locked
  (click-through)" style kept), state never by color alone (checkbox +
  text both show it), keyboard-focusable widgets stay enabled.
- **Performance guardrails (non-negotiable):** window drawn only while open
  (closed = zero cost, as today); no animations, no extra textures/previews
  in this item, no new dependencies or assets; repaint heartbeat and
  30 fps driving cap untouched.

## Decisions locked by owner (2026-12-14)

- **Scope (locked 2026-12-14):** whole pill — one continuous image behind
  canvas, bars, numbers, wheel area. Supersedes the earlier pill-bg-only lock
  (anime subjects sit center-pill and would hide behind a solid canvas).
- **Format:** BMP only first (static, 24/32-bit bg; 32-bit alpha wheel).
  PNG/JPG later only if exe stays under the 5 MB budget.
- **Background crop:** upper-third focal cover-crop, never stretch. Faces/top
  kept, bottom cropped, no empty bands. (Supersedes center crop.)
- **Canvas/tracks:** semi-dark translucent fills over image (canvas ≈50%
  black; tracks translucent dark) in the whole-pill design.
- **Dim:** settings slider 0–90%, default **60%** everywhere.
- **Wheel crop:** center-crop any image to 1:1 square, never stretch.
- **Wheel transparency:** 32-bit alpha required for proper cutout.
- **Reload:** live reload (~1 s watcher) when `bg.bmp`/`wheel.bmp` changes —
  no restart, no button.
- Fallbacks unchanged: missing/corrupt/oversized image → current default look,
  never a crash.
