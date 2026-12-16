# REWRITE PLAN — LMU-OSD v2.0 (Native Win32 + Direct2D + DirectWrite)

Status: **Complete — v2.0.0 merged to `main` (2026-12-16).**
Goal: Replace `eframe` / `egui` / `glow` (OpenGL) / `winit` with native **Win32 + Direct2D + DirectWrite** in Rust so LMU-OSD runs with near-zero interruption while playing Le Mans Ultimate.

---

## Why Rewrite

`eframe` (OpenGL) + a transparent layered window + a pre-created Settings viewport hits a hard platform floor:
- **GPU (driving):** ~2–3% (OpenGL driver + full CPU tessellation + DWM swapchain every frame).
- **RAM (working set):** ~85–113 MB (OpenGL driver DLLs + dual GL contexts + egui font atlas).
- **Exe size:** ~4.2 MB (`eframe`/`egui`/`glow`/`winit`/`glutin` + bundled fonts).
- **Win32 friction:** `winit` strips `WS_EX_LAYERED` every frame, stalls `update()` when minimized (`Win+D`), and fights foreground focus.

Moving to native Win32 + Direct2D removes OpenGL and `winit` completely while keeping **100% of existing features and config compatibility**.

---

## Performance Results (Measured Live in LMU, 16 Cores)

| Metric | v1.0.0 (`eframe`/OpenGL) | v2.0.0 (Win32 + Software Direct2D) |
|---|---|---|
| **Driving GPU** | ~2–3% | **0.69–0.85%** (avg 0.77%) |
| **Driving CPU** | ~2–5.9% | **0.05–1.07%** (avg 0.51%) |
| **Idle / Hidden** | ~0% CPU / 0% GPU | **0.00% CPU / 0% GPU** (`GetMessageW`) |
| **RAM (Working Set / Private)** | ~113 MB / 222 MB | **35.5–36.1 MB / 67–68.5 MB** |
| **Release `.exe` size** | ~4.2 MB | **~490 KB** |

---

## Full Feature Parity Checklist (Nothing Dropped)

- [ ] **Shared-memory reader**: `LMU_Data` @ 60 Hz under SDK spin-lock (`LMU_SharedMemoryLockData` / `LMU_SharedMemoryLockEvent`), 300-sample (~5 s) ring buffer, torn-read guards, graceful `WAITING FOR LMU` state, learned upshift max-RPM fallback.
- [ ] **HUD pill (`430×100` base, Small 0.85× / Normal 1.0× / Large 1.2×)**:
  - [ ] Frameless, transparent, always-on-top, click-through when locked, drag-anywhere when unlocked.
  - [ ] Scrolling time-based throttle (green) / brake (red) trace, 5-point binomial smoothing, adaptive subdivision, batched contiguous ABS yellow segments.
  - [ ] 3-segment Brake & Throttle vertical bars (top 100% cap, proportional body, bottom ≥1%-used cap, 4 px logical caps, exact 1 physical px show-through gaps at any DPI, optional `%` numbers above).
  - [ ] Crisp 1-physical-px dark (~50% black) panel borders around trace canvas and each bar segment (toggleable, default ON).
  - [ ] Gear + Speed (`km/h`) + RPM shift indicator (forward gears white → red at ≥95% max RPM + thin red RPM fill bar above; R red, N white, disconnected dim `-`).
  - [ ] Text outline for readability over custom backgrounds (toggleable, default ON).
  - [ ] Rotating steering-wheel icon (`assets/wheel.rgba` default or custom `wheel.bmp`).
- [ ] **Custom skins (live reload ~1 s, never stretched, safe fallback)**:
  - [ ] `bg.bmp` (24/32-bit `BI_RGB`/`BI_BITFIELDS`, whole-pill, upper-third cover-crop, dim scrim 0–90% default 60%, downscaled on load to ~2× display size).
  - [ ] `wheel.bmp` (32-bit transparent, center-cropped to square, downscaled on load).
- [ ] **Window & LMU reliability (no interruption)**:
  - [ ] `WS_EX_NOACTIVATE` + `SWP_NOACTIVATE` — never steals focus or keyboard input from LMU.
  - [ ] `LWA_ALPHA` opacity (30–100%) + 0-alpha auto-hide off-track/stale (>3 s) with `WS_EX_TOOLWINDOW` (tray-only while hidden, taskbar restored on track).
  - [ ] `Win+D` (Show Desktop) un-minimize without stealing focus from LMU.
  - [ ] Single-instance enforcement (newest launch kills older `lmu-osd.exe`).
- [ ] **System tray + Native Win32 Settings window**:
  - [ ] Embedded `assets/logo.ico` for tray icon, window icon, and `.exe` file icon (`build.rs`).
  - [ ] Tray menu: Settings, Show / Hide, Quit (left-click toggles Show/Hide).
  - [ ] Settings window (native Win32, always-on-top, DPI-aware, **zero GPU/OpenGL context**): Size, Opacity, Background dim, Text outline, Show pedal %, Panel borders, Locked, Auto-hide, Images guide, Quit overlay. Instant live apply.
- [ ] **Portable config**: `lmu-osd-config.txt` beside `.exe` (100% compatible with v1.0.0 configs + legacy `lmu-overlay-config.txt` read migration).

---

## Architecture & Module Layout

Single binary (`lmu-osd.exe`), clean module split, **zero GUI crates**:

| File | Responsibility |
|---|---|
| `Cargo.toml` | Drop `eframe` & `raw-window-handle`. Use minimal `windows` crate features (Win32 + Direct2D + DirectWrite + GDI + Shell + Controls + HiDpi). Keep `winresource` build-dep and `lto`/`codegen-units=1`/`strip`. |
| `src/lib.rs` | Portable config (`Config`, `load_config`, `save_config`, `BASE_SIZE`, `SCALES`) with plain `[f32; 2]` position — zero GUI deps. |
| `src/telemetry.rs` | `Vehicle` struct (all compile-time offset asserts kept), `Sample`, `Shared`, `Mapping`, 60 Hz reader thread, `sane_max_rpm`, `update_learned_peak`, `effective_max_rpm`, `shift_fill`, `telemetry_changed`. Wakes UI via `PostMessageW` on new sample / connect edge. |
| `src/bmp.rs` | `decode_bmp`, `parse_bmp_square`, `cover_crop`, plus load-time box-downscale to ~2× max display resolution (trims VRAM/RAM and GPU bandwidth). |
| `src/layout.rs` | Pure geometry & color helpers + all unit tests (`trace_x`, `trace_steps`, `bar_layout`, `bar_parts`, `bar_caps`, `border_rects`, `gear_color`, 5-point smoothing). |
| `src/render.rs` | Direct2D (`ID2D1HwndRenderTarget`, `ID2D1Bitmap`, `ID2D1SolidColorBrush`, `ID2D1PathGeometry`) + DirectWrite (`IDWriteFactory`, `IDWriteTextFormat`, cached static `IDWriteTextLayout`s). Handles `D2DERR_RECREATE_TARGET` cleanly. Reuses point buffers (no per-frame heap allocs). |
| `src/settings.rs` | Native Win32 Settings window (Segoe UI, DPI-scaled, standard checkboxes/trackbars/buttons, instant live apply, `force_foreground`, zero GPU context). |
| `src/tray.rs` | Win32 `Shell_NotifyIconW` tray icon (`assets/logo.ico`), popup menu, `force_foreground`. |
| `src/main.rs` | Event-driven Win32 `GetMessageW` loop, pill window (`WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE`), adaptive 30/15/0 fps repaint (0 fps when `elapsed` frozen or hidden), `WS_EX_TOOLWINDOW` hide, `Win+D` un-minimize, 1 s config/BMP mtime watcher, single-instance kill. |

---

## Git & Rollout Strategy

- Keep `main` at the working `eframe` state (`v1.0.0` tag untouched).
- Develop the rewrite on branch **`v2-d2d`** (after deciding whether to commit or stash the uncommitted Item 14 diff on `main`).
- Follow `PRIORITIES.md` strictly: **one phase at a time**, `cargo clippy` clean + `cargo test` pass + `cargo build --release` + smoke check after each phase. Never launch LMU — owner tests live.
- Merge `v2-d2d` → `main` only after full owner sign-off. No GitHub release/tag (`v2.0.0`) until owner explicitly says go.

---

## Phased Build Plan (One Phase at a Time)

### Phase 1 — Core extraction (pure Rust, zero GUI deps)
- Decouple `src/lib.rs` from `eframe::egui::Pos2` (use `[f32; 2]`).
- Extract `src/telemetry.rs`, `src/bmp.rs` (adding load-time box-downscale), and `src/layout.rs`.
- Migrate all 15+ unit tests (plus new downscale test) so they run cleanly without `eframe`.
- **Gate:** `cargo clippy`, `cargo test`, `cargo build --release` green.

### Phase 2 — Native Win32 pill window + Direct2D/DirectWrite renderer
- Swap `Cargo.toml` dependencies (`eframe`/`raw-window-handle` → minimal `windows` features).
- Implement Win32 pill window (`main.rs`) + full Direct2D/DirectWrite HUD renderer (`render.rs`) + `tray.rs`.
- Include adaptive fps (30 fps changing / 15 fps steady / 0 fps frozen or hidden), batched ABS polylines, reused trace buffers, `D2DERR_RECREATE_TARGET` recovery, `LWA_ALPHA` opacity & hide, `WS_EX_TOOLWINDOW`, `Win+D` un-minimize.
- **Gate:** `cargo clippy`, `cargo test`, `cargo build --release` (< 1 MB target), smoke screenshots verifying visual parity (solid bg, custom `bg.bmp`, custom `wheel.bmp`, 3-segment bars, panel borders, DPI scaling) + owner live LMU check.

### Phase 3 — Native Win32 Settings window
- Implement `src/settings.rs` with all Display / Behavior / Images / App controls, Segoe UI font, DPI scaling, live apply on every click/slide, `force_foreground` from tray, close = hide, Quit = save + clean exit.
- **Gate:** `cargo clippy`, `cargo test`, `cargo build --release`, smoke screenshots + interactive verification of every control + minimized-pill tray-Settings check + owner test.

### Phase 4 — Performance verification, docs & cleanup
- Measure and record before/after numbers (exe size, idle CPU/GPU/RAM, driving CPU/GPU/RAM from owner's Task Manager in LMU).
- Update `README.md`, `PLAN.md`, `FEATURES.md`, `TASKS.md` for v2.0.
- Clean unused code/assets (e.g., check if `assets/logo.rgba` is still needed once `logo.ico` handles tray + window + exe icon).
- **Gate:** Owner sign-off → merge `v2-d2d` into `main` → push to GitHub (tag/release `v2.0.0` only on explicit owner go).

---

## Risks & Mitigations

- **Direct2D device lost (`D2DERR_RECREATE_TARGET`)** (e.g., monitor sleep, GPU driver reset, fullscreen mode switch): catch on `EndDraw()`, drop render target + bitmaps + brushes, recreate lazily on next paint — never crash.
- **Per-pixel alpha vs `LWA_ALPHA` over borderless LMU**: render opaque pill into `ID2D1HwndRenderTarget` and apply window opacity + 0-alpha hide via `SetLayeredWindowAttributes(LWA_ALPHA)` (the proven v1.0.0 mechanism from `TASKS.md §28/§77`).
- **DPI changes (100% / 125% / 150% / 200%)**: mark process Per-Monitor DPI Aware v2, call `ID2D1HwndRenderTarget::SetDpi` + `Resize` on `WM_DPICHANGED`, keep physical-pixel snapping for bar caps/gaps and panel borders.
- **Win32 Settings slider/checkbox UX**: use `TRACKBAR_CLASSW` with live value labels (`100%`, `60%`) and `WM_HSCROLL` live updates so dragging feels instant like v1.0.0.
