# LMU-OSD — Task Log

Project: ultra-lightweight Rust (`eframe`/`egui` + `windows-sys`) Windows overlay for Le Mans Ultimate (`LMU_Data` shared memory). No WebView.
Exe: `target\release\lmu-osd.exe` (4.19 MB, release profile `lto/codegen-units=1/strip`).

## Performance Target (must hit)
- RAM: ~50 MB (Task Manager). Baseline seen: 52.9 MB ✓.
- CPU idle (WAITING/no LMU): <1% Task Manager. CPU driving: low single-digit %.
- GPU idle: ~0%. GPU driving: as low as possible (live check pending).
- Honest limit: literal 0% CPU/GPU impossible while animating a live trace; target = near-zero idle, capped 30 fps driving, repaint only on new telemetry samples.
- Baseline before fix (user screenshot 2026-12-13): 9.9% CPU, 57.9% GPU 3D, 52.9 MB — caused by unconditional 60 fps repaint.

## Done

### 1. Initial build (2026-12-13)
- Created `Cargo.toml` (`eframe 0.29`, `windows-sys 0.59`) + `src\main.rs`.
- Exact struct mapping `#[repr(C, packed(4))]`: telemetry @128464, vehicle 1888 B; offsets compile-asserted (`local_vel` 184, `gear` 352, throttle 388, filtered steering 436, `abs_active` 746).
- No header was attached in workspace: offsets cross-checked vs kerb + lmu-shared-memory (LMU 1.4.2 x64 SDK). ABS-active @746 ≠ ABS setting @756.
- Reader thread 60 Hz: spin-lock copy, 300-sample ring buffer (~5 s), player-index lookup, graceful WAITING state when LMU absent.
- HUD v1: left `TELEMETRY` bar, throttle/brake trace (brake yellow on ABS-active segments), clutch/brake/throttle bars, steering-ring + gear/kph/speed gauge.
- Window: frameless, transparent, always-on-top, click-through default; `F9` toggles lock, drag bar when unlocked, `End` quits.
- Build: `cargo check` PASS zero warnings; `cargo build --release` PASS.

### 2. Test instructions taught (2026-12-13)
- Run exe → `WAITING FOR LMU`; start LMU, drive on track → live values.
- Checks: throttle/brake trace+bars, ABS yellow under hard braking, gear/speed plausibility, steering direction, quit/move controls.
- Live test itself left to user (instruction: do not launch LMU/simulate session).

### 3. Improvement suggestions proposed, NOT implemented (2026-12-13)
- Persist position + lock state (config file)
- Auto-hide when not on track (menu/garage/replay)
- Scale presets S/M/L (DPI/resolution)
- Position presets (top-left/top-center/bottom-center hotkeys)
- `ABS`/`TC` active labels + setting level display
- Trace source toggle: unfiltered (driver) vs filtered (applied)
- Opacity dim/slider
- Remappable hotkeys (`F9`/`End` may clash with LMU)
- mph unit toggle
- Explicitly skipped scope: lap delta, tyres, fuel, standings

### 4. Minimal redesign + clutch → FFB (2026-12-13)
- Removed left bar/red accent/rotated `TELEMETRY` text; trace starts at pill edge, wider.
- Clutch bar replaced by FFB bar (blue, `F`; bar order B/T/F).
- FFB source: `steering_shaft_torque` @452 Nm (new field + assert). Display: `|torque|/12 Nm` → 0–100%, EMA-smoothed, magnitude only (no sign).
- Drag: anywhere on pill when unlocked (no handle).
- Build: `cargo check` PASS zero warnings; `cargo build --release` PASS, 3.61 MB.

### 5. Performance fix (2026-12-13)
- Cause: `request_repaint_after(16ms)` every frame = permanent 60 fps egui+glow redraw, even idle/no new data.
- Fix: repaint only when telemetry `elapsed` changes (sample carries `elapsed_bits`); driving capped 30 fps, connected-idle heartbeat 200 ms, disconnected 500 ms.
- Fix: trace draws every 2nd sample (half segments); egui feathering (AA) disabled.
- Measured idle (overlay alone, no LMU, 8–10 s windows): 0.4–0.8% CPU Task-Manager-style, ~89 MB working set (TM private ~53 MB). GPU driving % unverified — needs live LMU check by user.
- Build: `cargo check` PASS, `cargo build --release` PASS, 3.61 MB.

### 6. Reference-style redesign (2026-12-13)
- User tested live in LMU: works, incl. LMU fullscreen (borderless implementation).
- New slim pill 540×80, reference look: left = 3 stacked segmented horizontal bars (18 segments each), order top→bottom FFB (blue) / Brake (red, yellow on ABS) / Throttle (green), `F/B/T` labels; center = big gear (44px, yellow; R=red, N=white) + speed + `km/h`; right = steering-wheel icon (rim + 3 rotating spokes + hub).
- Removed from UI: scrolling trace graph, vertical pedal bars, % numbers, circle gauge. Reader/history buffer kept in code (unused by UI now), no per-frame history clone anymore.
- FFB kept: costs nothing extra (same vehicle copy, 18 rects). Order changed to FFB first per user request.
- Perf: `cargo check` PASS zero warnings; release PASS 3.60 MB; idle smoke (no LMU, 8 s): 0.00% TM CPU. Driving repaint logic unchanged (new-sample only, 30 fps cap).

### 7. Correction — segmented redesign rejected, reverted (2026-12-13)
- User rejected §6 segmented bars ("abomination"). Clarified reference = original layout + new right side.
- Restored: left scrolling trace (throttle green / brake red, yellow on ABS-active segments, gridlines), middle vertical bars with % above + letter below, order left→right FFB / Brake / Throttle.
- Kept from reference: horizontal gear (big, yellow; R red, N white) + speed/`km/h` beside it (no circle gauge), steering-wheel icon far right (rim + 3 rotating spokes + hub, rotation = steering ×2.2 rad).
- Pill back to 560×110. Perf logic unchanged (new-sample repaint, 33 ms driving cap, every-2nd trace point).
- Build: `cargo check` PASS zero warnings; release PASS 3.61 MB; idle smoke 0.38% TM CPU (8 s, no LMU).

### 8. Boxy + compact + wheel image (2026-12-13)
- All corners square (`Rounding::ZERO`): outer pill, trace box, pedal bars. No curved edges.
- Compact pill 520×88 (was 560×110): trace narrower/shorter, tighter gaps, gear 36px.
- Wheel: user-supplied ship-wheel PNG processed to `assets\wheel.rgba` (160×160 RGBA, box-averaged downscale, grey background chroma-keyed transparent, embedded via `include_bytes!`, zero new dependencies). Drawn as one rotated textured mesh (2 triangles), rotation = steering ×2.2 rad. Red top marker shows rotation.
- Build: `cargo check` PASS zero warnings; release PASS 3.71 MB (asset +100 KB, still <5 MB target); idle smoke runs without crash (texture load OK), CPU ~0–1.2% TM noisy.

### 9. Packed compact layout + new wheel + detection diagnostic (2026-12-13)
- User: telemetry did not detect LMU; wheel too far right, space wasted left; elements must sit side-by-side close (reference image).
- Detection: reader unchanged (worked in user's live test before). Likely cause = LMU in menu/no player session (`player_present=0` → no values by design). Added diagnostic: `mapping_open` state in shared memory; trace shows `WAITING FOR LMU` (no mapping) vs `LMU FOUND · DRIVE TO START` (mapping open, no player yet) vs live data.
- Layout packed to 408×84: trace 200px, bars w12/gap9 at +6px, gear +24px, speed +32px, wheel center right−34 r25. No dead space left/right.
- Wheel image replaced with user's new ship-wheel PNG (512² → same 160² RGBA pipeline, `assets\wheel.rgba` overwritten).
- Build: `cargo check` PASS zero warnings; release PASS 3.71 MB; idle smoke stable (CPU noisy 0–3% TM across runs).

### 10. Wheel artifact fix + bigger wheel + semicircular right end (2026-12-13)
- User screenshot: wheel tiny/muddy at far right. Requests: fix artifact, bigger wheel, right end semicircular cap at wheel.
- Asset regenerated 256×256 with soft alpha keying (alpha by distance to grey bg: ≤25 transparent, ≥70 opaque, linear between) — kills grey fringe/halo from hard binary key. Exe 3.86 MB.
- Pill 430×100. Right corners radius = height/2 (semicircle cap, left corners stay square). Wheel centered on cap circle (max.x − height/2), texture half-size 36 (was 25).
- Build: `cargo check` PASS zero warnings; release PASS; idle smoke stable (no crash).

### 11. Wheel artifact removed properly (2026-12-13)
- User screenshot: grey texture smears still visible around wheel (soft-alpha keying kept noisy grey pixels partly opaque).
- Re-keyed asset binary/wide: pixel transparent iff greyish (`max−min < 40`) and mid-value (`35 < R < 245`); white/black/red wheel pixels untouched. Result: 53.5% transparent at 256², hub white and red top marker verified intact.
- Rebuilt release 3.86 MB, idle smoke stable.

### 12. Wheel detached-handle artifact + GPU 2% while driving (2026-12-13)
- White dash right of wheel = 3-o'clock handle tip. Cause: black outline pixels blend into black pill, so white tip looks detached from rim.
- Asset v3: black/dark outline pixels (`min < 80`, greyish) recolored white — wheel becomes clean white silhouette (+ red marker kept), handles connect to rim. Grey bg still transparent (49%).
- GPU: user measured 2% while driving (down from 58% baseline). Driving repaint cap lowered 30→20 fps. Literal 0% GPU impossible while trace animates (window must composite each changed frame); idle remains ~0%.
- Build: release PASS 3.86 MB, idle smoke stable.

### 13. Revert silhouette wheel + remove dotted cap stroke + 30fps smooth (2026-12-13)
- User: §12 white-silhouette wheel "ruined it". Reverted asset to §11 binary-key version (black outline/detail kept, 35070/65536 transparent — identical count).
- Real "white on right side" artifact in user screenshot: pill outline stroke. 1px stroke on semicircular cap tessellates into dotted white arc segments (feathering off). Removed pill stroke entirely; fill only.
- Smoothness priority per user: driving repaint cap restored 20→30 fps (33 ms). User-measured GPU at 30fps was ~2% — accepted balance smooth/perf. Still repaint-only-on-new-sample, idle heartbeat unchanged.
- Build: release PASS 3.86 MB, smoke stable.

### 14. Trace consistency fix — trace only (2026-12-13)
- Cause: trace x-axis was sample-index based. LMU frame-rate/poll jitter warped horizontal time scaling (stretched/compressed segments).
- Fix (trace only): samples carry game `elapsed` seconds (`Sample.t`); trace x = true time, latest at right edge, 5 s window. Segments skipped across >0.5 s gaps (pause) and off-window. History cleared when elapsed goes backwards (session restart).
- Untouched: wheel, bars, gear/speed, pill, hotkeys, repaint caps, reader poll rate.
- Build: `cargo check` PASS zero warnings; release PASS 3.86 MB; smoke stable.

### 15. Trace jumps + ABS flicker fix — trace path only (2026-12-13)
- Symptoms (user): trace line jumps up/down erratically; ABS yellow sometimes appears, sometimes gone.
- Causes: (a) lock spin budget 200 too brief → dropped samples under contention; (b) lock mapping opened only once at connect — if LMU creates it after `LMU_Data`, reads stayed unlocked forever → torn f64 halves clamped to 0/1 spikes, ABS byte from adjacent frame; (c) drawing every 2nd point skipped single-sample ABS pulses.
- Fixes: spin 200→5000; retry-open lock mapping every poll while missing (`try_open_lock`); reject out-of-range samples (pedals/steering/gear/elapsed) instead of clamping garbage; draw every sample segment (≤300 lines, still trivial); `connected` no longer flickers off on single busy reads (30-miss streak).
- Untouched: wheel, bars rendering, gear/speed, pill, hotkeys, time-based x from §14.
- Build: `cargo check` PASS zero warnings; release PASS.

### 16. Next round: persist + auto-hide + scale presets + trace smoothing (2026-12-13)
- Persist: `%APPDATA%\lmu-telemetry-overlay\config.txt` (x, y, locked, scale). Saved on drag-end (1s throttle), F9/lock toggle, scale change, and `on_exit`. Loaded at startup (position, passthrough state, size). Smoke-verified file creation (test config cleaned up after).
- Auto-hide: while locked and off-track (`!connected`), pill draws nothing (transparent) after 3s grace on launch/session-end. Wakes instantly on new sample (session start) or F9 unlock. Hotkeys/heartbeat keep running while hidden.
- Scale: `+`/`-` (top-row or numpad) cycles 0.85 / 1.0 / 1.2 via `InnerSize`. Layout made proportional to rect (identical metrics at 1.0×), so all scales keep semicircle cap/wheel alignment.
- Trace smoothing (draw-only): 3-point weighted average for throttle/brake trace points; bars/values/ABS coloring untouched. User reported remaining flicker tolerable ("traces area intact").
- Build: `cargo check` PASS zero warnings; release PASS 3.87 MB; smoke stable.

### 17. Black bar after auto-hide — real fix (2026-12-13)
- Root cause: auto-hide required `locked=true`. Persisted unlocked state (user unlocked to drag in earlier session) → pill never hid off-track, sat as empty black bar in menu/desktop.
- Fix: auto-hide whenever off-track past grace, regardless of lock. F9-unlock grants fresh 3s grace (drag window off-track; while driving pill never hides).
- Tried & reverted: `ViewportCommand::Visible(false)` — egui 0.29 glow renders opaque BLACK window instead of hiding (reproduced). Draw-nothing (transparent frames) kept; verified by screenshot capture of own window: hidden state = clean desktop, no bar.
- Reader now holds egui `Context` clone and `request_repaint()`s on connect edge (instant unhide at session start; 500ms heartbeat is backstop).
- Test configs created by smoke launches cleaned up; next launch starts from defaults (locked, scale 1.0).
- Build: release PASS. Synthetic-key F9 test in harness did not register (unreliable keybd_event) — real-key wake unverified by harness, user to confirm.

### 18. Black bar leftover — offscreen park fix (2026-12-13)
- User screenshot: pure black rectangle left at pill spot after auto-hide (game occlusion → stale redirected surface; draw-nothing presents are discarded while exclusive/borderless game covers window).
- `Visible(false)` and raw `ShowWindow(SW_HIDE)` both fail in egui 0.29 glow (window re-shown black by winit sync — reproduced).
- Fix: park window off-screen via `SetWindowPos(-30000,-30000, SWP_NOSIZE|SWP_NOZORDER)` on hide edge; restore to saved logical pos × pixels_per_point on wake. Nothing on screen = nothing stale.
- Wake paths: reader thread polls F9/End every 10–16ms in ALL loops (incl. LMU-closed retry) and `request_repaint()`s on edges; connect edge also repaints. Update hotkeys then restore.
- Verified with capture harness (own window screenshots): hidden = clean desktop at old spot, no bar; synthetic F9 → pill restored at original position. Test config cleaned.
- Config-exe question: separate settings exe rejected — single exe + `%APPDATA%` config.txt + hotkeys is enough; GUI settings panel inside overlay possible later if wanted.

### 19. Pill stuck visible in menu (grace flap reset) + region attempt reverted (2026-12-13)
- User screenshot: pill still visible as black bar in WAITING/unlocked state after §18 fix.
- Diagnosis: menu connect flapping (brief `player_present` bursts) refreshed the 3s hide grace on every disconnect → pill never hid in menu. Corner transparency verified locally (pixels = background), so bar was the pill itself, not corners.
- Fix: grace refreshes only after sustained sessions (≥2s connected); brief flaps don't extend it. Any F9 toggle refreshes grace (pill shows 3s, then hides off-track).
- Also tried Win32 window-region clipping for corners: broke rendering (window invisible — layered-window/region conflict). Reverted completely, GDI feature removed.
- Verified via capture harness: hidden = clean desktop; synthetic F9 (scancode) → pill restored. Build: release PASS. Note: one stale instance was closed to rebuild (exe locked).

### 20. Settings exe + live reload + semicircle region + resize fixes (2026-12-13)
- Separate settings exe `lmu-settings.exe` (`src/bin/settings.rs`, shared config in new `src/lib.rs`): size Small/Normal/Large, locked, auto-hide, opacity slider, position reset, Launch/Quit overlay buttons. Writes shared `config.txt`; overlay live-reloads within ~1s (mtime poll) and applies lock/scale/opacity/autohide without restart.
- Config extended: `autohide` (default on), `opacity` % (default 100, pill fill alpha).
- Semicircle: OS window region (rect + ellipse union, reapplied on resize) — corners are clipped by DWM window shape itself, no alpha-corner bars in-game or captures. Earlier "region breaks rendering" conclusion was mistimed screenshots; verified pill renders with region.
- Resize: any scale change (hotkey or settings) refreshes 3s grace so pill doesn't vanish mid-adjust; speed/wheel spacing tightened at small scale (sx offset, wheel 0.34h).
- Hide/restore: physical hide coords stored at hide time (DPI-safe); harness restore lands within ~30px of original (minor offset noted).
- Build: both exes release PASS (overlay 3.88 MB, settings 3.91 MB); settings smoke launches OK; test config cleaned (defaults next launch).

### 21. No console window (settings) + pill shows on launch (2026-12-13)
- Settings exe lacked `windows_subsystem` → console window on open. Added `#![windows_subsystem = "windows"]`; tasklist/taskkill subprocesses now `CREATE_NO_WINDOW` (no flashes).
- Launch visibility: auto-hide now requires `ever_connected` (first real session). Fresh launch always shows pill until first drive + session end; only then does off-track parking arm. Verified: pill visible 7s after launch with LMU closed, semicircle cap + transparent corners over bright background.
- Test configs cleaned; next launch defaults (locked, normal scale, autohide on, opacity 100).

### 22. Remove yellow hint + all hotkeys (settings exe only) (2026-12-13)
- Removed: yellow hint text, `F9` lock toggle, `End` quit, `+/-` scale hotkeys — from overlay update, reader wake-polling, and settings-exe-adjacent code. VK consts/imports/fields deleted.
- Control now solely via `lmu-settings.exe` (live reload ~1s): lock, scale, autohide, opacity, position reset, Launch/Quit overlay. Any settings change refreshes pill grace (shows while configuring).
- Dragging still works when unlocked via settings (drag-anywhere code unchanged). Quit via settings "Quit overlay".
- Verified: unlocked screenshot shows pill with no hint text. Build: release PASS both exes.

### 23. Portable config next to exes + real-time reload verified (2026-12-13)
- Config moved: `lmu-overlay-config.txt` beside the exes (was `%APPDATA%`). Load falls back to legacy APPDATA file once for migration; all saves go portable. Both exes must stay in same folder.
- Real-time reload verified empirically: overlay running, config rewritten scale=2/opacity=40 → window resized 430×100→516×120 and pill went translucent within ~1s, no restart.
- Likely user-side cause of "no real-time change": stale pre-reload overlay instance still running (invisible when parked). Settings "Launch" now restarts overlay fresh (taskkill + spawn) instead of no-op when running.
- Build: release PASS both exes. Test config cleaned.

### 24. Opacity applies to trace too + autohide arms without session (2026-12-13)
- Opacity bug: only outer pill fill scaled; trace box stayed alpha 220 (86% opaque) covering half the pill — 30% looked opaque. Trace fill now scales by same opacity factor.
- Autohide bug: §21 `ever_connected` gate meant pill never hid until after first drive in that process. Removed gate: autohide arms from launch (3s grace, refreshed by any settings change). Verified: autohide=1, LMU closed → pill parked (absent) at 7s.
- Build: release PASS. Test config cleaned.

### 25. "Lower opacity = darker" explained (2026-12-13, no code change)
- Opacity is alpha-blended over a near-black fill (18,18,20). Glass/slider math is correct on a normal composited desktop (verified §23: 40% over bright window = translucent).
- In fullscreen game captures/Steam/GameBar screenshots, alpha is discarded and premultiplied values (fill × alpha) are shown on black — lower alpha → darker premultiplied result. Over very dark backgrounds it also looks darker (revealing darker bg than pill fill).
- No blending change made: hacking compensation would break correct monitor compositing. User to judge on monitor, not captures.

### 26. Duplicate instances → single-instance enforcement (2026-12-13)
- User (borderless): opacity still ineffective, "another panel" visible. Diagnosis: multiple stacked overlay instances (direct exe launches accumulate; old instance on top ignores new settings/config, stacked alpha layers look darker).
- Frame::none fill verified transparent in egui source — panel not culprit.
- Fix: overlay kills other `lmu-telemetry-overlay.exe` PIDs at startup (`tasklist` CSV + `taskkill /PID`, CREATE_NO_WINDOW). Settings Launch already restarted all.
- Verified: launch A, launch B → A killed, exactly 1 instance (B) alive.
- If opacity still fails in LMU with single instance: next suspect = fullscreen flip compositing discarding alpha; workaround then = color compensation. User to retest single-instance first.

### 27. Opacity fades whole widget + cleanup (2026-12-13)
- Opacity bug: only pill/trace backgrounds faded; bars/text/wheel stayed full alpha → 30% vs 100% screenshots looked identical. Now every element scales alpha (trace lines, bars, numbers, labels, gear/speed, wheel tint, gridlines).
- Note: screenshot/game-capture tools discard window alpha and show premultiplied values (dark at low opacity) — judge opacity on the monitor over a bright scene, where blending is correct (verified §23).
- Cleanup: single-instance enforcement (§26) + killed leftover test instances (0 running), removed `target\debug`, test configs removed (next launch defaults).
- Build: release PASS.

### 28. Opacity via window-level layered alpha (2026-12-13)
- Root cause of "opacity darkens instead of fading": per-pixel egui alpha is discarded/premultiplied by fullscreen-flip composition and screenshot paths; slider only darkened premultiplied values.
- Fix: elements draw opaque again (per-element alpha reverted); opacity applied as WS_EX_LAYERED + `SetLayeredWindowAttributes(LWA_ALPHA)` — DWM blends the whole window over any surface including fullscreen games.
- winit strips WS_EX_LAYERED each frame, so style+LWA are re-asserted every frame before paint (verified externally: layered bit set, alpha=76 at 30%).
- Verified visually: 30% pill is ghosted, editor behind shows through; 100% unchanged.

### 29. Menu auto-hide via telemetry staleness (2026-12-13)
- Bug: in LMU main menu/garage a frozen player car keeps reporting (`connected=true`), so off-track hide never armed.
- Fix: track last `elapsed`-change time in UI; telemetry stale >3s counts as off-track for auto-hide (parked off-screen as before). Session start/resume (elapsed advances) unparks within heartbeat.
- Side effect: pausing >3s in-session also parks pill; resumes instantly on unpause.
- Build: release PASS 3.89 MB; smoke stable. (One rebuild needed an instance kill — exe was locked by running overlay.)

### 30. Unpark owned by reader thread (fullscreen occlusion) (2026-12-13)
- Bug: pill parked in menu never reappeared on track. Cause: fullscreen game occludes overlay → egui UI pass stops → unpark code in `update()` never ran (heartbeat also suppressed).
- Fix: park/restore moved to reader thread (`apply_park`): reader tracks elapsed freshness itself, parks/restores via `SetWindowPos` independent of UI passes. App mirrors `parked` from shared state and draws nothing while parked. Grace/autohide live in shared state (settings reload writes them).
- Verified: desktop launch parks off-screen by reader at 6s (rect `-24000,-24000`). In-game unpark needs user test (reader restores on first advancing elapsed).
- Build: release PASS. One rebuild required killing the running instance (exe locked).

### 31. Correction: borderless, not fullscreen; restore forces topmost (2026-12-13)
- User correction: LMU is borderless (not exclusive fullscreen). §30 occlusion diagnosis amended: reader-owned park/restore still valid (UI passes can stall off-screen), but likely in-game failure was restored window sitting behind borderless game in z-order.
- Fix: reader restore now uses `HWND_TOPMOST` insert-after (was NOZORDER) — pill forced above game on unpark.
- Note: capture2 F9-restore test no longer applies (hotkeys removed §22; restore triggers = session start or settings change).
- Build: release PASS.

### 32. Restore reliability: real-rect capture + retry + debug log (2026-12-13)
- Debug log (`lmu-overlay-debug.log` beside exe) captured the bug live: `PARK ... hide_pos=None` — at park time the tracked position was missing (slow startup race), and old restore code silently marked unparked with no SetWindowPos call → window stayed off-screen forever.
- Fixes: park captures real rect via `GetWindowRect` (fallback: tracked pos, filtered off-screen); restore falls back to (100,100) if no target; restore retries every loop until `SetWindowPos` succeeds (never clears parked on failure); App syncs egui `OuterPosition` on unpark edge.
- Verified: park log now `hide_pos=Some((32,32)) got=1 ret=1`. In-game unpark still needs user test; send `lmu-overlay-debug.log` if it recurs.

### 33. Revert off-screen parking; draw-nothing hide + grace-loop fix (2026-12-13)
- User correction: LMU is borderless (not fullscreen); §30 reader-park diagnosis superseded. Off-screen parking (§18-32) removed entirely — window never moves to park, so reappearance on track is unconditional (next frame draws pill).
- Found grace loop: periodic position saves (float jitter) rewrote config every ~1s → live-reload refreshed hide grace forever → pill could never hide (and confused earlier tests). Fixed: grace refreshes only on real setting value changes; position-save compare tolerant (>1px).
- Hide = draw nothing (transparent frames, heartbeat continues). Verified: pill pixels = background at 6s off-track (window present but invisible).
- Build: release PASS. In-game reappear needs user test (trivially next frame by construction).

### 34. Git repo prepared (2026-12-13)
- Local repo init on `main`, first commit: project files only (`Cargo.toml`, `Cargo.lock`, `src/`, `assets/wheel.rgba`, `TASKS.md`, `.gitignore`). Vault files (`.obsidian/`, `Welcome.md`) and `target/` excluded.
- GitHub push pending user: create empty **private** repo `lmu-telemetry-overlay`, then `git remote add origin <url>` + `git push -u origin main`. No release (WIP).

### 35. Pushed to GitHub (2026-12-13)
- Private repo `marky0-commit/lmu-telemetry-overlay`, branch `main` tracking `origin/main`.
- Commits: `feat: LMU telemetry overlay (WIP)`, `docs: add README and MIT license` (MIT, © Mark Harvey Dolera).
- No release published (WIP); `.gitignore` present (target/, vault files, configs/logs excluded).

### 36. Cleanup pass + PLAN/PRIORITIES docs (2026-12-13)
- Removed: legacy %APPDATA% config fallback (portable exe-dir only), unused `Win32_UI_Input_KeyboardAndMouse` feature, `mapping_open` diagnostic branch (single WAITING message), duplicate `was_connected` (reuses `prev_connected`), dead `is_hidden`, optional wheel wrapper (now required handle), stale comments. Clippy clean.
- Kept intentionally: explicit `Vehicle` layout fields (offset safety), diagnostic-free reader guards, periodic position save (survives `taskkill /F`).
- Added `PLAN.md` (compact current plan; supersedes Pending below) and `PRIORITIES.md` (locked principles — do not edit without owner instruction).
- Build/smoke: release PASS both exes; `target/debug` removed. Pushed.

### 37. Single-exe merge: tray + built-in settings window (2026-12-13)
- Settings UI moved into overlay exe as deferred viewport (shared `UiSettings` state, apply-on-change: passthrough/size/save). Separate `lmu-settings` binary deleted.
- System tray: manual Win32 `Shell_NotifyIconW` on message-only window, icon = IDI_APPLICATION, tip "LMU Telemetry Overlay", callback menu (Settings / Show-Hide toggle / Quit) + left-click toggle. Events via channel polled in `update()`; Show clears forced-hide + 10s grace, Settings opens window, Quit closes app (tray icon removed on exit).
- Overlay behavior unchanged otherwise (trace/bars/hide logic §33, LWA opacity, region clip, single-instance, portable config).
- Build: clippy clean (all targets), release PASS single exe 4.23 MB. Smoke: overlay+settings-window codepaths compile/run; tray menu needs owner click test (message window not externally findable for automation). README/PLAN updated for single exe.

### 38. Live resize from settings window fixed (2026-12-13)
- Bug: scale clicks in settings window didn't resize live (locked toggle had same flaw). Cause: deferred settings pass runs after root update snapshots state, so same-frame before/after diff always saw no change.
- Fix: persistent `applied_settings` snapshot diffed every frame; changes apply (passthrough, InnerSize, save) next frame regardless of pass order.
- Build: clippy clean, release PASS, smoke alive. Config restored after test.

### 39. Rectangle pill redesign (semicircle removed) (2026-12-13)
- Owner request preceding feature work: plain rectangle pill instead of semicircular right cap.
- Removed: semicircle rounding (square corners), Win32 window-region clipping code/field. Tray WNDCLASS still needs GDI feature (kept).
- Everything else unchanged (wheel position/size, hide logic, opacity, tray, settings).
- Build: clippy clean, release PASS, smoke alive, user config restored.

### 40. Trace well redesign (change 1/owner polish series) (2026-12-13)
- Trace area now recessed vs pill: darker base (11,11,14 @235 vs pill 18,18,20), throttle-green top hint strip + brake-red bottom hint strip (bar colors, alpha 55), 1px inner stroke for edge definition. Lines/gridlines/data untouched.
- Verified by screenshot (autohide off, WAITING state): trace well clearly separated from pill body.
- Build: release PASS; config restored after test.

### 41. Trace redesign corrected per reference (change 1 redo) (2026-12-13)
- §40 strips/stroke rejected by owner ("very wrong"). Reference shows seamless near-black trace area (same darkness as bar tracks) with thick bright neon lines.
- Fix: removed green/red hint strips + inner stroke; trace fill flat (14,14,16 @245). Shared GREEN/RED consts brightened to neon (0,230,80)/(255,45,45) — lines AND bar fills now match reference colors. Stroke width 2.5→3.5.
- Not copied from reference: semicircle cap (rectangle stays per §39), their wheel photo, delta/ghost traces, striped bar fill texture.
- Verified by screenshot (WAITING state): seamless dark trace, no strips. Line brightness needs live LMU check.
- Build: release PASS; config restored after test.

### 42. Trace canvas = bar-track color; lines smoothed (change 1 corrected) (2026-12-13)
- Owner clarification: §41 changed wrong thing (line colors). Canvas now uses bar-track color `TRACK_C` (44,44,48) — same tone as F/B/T bar slots, clearly separated from black pill. GREEN/RED consts and 2.5px width restored to pre-§41 values.
- Lines smoothed: Catmull-Rom curves (3 subdivisions/segment) through existing 3-point-smoothed values, drawn as single polylines per series with gap breaks; ABS segments overdrawn yellow per original segment. Clamped to canvas bounds (no overshoot outside).
- Verified by screenshot: canvas grey panel distinct from pill, no strips. Line smoothness needs live LMU check.
- Build: clippy clean, release PASS; config restored after test.

### 43. Remove FFB bar; thick close B/T bars, no letters (change 2) (2026-12-13)
- FFB removed everywhere: bar, `Sample.ffb`, reader torque smoothing, `FFB_C` const, README/PLAN mentions. Torque struct field kept as layout-only (offset to ABS @746).
- Bars now Brake + Throttle only: thicker (0.18×height, was 0.12), close gap (0.05×height), taller (0.64). F/B/T letters removed; percentage numbers above kept.
- Trace widened into freed space (0.465→0.495 of width). Everything else unchanged.
- Verified by screenshot: 2 thick close bars, numbers only, no labels. Build: clippy clean, release PASS; config restored.

### 44. Bars level with graph bottom (2026-12-13)
- Bars floated ~12px above trace bottom (`bar_h=0.64h` ended at 82% height vs trace bottom 94%). Fixed: `bar_h = trace.max.y - bar_top` — bar bottoms exactly level with graph bottom at every scale.
- Verified by screenshot: B/T bar bottoms align with trace box bottom. Build: release PASS; config restored.

### 45. Cleanup pass — verified nothing breaks (2026-12-13)
- Audit: clippy clean before/after; grep for stale terms (FFB/F/B/T/semicircle/settings-exe) across src + README + PLAN.
- Removed/fixed: PLAN.md stale F/B/T + semicircle-region lines; TASKS Pending list superseded by PLAN.md pointer; settings viewport id renamed `lmu-settings`→`settings`. No code behavior changes beyond that.
- Verified: release build PASS, smoke screenshot identical composition (rectangle pill, grey trace canvas, 2 bars + numbers, wheel). `target/debug` + test debug log removed; user config restored.

### 46. Trace reaches right edge; gridlines edge-to-edge (2026-12-13)
- Bug: trace lines stopped ~1s of width short of canvas right edge. Cause: final segment skipped when its dt>0.5s (gap-break rule), truncating line before latest point at edge.
- Fix: final segment (`b == last`) always valid → line reaches right edge; mid-trace gaps still break. Gridlines now span full canvas width (was inset 4px each side).
- Verified by screenshot: gridlines edge-to-edge. Endpoint needs live data check. Build: release PASS; config restored.

### 47. Trace uses full canvas width (no gap truncation) (2026-12-13)
- Bug: lines ended ~1s of width short of right edge (gap-break flushed the run; post-gap flat part hid under other line). Owner: lines must align/use full graph canvas.
- Fix: removed dt gap-break entirely — lines continuous across pauses to the right edge (latest point always at edge). Window-edge break kept (off-window segments skipped, clamped at canvas bounds).
- Build: clippy clean, release PASS, smoke alive; config restored. Live endpoint needs owner LMU check.

### 48. Trace plot inset — lines inside canvas borders (2026-12-13)
- Bug: at 0%/100% stroke centered on canvas top/bottom borders, overlapping outside the graph edge.
- Fix: plot area = canvas shrunk 3px all sides; point mapping + Catmull-Rom clamp use plot bounds. Lines at extremes now sit inside canvas (full width retained, 3px inset).
- Verified live (LMU was running during test): brake=100% line inside top border, throttle=0% line inside bottom, both full-width. Build: release PASS; config restored.

### 49. Traces use entire canvas edges (inset reverted) (2026-12-13)
- Owner: §48 inset left unused space at top/bottom/left/right. Plot area now = full trace rect again: 100% at top border, 0% at bottom border, latest at right border, window-oldest at left border. Gridlines already edge-to-edge.
- Build: release PASS; smoke screenshot (pause menu) shows full-width gridlines; config restored.

### 50. Half-stroke plot inset — extremes inside borders (2026-12-13)
- Deferred from §49 session: at 100%/0% the 2.5px stroke centered on canvas borders and spilled outside (only visible when driving to extremes).
- Fix: plot = canvas shrunk 1.5px (≈half stroke) on all sides. Extremes sit just inside borders; horizontal coverage essentially full (no perceptible unused space vs 3px inset §48).
- Build: release PASS; smoke screenshot clean; config restored.

### 52. Horizontal full-bleed plot (offset idea rejected by owner) (2026-12-13)
- Owner clarified: no throttle-over-brake offset trick; overlap at 0% is acceptable. Real issue was unused space at canvas left/right ends.
- Fix: single plot for both series — full canvas width (zero horizontal inset, traces touch left/right edges), vertical inset 1.5px only (extremes inside top/bottom borders, no overlap outside, no perceptible top/bottom space).
- Build: clippy clean, release PASS; smoke screenshot clean; config restored.

### 53. Trace spans full canvas width + smoother curves (2026-12-14)
- Owner: driving trace left edge sat inside the canvas (garage looked full). Pixel check of screenshots: canvas x40..221, red line 44..220 → 4px left gap.
- Cause: x divided by fixed 5 s window, but 300 samples @ 60 Hz span ~4.98 s → oldest sample landed inside the canvas.
- Fix: visible range = newest 5 s (`partition_point`), x normalized to that range's own span → oldest visible sample maps exactly to canvas left edge, newest to right edge. Helper `trace_x` + 2 unit tests (edges, 300-sample span regression). Gap-break branches removed (all visible segments drawn as one polyline per series).
- Smoothness: 3-point → 5-point binomial smoothing (1,4,6,4,1)/16, Catmull-Rom subdivisions 3 → 6. Bars/numbers/ABS logic untouched.
- Build: clippy clean (all targets), `cargo test` 2/2 PASS, release PASS (4.23 MB < 5 MB); smoke screenshot composition unchanged; config restored, debug artifacts removed.

### 54. Cleanup + hidden-state repaint throttle; GPU audit (2026-12-14)
- Cleanup (no behavior change): README stale "beside the exes" → single exe, size 3.9 → 4.2 MB; TASKS header size updated; stale "settings exe" comment; redundant `let pl = plot` alias; stray blank lines.
- Perf: repaint request moved after the hide decision. While hidden (auto-hide off-track, pause, tray Hide) it was still scheduling 30/200 ms repaints that drew nothing — now 500 ms heartbeat. Reader thread still wakes the UI instantly on session start; visible behavior unchanged.
- Measured idle (no LMU, hidden): 0.00% TM-style CPU, working set 83.5 MB.
- GPU while driving (~2%): DWM transparent-window composition per presented frame. RAM/CPU caching cannot lower it; only frame cap or window size can. 30→25 fps ≈ −17%, 30→20 ≈ −33% at the cost of trace smoothness — owner decision, not changed.
- Build: clippy clean (all targets), tests 2/2 PASS, release PASS 4.23 MB; smoke screenshot composition unchanged; config restored, debug artifacts removed.

### 55. Gear/speed block centered; bigger wheel at canvas margin (2026-12-14)
- Speed + `km/h` block was 4% of height too low: group center sat below the big gear. Speed moved up (`cy − 0.06h`, was `0.10h`) → with `km/h` at `cy + 0.12h` the two-line block is exactly centered on the gear.
- Wheel enlarged from `0.34h` radius to `h/2 − 6` → same 6px top/bottom/right margin as the trace canvas, never touching it (was ~16% dead space top/bottom).
- Gear+speed group shifted 0.006w left so 3-digit speeds keep ~1–5px clearance from the bigger wheel at all three scales.
- Verified by screenshot: wheel spans pill height minus canvas margins; bars/trace/numbers unchanged. Build: clippy clean, tests 2/2, release PASS; config restored.

### 56. Tray menu Quit fix (2026-12-14)
- Bug: clicking tray menu items (notably Quit) did nothing. Cause: popup owner was a message-only window (`HWND_MESSAGE`), which Windows cannot make foreground — the classic tray quirk where the menu opens but clicks are swallowed.
- Fix: tray window is now a hidden top-level window (same class/callback, never shown); added the standard `PostMessage(WM_NULL)` after `TrackPopupMenuEx` to return focus.
- Quit hardened: tray + settings Quit now save config, delete the tray icon and `process::exit(0)` immediately (previously `ViewportCommand::Close` only closed on the next frame).
- Verified end-to-end: automated tray menu open → Quit selected → process exited, config restored. Smoke: overlay renders as before; no extra visible window. Build: clippy clean, release PASS.

### 57. Settings opens with overlay; tray Settings focuses it (2026-12-14)
- Settings window now opens on launch (`show_settings: true`) so size/lock/opacity are visible without hunting the tray icon.
- Tray **Settings** reopened the window but left it behind other apps (had to click the taskbar/pill first). Cause: Win32 foreground lock denies plain `SetForegroundWindow` when another app owns the foreground.
- Fix: one `force_foreground()` helper (attach input thread → `BringWindowToTop` + `SetForegroundWindow` → detach). Used for the tray menu owner and for the settings window, retried for ~15 frames until it actually holds the foreground.
- Tray menu owner is now a visible off-screen `WS_POPUP | WS_EX_TOOLWINDOW` (`ShowWindow(SW_SHOWNA)`): a hidden/message-only owner cannot take foreground, which is what swallowed menu clicks.
- Settings window is always-on-top, like the pill, so it is visible over borderless LMU.
- Verified: launch → settings visible + foreground; close → gone; tray Settings → visible + foreground (own test passed); tray menu reports the overlay tray window as foreground owner (click-swallow fixed); Quit path unchanged and still exits. Overlay rendering unchanged (smoke screenshot). clippy clean, tests 2/2, release 4.23 MB.
- Cleanup: dropped `HWND_MESSAGE` and the dead `TRAY_OWNER` static path, single `force_foreground` helper shared by tray + settings, TODO-free diff, README usage line updated.

### 58. Full cleanup before next features (2026-12-14)
- `Vehicle` now declares only fields the overlay reads (`elapsed`, `local_vel`, `gear`, unfiltered throttle/brake/clutch, filtered steering, `abs_active`); the dead `id`, `delta_time`, unfiltered steering, filtered throttle/brake/clutch and `steering_shaft_torque` fields became explicit padding. Dropped the `#[allow(dead_code)]`; every offset and the 1_888 B size are still compile-asserted.
- Reader: flattened a redundant lock block. Moved the `lmu_telemetry_overlay` import up with the others. Fixed stray over-indentation in the wheel mesh block and a double blank line.
- Win32: magic numbers replaced by named constants (`WS_EX_TOOLWINDOW`, `WS_POPUP`, `SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED`).
- `Cargo.toml`: sections spaced, features sorted one per line, added `description`/`license`/`publish = false`. No dependency or feature removed (all still used).
- `.gitignore`: dropped the line covered by `*.log`.
- `PLAN.md`: settings window is documented as opening with the overlay.
- Verified: clippy clean, tests 2/2, release 4.23 MB unchanged; smoke run (settings closed) renders the pill exactly as before. Config restored.

### 59. Feature spec for custom images (2026-12-14)
- Owner asked (aesthetic, maybe impossible): user-chosen telemetry background image and user-chosen wheel image.
- No code. Added `FEATURES.md`: feasibility, format options (raw RGBA / BMP / `image` crate / embedded), scope questions, config sketch, size+RAM cost, fallback rules, acceptance checks, suggested order.
- Short answer: both feasible; wheel skin is easy (texture already exists), background is a texture swap with a dim scrim. Opacity/hide/perf untouched because `LWA_ALPHA` dims the whole window.
- Blocker to decide: file format vs the <5 MB exe budget (PNG/JPEG support costs ~0.6–0.9 MB; BMP ~30 KB).
- README project structure lists `FEATURES.md`.

### 60. No-distortion rule added to image spec (2026-12-14)
- Owner requirement: custom background/wheel images must never stretch/squeeze when their size/ratio differs from the pill/quad.
- `FEATURES.md` updated (no code): background = proportional scale + center cover-crop (UV window, overflow cropped off-screen, no letterbox bands, smaller images upscaled proportionally); wheel = center-crop to 1:1 square, rotates rigidly. Pill aspect is fixed at all scale presets, so crop computed once per image.
- Rejected in spec: contain/fit for background (empty bands). Added no-distortion acceptance checks (16:9 + portrait test images, circle stays round) and an open decision bullet (cover-crop vs fit-whole).

### 61. User warning/guide for custom images (2026-12-14)
- Owner asked for a warning/guide so users know required formats/ratios before changing aesthetics. No code.
- `FEATURES.md` now leads with a user guide section: exact filenames beside exe (`bg.bmp`/`wheel.bmp`), BMP planned (no renamed PNGs, static only), background best 4.3:1 (`1290×300`/`1720×400`/`2048×476`, max `2048×512`, center-crop warning — 16:9 keeps middle ~41%), wheel square 1:1 (`512×512` rec., max `1024×1024`, 32-bit transparent, wheel must be centered), dim/readability warning, Do/Don't checklist, fallback/removal behavior.
- Marked "not built yet" so users don't expect it in current build.

### 62. Image-feature decisions locked by owner Q&A (2026-12-14)
- Owner answered 8 narrowing questions; `FEATURES.md` updated, no code:
  scope = pill background only (canvas/bar tracks stay solid `TRACK_C`); format = BMP only first; background = center cover-crop, never stretch; dim slider 0–90% default 60%; wheel = center-crop to square; wheel transparency = 32-bit alpha; reload = live (~1 s).
- Replaced the "Open decisions" section with "Decisions locked by owner"; fixed stale whole-pill wording in scope/canvas/suggested-order and hardened the wheel-format guide row.

### 63. One-feature-at-a-time rule + work list (2026-12-14)
- Owner rule, recorded in `PRIORITIES.md` process rules (owner explicitly instructed editing that file): build/polish/verify/owner-test ONE feature completely before next; never batch multiple features; if owner or assistant tries to break it, assistant must scold/call it out and stop until exactly one feature is queued.
- `FEATURES.md` "Suggested order" replaced with a checkbox work list in execution order: (1) wheel skin, (2) background image, (3) optional PNG/JPEG — each finished before next starts.
- No code built. Owner will ask his pre-build question next; build still pending that.

### 64. Feature 1 built: custom wheel image (2026-12-14)
- Work-list item 1 only (background intentionally untouched, per one-at-a-time rule).
- `wheel.bmp` beside exe: uncompressed 24/32-bit BMP parser, center-crop to square (UV-style crop, never stretch), max 1024×1024 rejected, all-zero alpha treated as opaque (some encoders leave byte unused). Missing/corrupt/oversized → embedded wheel.
- Live reload in existing 1 s watcher: file add/swap/delete swaps texture next check, no restart.
- Verified: clippy clean, tests 3/3 (new BMP crop test), release 4.24 MB. Live local test: embedded → cyan `wheel.bmp` appeared (round, transparent corners) → swapped magenta live → deleted file → embedded restored. Config restored, test `wheel.bmp` removed, `target/debug` removed.
- Owner live test pending: steering rotation with a real custom wheel in LMU. Item 2 (background) not started until owner polishes/tests this.

### 65. Parser widened: BI_BITFIELDS wheel BMPs accepted (2026-12-14)
- Owner's `wheel.bmp` didn't load: editor exported V5 header + compression 3 (`BI_BITFIELDS`), parser required `BI_RGB` (0). Owner chose option 2 (widen parser, no perf cost — load-time only, same texture/draw path).
- Parser now accepts compression 3 at 32bpp only with exact standard BGRA masks (RGB at file offset 54; alpha mask `0xFF000000` required when header ≥108/V4+), data offset ≥66. Non-standard masks still rejected → embedded fallback.
- Verified: clippy clean, tests 3/3 (V5-mask variant + wrong-mask rejection added), release 4.24 MB. Live test with a V5/bitfields-shaped file loaded correctly.
- Note: owner's original `wheel.bmp` was no longer present in `target\release` (or anywhere in project) at test time — needs re-drop beside exe; his format now works as-is.

### 66. Owner's wheel is now the built-in default (2026-12-14)
- Replaced embedded `assets/wheel.rgba` with owner's `Downloads\wheel.bmp` (512×512): center-cropped (already square), downscaled proportionally to 256×256 RGBA (262144 B, same as before — exe stays 4.24 MB, no stretch).
- No code change needed: startup + reload fallback now resolves to the new embedded wheel; an external `wheel.bmp` beside the exe still overrides it live.
- Verified: clippy clean, tests 3/3, release PASS; screenshot with NO `wheel.bmp` beside exe shows the new wheel as default. Config restored. Old asset backed up in temp only (git history retains it).

### 67. Embedded wheel downscaled to 128×128 (2026-12-14)
- Owner chose lowest sensible resolution (128). Regenerated `assets/wheel.rgba` directly from the 512² source at 128×128 RGBA (65,536 B, was 262,144 B); `WHEEL_PX` 256→128. Exe 4.24→4.05 MB.
- Rationale: displayed wheel is ~88 px (Normal) / ~108 px (Large) at 100% DPI, so 128 covers both; 64 would be visibly blurry, 256 was unused overkill. Perf unchanged (single quad; −192 KB VRAM/exe only).
- Verified: clippy clean, tests 3/3, release PASS; Large-scale screenshot shows clean edges, no visible blur. README size updated. Owner live check still pending for rotation at his DPI.

### 68. Settings-integration added to work list (2026-12-14, no code)
- Owner asked if image features can live in Settings (guide/controls). Answer recorded in `FEATURES.md`: yes — dim slider with item 2 (`bg_dim`, like opacity); guide text = plain labels, zero cost; open-folder button via stdlib explorer; preview via egui Image optional. Reload button + on/off toggles rejected (live reload + file presence already cover them; toggles = needless state).
- Work list renumbered: 1 wheel skin (built, owner test pending), 2 background image, 3 settings guide + controls, 4 optional PNG/JPEG. One-at-a-time order unchanged; item 3 waits for item 2.

### 69. Settings redesign added as work item 2 (2026-12-14, no code)
- Owner asked: professional settings redesign, performance-controlled, accessible/easy-to-read, current window too small; placement delegated.
- Placed as item 2 (right after wheel skin owner's test, before background) so dim slider + guide land in finished layout. List renumbered: 1 wheel skin, 2 settings redesign, 3 background image, 4 settings guide/controls, 5 optional PNG/JPEG.
- Spec in `FEATURES.md`: ~420×320 fixed window, grouped sections (Display/Behavior/App), larger built-in fonts, bigger targets/spacing, descriptive/high-contrast labels, keyboard focus kept; all existing behaviors preserved. Perf guardrails: drawn only when open, no animations/textures/deps in this item, heartbeat/caps untouched.

### 70. BG scope interview: semi-dark canvas/tracks, upper focal; scope pending (2026-12-14)
- Owner (anime bg use-case) asked whole-pill vs pill-bg-only + requested interview. Answered 5 questions: scope returned as counter-question "whole pill still vivid?"; canvas = semi-dark, tracks = semi-dark, dim = 60% everywhere, focal = upper third.
- Explained layer stack: image → 60% whole-pill scrim (image ×0.4) → canvas ≈50% black (≈×0.2 behind trace) → opaque trace lines/bar fills/white numbers drawn last, colors untouched. Telemetry stays vivid; image is muted instead. Weakest over busy art: gridlines + small grey km/h text.
- `FEATURES.md` updated: scope marked pending owner final pick (provisional whole-pill), center-crop superseded by upper-third focal in decisions/guide/work-list. No code.

### 71. Final confirms: whole-pill scope, 420×320 settings, moderate text (2026-12-14)
- Owner answered last 3 questions: BG scope = whole pill (supersedes pill-bg-only lock; telemetry vivid via opaque-over-scrim stack), settings window = 420×320 fixed, settings text = moderate bump (~15–16px body).
- `FEATURES.md` updated everywhere (scope/canvas/work-list/decisions/spec). Interview complete: no open blockers remain.
- Deferred by design (not blockers): item-4 extras (open-folder/preview) decided at item-4 stage; PNG/JPEG budget re-check at item-5 stage; exact scrim alpha tuned during item-3 polish with owner screenshots.
- Gate unchanged: item 1 owner live test first, then item 2 (settings redesign) build on owner go.

### 72. Item 2 built: settings redesign (2026-12-14)
- Window 340×250 → 420×320 fixed. Grouped sections Display (Size, Opacity) / Behavior (Locked, Auto-hide) / App (Quit) with separators. Settings-scoped typography via clone-on-write Ui style (Body/Button 15.5px, Heading 20px, section labels strong 16.5px) — pill unaffected (screenshot-verified). Bigger targets: item spacing 8×3, button padding 10×4, slider width 280. Behavior identical: live-apply diff logic, always-on-top, focus-retry, close=hide, Quit — all untouched below the panel.
- Verified: clippy clean, tests 3/3, release 4.06 MB. Screenshots: grouped layout readable, Quit button fits after spacing tighten. Interaction: real click on Large → selected, pill resized, `scale=2` saved. Tray plumbing: left-click toggle hide→show verified; tray *menu* synthetic clicks remain harness-flaky (known §57 limit — menu selection needs real input; tray/menu code untouched by this diff). Owner real tray click = final check.
- Note: owner's beside-exe `wheel.bmp` (classic spoked 128²) currently overrides embedded default — by design; deleting it restores the embedded modern wheel.

### 73. Settings organization pass added as work item 5 (2026-12-14, no code)
- Owner requested a final organize-settings step after features land in Settings. Added as item 5 (after guide/controls item 4, before optional PNG/JPEG renumbered to 6): logical order incl. bg dim, consistent spacing/labels, no duplicates, fits without clipping, most-used first; polish over item-2 design, not a redo; same perf guardrails.
- Starts only after items 3+4 are built and owner-tested (one-at-a-time rule).

### 74. Item 3 built: custom whole-pill background image (2026-12-14)
- `bg.bmp` beside exe via shared BMP decode (BI_RGB/BI_BITFIELDS standard masks): cap 4096/side, 2,097,152 px total. Cover-crop to pill 43:10 in pixels — top-anchored vertical (upper focal), centered horizontal, never stretch. Draw stack: image → dim scrim (`bg_dim` slider 0–90%, default 60%, persisted in config) → semi-dark canvas/tracks (≈50% TRACK_C) → opaque telemetry. No bg/invalid → exact previous solid look.
- Config: `bg_dim` in lib (default 60, clamp 0–90) wired through UiSettings, save_cfg, live config reload, settings-apply diff. Live bg reload in 1 s watcher (add/swap/delete).
- Verified: clippy clean, tests 4/4 (cover-crop added), release 4.07 MB. Live sequence: solid → dropped test bg (purple/cyan, top-crop: bottom orange absent, muted at dim 60) → config `bg_dim=0` vivid live → deleted bg → solid restored. Settings screenshot: Background dim slider fits 420×320 layout. Test bg removed, config restored, owner's `wheel.bmp` untouched. Owner anime-bg live test pending; item 4 not started.

### 75. Item-3 polish: HUD text outline for readability over bg art (2026-12-14)
- Owner: bg works perfectly; text needs outline/readability. `txt()` now draws black α185 copies at 8 offsets (1.0–1.75px scaled by font size) under the main color — applies to WAITING text, bar numbers, gear, speed, km/h. Settings text untouched (solid window bg).
- Verified: clippy clean, tests 4/4, release 4.07 MB. Screenshots: at bg_dim=0 over bright purple/cyan test art all texts gain dark edge and stay readable; solid default look unchanged (outline invisible on dark, small text not blotted). Test bg removed, config restored.

### 76. Outline perf answer + toggle added to item 4 (2026-12-14, no code)
- Perf: negligible by construction. Text draws only on repaint frames (hidden = draw nothing, idle heartbeat unchanged → idle stays ~0%). Driving is capped 30 fps regardless; ≤5 short texts ×9 passes (glyphs atlas-cached) is orders below the ~3,600-point trace tessellation already done per frame. No new textures/deps. Not measured in a live LMU session here — owner Task Manager driving % is the confirmation; margin argument makes regression implausible.
- Owner asked to add outline toggle to list item 4: `FEATURES.md` updated (work list, Settings-integration bullet, config sketch `outline=1`). Toggle = Display checkbox, persisted, default on; off restores single-pass text. Lands with item 4, after item 3 owner sign-off.

### 77. Fix: black bar left behind by auto-hide over LMU (2026-12-14)
- Owner report: with bg image, auto-hide left a translucent black bar where the pill was (LMU surface). Local desktop repro hid cleanly — difference is the game surface: per-pixel alpha can be discarded/frame retained there, so a cleared-but-black framebuffer shows through as a bar. (Same mechanism the LWA opacity path already works around.)
- Fix in `update`: LWA opacity block moved after the hide decision; effective opacity = 0 while `desired_hidden`, restored to the user's opacity the same frame the pill shows again. Whole-window alpha 0 hides any retained frame regardless of RGB/alpha handling. Visible-state behavior unchanged.
- Verified: clippy clean, tests 4/4, release PASS; sequence visible(bg) → auto-hidden (clean) → tray toggle show (pill back at full opacity) → forced hide (clean). Owner LMU confirmation pending — if bar persists there, next step is a live-window capture over LMU to inspect the actual frame.

### 78. Instant topmost on show/session-start (2026-12-14)
- Owner: had to alt-tab to overlay every time LMU hit track. Fix: on hidden→visible transition OR connected rising edge (and visible), one `SetWindowPos(HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE)` — raises pill above LMU instantly without activating it (focus/keyboard stay in LMU). Transition-only call, zero steady-state cost (perf asked/confirmed before build).
- Verified: clippy clean, tests 4/4, release PASS; local autohide hide → tray show sequence returns pill correctly (owner anime bg visible in shot). LMU z-order confirmation pending owner test (borderless mode; exclusive fullscreen remains a known limit).

### 79. Stay-on-top added as focused item 4; background checked complete (2026-12-14, no code)
- Owner: §78 transition topmost insufficient — still alt-tabs to overlay after menu→track. Background image verified/checked by owner ("works perfectly" incl. outline polish) → item 3 marked [x].
- Owner-directed priority insertion: new item 4 "Stay on top over LMU (focused bugfix)" ahead of guide/controls (renumbered 5), organization (6), PNG/JPEG (7). Scope recorded: diagnose timing/band, escalate throttled periodic NOACTIVATE topmost re-assert while visible + WS_EX_TOPMOST reapply; verify 3× menu→track, focus stays LMU.
- No code this turn; item 4 is the next focus on owner go.

### 80. Item 4 built: periodic topmost re-assert while visible (2026-12-14)
- Escalation over §78 transition-only fix (owner: still alt-tabbed): (1) existing exstyle re-assert now also reapplies `WS_EX_TOPMOST` alongside `WS_EX_LAYERED` when either is stripped; (2) throttled 250 ms `HWND_TOPMOST|SWP_NOACTIVATE` re-assert while visible (and settings closed, so pill never covers Settings) — wins LMU's later re-raise within ~250 ms. Transition call kept for instant same-frame raise. No activation/focus change; 4 calls/s visible, none hidden.
- Verified: clippy clean, tests 4/4, release PASS 4.07 MB. Local check: pill exstyle has LAYERED+TOPMOST set; foreground stayed on the browser across re-assert samples (no focus theft). Owner LMU test pending: 3× menu→track, no alt-tab, steering keys immediate.

### 81. Stay-on-top root cause found: Win+D minimizes the pill (2026-12-14, diagnosis only)
- Owner clarified trigger: open overlay → close settings → press Show Desktop → play LMU → overlay doesn't show (alt-tab restores it).
- Local proof (keyboard Win+D, not COM ToggleDesktop which differs): pill `IsIconic=False→True` after Win+D, screenshot shows desktop with pill gone; second Win+D restores it. Pill is minimized, not just covered — `SetWindowPos(HWND_TOPMOST)` does not un-minimize, and our code draws happily to the minimized surface forever.
- Planned fix (next build, on owner go): in the existing throttled visible check, if `IsIconic(hwnd)` then `ShowWindow(SW_RESTORE)` + immediately `force_foreground(previous_fg)` (existing helper) so focus returns to LMU same-frame; guard previous fg (not null/pill/settings). Fallback option if focus-fight annoys: WS_EX_TOOLWINDOW prevention test (also removes taskbar/alt-tab presence — behavior change, owner choice).
- No app code changed this turn (owner: read first before code). Diagnosis scripts + screenshots in temp only.

### 82. Item 4 fix built: un-minimize pill after Show Desktop (2026-12-14)
- In the throttled visible topmost tick: if `IsIconic(hwnd)`, capture foreground, `ShowWindow(SW_RESTORE)`, then `force_foreground(prev)` (guarded non-null/not-pill) so LMU keeps focus same-frame. Fires only while visible+settings closed; while auto-hidden it waits until track-show frame (tick overdue → immediate).
- Verified: clippy clean, tests 4/4, release PASS. Keyboard Win+D local test: before iconic=True (pre-fix) → now iconic=False 1 s after Win+D, pill visible over desktop in screenshot, foreground unchanged (desktop fg preserved, not pill). Owner LMU sequence retest pending: Win+D → launch LMU → track, expect pill present with no alt-tab.

### 83. Item 5 built: tray Settings works while pill minimized (2026-12-14)
- Owner: stay-on-top works perfectly (item 4 checked). New tray bug inserted first in list: tray→Settings didn't appear until hovering the app.
- Diagnosis (reproduced locally): Win+D-minimized + auto-hidden pill → tray menu Settings click lands (event queued) but settings never created in 10 s. While minimized, winit delivers no redraws, so `update()` stalls and eframe never processes the deferred viewport output. Hover/taskbar restore un-minimizes → frames resume → settings appears.
- Fix: `unminimize_pill()` in `tray_proc` (window proc always runs) on Settings/Show-Hide menu commands and tray left-click, using stored `PILL_HWND`, before sending the event. Focus retries now only burn once the settings window exists.
- Verified: clippy clean, tests 4/4, release PASS; same repro scenario now opens Settings visible+foreground immediately, pill un-minimized. Owner retest pending. Guide/controls renumbered to item 6.

### 84. Next-build plan listed: taskbar toggle + tray paint-kick (2026-12-14, no code)
- Owner asked to list all next-build (item 5 remainder) work + perf impact before building:
  1. Taskbar toggle: `WS_EX_TOOLWINDOW` set on hide transitions (auto-hide + forced hide), cleared on show — tray-only while hidden, auto-restored on track. One style write per transition via existing exstyle block; verify bit persistence vs winit stripping locally.
  2. Tray paint-kick: in `tray_proc` Settings/Show-Hide, after §83 un-minimize, `UpdateWindow(pill)` + `HWND_TOPMOST|SWP_NOACTIVATE` raise — forces a paint/frame while LMU occludes pill (hover-equivalent). User-click only.
  3. Verify: clippy/tests/release; local exstyle bit on/off across hide/show; minimized tray-Settings scenario (§83) still passes; owner LMU check (menu no taskbar btn → track btn+pill back, tray Settings immediate).
- Perf: zero steady-state cost — no new timers/frames/textures; calls occur only on hide/show transitions and tray clicks. Driving/idle budgets unchanged. Scope recorded in FEATURES item 5.

### 85. Item 5 completed: taskbar toggle + tray paint-kick + pre-created Settings (2026-12-14)
- Taskbar toggle: hide transitions (auto-hide or forced) set `WS_EX_TOOLWINDOW` (in existing exstyle re-assert, writes only on mismatch) → no taskbar/alt-tab while hidden, tray-only; cleared same-frame on show/track. Verified 3 launch cycles: visible tool=False, hidden tool=True persists, layered/topmost intact.
- Tray paint-kick: `kick_pill()` (renamed from unminimize_pill) on Settings/Show-Hide/left-click = un-minimize + topmost NOACTIVATE + `UpdateWindow` forced paint (from `Graphics::Gdi` in windows-sys 0.59).
- Pre-created Settings: viewport now always registered with `with_visible(show_settings)` (hidden window exists from startup); `tray_proc` Settings branch `ShowWindow(SW_SHOWNOACTIVATE)` directly — appears with zero frames. Replaces reliance on deferred creation timing (observed 9.7 s stall in minimized-hide scenario before this step, instant after).
- Verified: clippy clean, tests 4/4, release PASS 4.07 MB. Scenarios: (1) hidden+minimized → tray Settings visible+foreground immediately, pill un-minimized, tool bit cleared; (2) reopened Settings interactive — click landed on Opacity slider (74%, saved; test coords stale from §74 layout, not an app bug). CPU delta over test window ~0.3 s total. Owner LMU retest pending: menu (no taskbar btn) → track (btn+pill back) → tray Settings immediate.

### 86. Perf fix: invisible Settings viewport drove continuous repaint (2026-12-14)
- Owner reported ~5% CPU / 3% GPU after item 5. Measured locally (idle WAITING, pill visible): settings open 1.266 s CPU/10 s, closed 1.234 s/10 s — busy loop; pill auto-hidden 0.016 s/10 s (near zero). Exstyle churn ruled out by 1M-sample poll (bits stable).
- Root cause: §85 always registers the Settings deferred viewport; an egui viewport's default repaint horizon is immediate, so eframe repaints root continuously at vsync regardless of our 500 ms heartbeat. Owner GPU % follows the extra frames (plus known DWM driving baseline).
- Fix: `sctx.request_repaint_after(500ms)` at top of settings callback. Re-measured: open 0.156 s/10 s, closed 0.016 s/10 s (~0.16% of one core). No other cadence changes (root still governs 33 ms driving cap).
- Regression: minimized+hidden tray-Settings scenario still instant/front. Owner Task Manager in-LMU CPU/GPU recheck pending (driving DWM ~2% GPU is the known floor from §54).

### 87. Item 5 checked by owner (2026-12-14, no code)
- Owner confirmed tray/taskbar behavior works perfectly (incl. §86 perf fix in same build cycle): item 5 marked [x] in FEATURES.
- Next in list: item 6 settings guide + image controls (outline toggle, guide text, optional open-folder/preview), on owner build go.

### 88. Finish-all to v1.0.0 plan recorded (2026-12-14, no code)
- Owner: finish all remaining items now to release the first version. Decisions via Q&A: PNG/JPG = none for v1 (deferred), version = v1.0.0, item 6 extras = guide + outline toggle only (open-folder/preview deferred).
- Sequence recorded in FEATURES (finish-all subsection) + PLAN Next queue: item 6 guide/outline toggle → item 7 settings organization → owner final perf numbers → release prep (bump 1.0.0, README/screenshots, tag v1.0.0, GitHub release). Each build still owner-tested before next (one-at-a-time rule intact).

### 89. PNG item replaced by cleanup pass as last pre-release step (2026-12-14, no code)
- Owner: remove PNG support from the list, replace with cleanup-everything last step (redundant/useless removal, verify nothing breaks). FEATURES item 8 PNG/JPEG → cleanup pass; finish-all sequence + PLAN queue updated (…→ organization → cleanup → perf numbers → release). PNG mentions remaining in FEATURES are historical format analysis + user-guide warning that PNG files won't load (BMP-only) — not planned support.
- No code changed this turn.

### 90. Rename+logo inserted as item 8 before cleanup (2026-12-14, no code)
- Owner Q&A locked: name = **LMU Input Overlay**; logo = monochrome circle+trace-line glyph; scope = README + tray icon (no exe .ico this round). LICENSE verified already present (MIT, Copyright (c) 2026 Mark Harvey Dolera) — no change needed.
- FEATURES: new item 8 rename+logo with full touchpoint inventory (Cargo package/bin + lib import rename, window/settings titles incl. title-search, tray tip/class, kill imagename, config rename with legacy-read migration, doc headers; TASKS history keeps old name). Cleanup renumbered 9, perf 10. PLAN queue + title updated; finish sequence now 6→7→8 rename→9 cleanup→perf→release.
- No code changed this turn (owner: ask first). Rename build is next after items 6–7, per sequence.

### 91. Item 6 built: settings guide + HUD outline toggle (2026-12-14)
- `outline` config (default on, `outline=0/1`) wired lib→UiSettings→save/live-reload/settings-diff like other toggles. `txt()` takes outline flag: off = previous single-pass draws; on = §75 8-offset outline. All 5 pill texts pass `st.outline`.
- Settings UI: Display gains "Text outline (over background)" checkbox beside Background dim; new Images section with 3-line guide (bg.bmp BMP ~4.3:1 top-center, wheel.bmp 32-bit square centered transparent, live ~1s / delete=default).
- Fit: guide+toggle overflowed 320 (Quit clipped at 320 and 360) → window 420×360 + ScrollArea wrap (interim; item 7 organization owns final layout/height call). Screenshot: guide fully visible, App/Quit one short scroll away.
- Verified: clippy clean, tests 4/4, release PASS 4.07 MB. Live: outline on/off via config reload screenshots (WAITING text gains/loses dark edge over bright test bg); settings interactions reuse proven diff→save path (opacity slider click-proven §85). Owner test pending.

### 92. Item 6 checked by owner (2026-12-14, no code)
- Owner confirmed settings guide + outline toggle works perfectly: item 6 marked [x] in FEATURES.
- Next: item 7 settings organization pass (final layout call incl. height/scroll), on owner build go.

### 93. Item 7 built: settings organization (no-scroll fit at 420×440) (2026-12-14)
- Final layout kept in spec order: Display (Size inline row, Opacity, Background dim, Text outline) → Behavior (Locked, Auto-hide) → Images (guide) → App (Quit). Removed item-6 interim ScrollArea; restored comfortable spacing (item 8×2, button padding 10×4) and §72 typography (Body/Button 15.5, Heading 20, sections 16.5).
- Height 360→440 (within item-7 spec allowance for owner approval at test): screenshot shows every section + Quit with bottom margin, no clipping, no scrollbar. 320 was owner-locked pre-guide (§71); 440 is the fit cost of guide+toggle — owner can veto back to scroll/compact at test.
- Verified: clippy clean, tests 4/4, release PASS; settings screenshot fit; CPU open-settings delta 0.078 s/6 s incl. startup. Logic untouched (same diff/save/focus paths proven §72/§85).

### 94. Item 7 checked by owner (2026-12-14, no code)
- Owner confirmed settings organization (420×440 no-scroll fit) works perfectly: item 7 marked [x] in FEATURES, height approved.
- Next: item 8 rename to LMU Input Overlay + minimal logo, on owner build go.

### 95. Name superseded: LMU-OSD (2026-12-14, no code)
- Owner dismissed two interview rounds, then proposed **LMU-OSD** directly: locked as the app name (supersedes §90 "LMU Input Overlay"). OSD = on-screen display; short, functional, minimal.
- Updated ahead of build: FEATURES item 8 inventory (package/bin `lmu-osd`, titles, config `lmu-osd-config.txt`), PLAN/TASKS headers. Logo direction unchanged (monochrome circle+trace, README+tray). Actual rename build remains item 8 in sequence.

### 96. Item 8 built: rename to LMU-OSD + minimal logo (2026-12-14)
- Package/bin `lmu-osd` (+lib crate `lmu_osd`), exe `lmu-osd.exe`; titles LMU-OSD / LMU-OSD Settings everywhere incl. title-search; tray tip `LMU-OSD`, class `LMU_OSD_Wnd`; kill-other imagename updated.
- Config renamed `lmu-osd-config.txt` with legacy fallback read (pre-rename file loads, next save writes new name — migration verified: legacy scale=2 loaded as Large, tray Quit wrote new config scale=2).
- Logo: generated monochrome circle+trace glyph — `assets/logo.rgba` (128² embedded, +64 KB exe) for runtime tray HICON (GDI DIBSection box-downsampled 32px, generic-icon fallback on failure) and `assets/logo.png` (dark rounded square) displayed at README top. No exe .ico (owner scope pick).
- Verified: clippy clean, tests 4/4 (`cargo test --bin lmu-osd`), release PASS 4.13 MiB; settings screenshot shows new title + migrated Large; tray Quit worked with new icon path. Tray glyph itself sits in overflow locally — owner visual check pending.

### 97. Logo embedding clarified + tray/window icons fixed (2026-12-14)
- Owner asked whether embedded logo was added. Audit: README logo ✓; tray icon used manual DIB downsample, and the captured "tray rect" turned out to be the overflow `^` button (chevron), so the glyph itself was never visually confirmed.
- Replaced manual DIB path with standard decoding: embedded PNG-compressed `assets/logo.ico` via `CreateIconFromResourceEx` (Windows scales/decodes), generic-icon fallback retained. Added egui window `IconData` from `logo.rgba` so the running app's taskbar/alt-tab icon is the glyph too. EXE *file* icon (Explorer) still generic — needs a resource-compile step, out of §96 scope; offer as follow-up polish.
- Verified: clippy clean, tests 5/5 (new `embedded_logo_decodes_to_tray_icon`), release PASS 4.16 MB. Tray overflow flyout won't open synthetically — owner visual check of tray + taskbar icons pending (hover/click ^ yourself).

### 98. Exe file icon embedded (2026-12-14)
- Owner asked for the EXE icon too. Regenerated `assets/logo.ico` as multi-size (16/20/24/32/48/64/128/256 PNG entries from dark logo.png); added `winresource` build-dependency + `build.rs` (`rc.exe` from Windows SDK) embedding it as the PE icon resource. Runtime-only dep unchanged; build now needs rc.exe (standard SDK path auto-found).
- Verified: clippy clean, tests 5/5, release PASS 4.19 MB. `ExtractIconEx` on the built exe returns the glyph (32×32 saved + viewed). Launch smoke screenshot: settings title bar shows the logo (window icon also set in §97), layout/DPI normal.

### 99. Item 8 checked by owner (2026-12-14, no code)
- Owner confirmed rename + logo (incl. exe file icon) works perfectly: item 8 marked [x] in FEATURES.
- Next: item 9 cleanup pass (last pre-release step), on owner build go.

### 100. Item 9 built: cleanup pass (2026-12-14)
- Audit: tracked files all purposeful (4 assets all used, hashes distinct); no TODO/FIXME/dead-code warnings (clippy -W all clean); no stale old-name refs in src/Cargo/README/PLAN except intentional legacy-config fallback.
- Removed: duplicate stacked doc comment on `logo_icon` (pre-ICO text). Docs aligned: TASKS header exe → `lmu-osd.exe` 4.19 MB, FEATURES title/intro/guide "not built yet" → built wording, stale 4.23 MB figure, README status → pre-release + size ~4.2 MB.
- `cargo fmt` evaluated and reverted: reformats 584 lines for zero behavior gain (churn); hand style kept. PRIORITIES.md untouched (its own lock — two stale "both exes" lines flagged for owner-directed edit later if desired).
- Verified nothing breaks: clippy clean, tests 5/5, release PASS 4.19 MB; smoke screenshots settings (title-bar logo), tray hide→show, owner bg+wheel intact. Config restored, owner beside-exe files untouched.

### 101. Cleanup follow-up: purge stale target artifacts, fresh rebuild (2026-12-14)
- Owner screenshot showed old-name artifacts in `target\release` (`lmu_telemetry_overlay.*`, `lmu_settings.*`, legacy config) from pre-rename builds.
- Backed up owner's beside-exe files (`bg.bmp`, `wheel.bmp`, `lmu-osd-config.txt`), deleted entire `target/`, fresh `cargo build --release` (82 s), restored owner files. Legacy `lmu-overlay-config.txt` not restored (new config supersedes; code fallback remains for fresh installs).
- Verified: zero files matching telemetry/settings old names anywhere under `target/`; release root now only current `lmu-osd` artifacts + cargo lock files + owner's 3 files (build/examples/incremental dirs are standard cargo folders that regenerate). Fresh exe launches with owner's settings intact (Small, dim 38%, autohide on in screenshot), icon embedded.

### 102. Perf optimization: single text layout, hidden-settings skip, trace subdiv 6→4 (2026-12-14)
- Owner reported 5.9% CPU / ~2% GPU in Task Manager (live, pits) and asked to optimize toward 0%. Honest floor first: literal 0% CPU/GPU while driving a live 30 fps trace is impossible (PRIORITIES honest limit); idle/hidden already ~0% (0.016s/10s).
- Changes (no behavior/look change intended): `txt()` layouts each string once and draws 9 `TextShape`s with override colors (was 9 layouts); settings callback early-returns when hidden (after its 500ms repaint horizon line); Catmull-Rom subdivisions 6→4 (points/frame 3600→2400, still smooth at 213px canvas).
- Measured with live LMU data present (owner machine, pits): 0.531s CPU/10s ≈5.3% of one core ≈1.8ms/frame all-in. Remaining levers if owner wants lower: fps cap 30→20 (-33% CPU+GPU, less smooth) and/or trace stride-2 sampling (-~30% tessellation, ABS blips <60ms could be missed). Not applied — owner pick.
- Verified: clippy clean, tests 5/5, release PASS; screenshots text outline/colors correct with new layout path, settings normal.

### 103. Decision: keep 30fps cap (2026-12-14, no code)
- Owner considered 20fps to cut driving CPU/GPU (~33% saving) and declined: keep 30fps smoothness. §102 optimizations stand as the perf baseline; idle/hidden remains ~0%.

### 104. v1.0.0 released (2026-12-14)
- Owner: everything good, keep as-is, release now. Version bumped 0.1.0→1.0.0 (Cargo.toml/lock), README status + settings list finalized (also fixed stray `ca` prefix on README title), PLAN status → released, tag `v1.0.0` pushed.
- Screenshot: owner's attached in-game capture was not present anywhere on disk (searched Temp/Downloads; lean-terminal paste path doesn't resolve here) — README screenshot section lands in a follow-up commit once owner drops the file at `assets\screenshot.png`. No placeholder/broken image shipped.
- Final verification before tag: clippy clean, tests 5/5, release build PASS (exe ~4.19 MB, icon embedded). GitHub *release page* creation needs `gh` (not installed) or web UI — tag pushed; owner creates release page attaching `target\release\lmu-osd.exe` (or installs gh + auth, then one command).

### 105. GitHub release published (2026-12-14)
- Owner completed `gh auth login`; release page created for tag v1.0.0 with `lmu-osd.exe` attached: https://github.com/marky0-commit/LMU-OSD/releases/tag/v1.0.0 (repo renamed on GitHub to LMU-OSD, still PRIVATE; local remote updated to match).
- Pending owner action: drop in-game screenshot at `assets\screenshot.png` → embed in README + commit (follow-up on main; tag already pushed without it).

### 106. Screenshot added to README (2026-12-14)
- Owner dropped in-game capture at `assets\screenshot.png` (722×270): pill with anime bg, live trace, gear 1 / 15 km/h, custom wheel. Embedded as README Screenshot section (after status). Committed on main post-tag (release v1.0.0 tag unchanged; GitHub renders current README).

### 107. Post-v1.0.0 feature survey: bars, gear RPM, perf (2026-12-16, no code)
- Owner asked for 3 feature groups + survey first, no code. Read source: bars/gap constants (`main.rs` 1127–1152), gear colors (currently forward gear YELLOW, R RED, N white), RPM already in struct (`_unused3` @356 = mEngineRPM f64; car max RPM rF2 `mEngineMaxRPM` @532), perf baseline measured locally: Settings-open idle 1.547s CPU/6s (~26% of one core — new finding), working set 113 MB / private 222 MB idle.
- Survey answered (all recommended): item 11 bars — "Show pedal %" toggle default hidden, full canvas height same width, static 0%/100% ticks; item 12 gear — car max RPM + learned fallback, red gear + top red bar, ~95% threshold; item 13 perf — adaptive fps (30 changing / ~15 steady), RAM best effort + report floor; order 11 → 12 → 13.
- Spec recorded in FEATURES.md items 11–13 + PLAN next queue. No code written; build starts item 11 only.

### 108. Item 11 built: pedal bars customization (2026-12-16)
- Config: `show_pct` key (default 0 = numbers hidden; missing key in old configs loads as hidden), wired through `lib.rs` Config/load/save + `UiSettings`/save_cfg/live-reload/deferred-apply changed checks.
- Settings: checkbox "Show pedal %" in Display (after Text outline); window still 420×440, all sections fit, no clipping (screenshot verified).
- Draw: new pure `bar_layout(rect, trace, show_pct)` (unit-tested): hidden = bars span full trace canvas (top = canvas top, bottom = canvas bottom, same 0.18h width/gap/pos); shown = old layout restored. Static white-alpha 0%/100% end ticks (2px horizontal lines) on each bar, drawn over fill so visible at empty/full.
- Verified: clippy clean, tests 6/6 (new `bar_layout_full_canvas_when_pct_hidden`), release PASS 4.19 MB; smoke screenshots: default hidden (full bars + ticks, no numbers), live config reload to show_pct=1 (old layout + numbers), settings fit; config restored. Owner live test pending.

### 109. Item 11 revision: 3-segment cap bars (2026-12-16)
- Owner rejected white ticks (§108) with reference image: bar = top cap (100% indicator) + main body + bottom cap (1%-used indicator). Survey confirmed: top cap lights when rounded % = 100 (raw ≥ 0.995), bottom cap rounded ≥ 1% (raw ≥ 0.005), cap 3px / gap 2px fixed px, show-through gaps, caps in both layouts, colors follow fill incl. ABS yellow.
- Replaced ticks with `bar_parts()` (3 segments + 2px gaps) and `bar_caps()` (thresholds); draw = top cap, body track + proportional fill, bottom cap; unlit = `track_c`; gaps undrawn. Unit tests `bar_parts_three_segments_with_2px_gaps`, `bar_caps_match_reference_states` (+ existing bar_layout).
- Verified: clippy clean, tests 8/8, release PASS 4.19 MB; smoke screenshots: empty (0%) 3-segment look in both layouts (numbers hidden/shown); temp screenshot helper fixed for 125% display scaling (not repo code). Owner live test pending.

### 110. Item 11 tweak: cap gap 2px→1px + panel borders surveyed (2026-12-16)
- Owner asked for 1px cap gap + feasibility of outlines for graph canvas and bars. Survey answered: gap 1px keeping 3px cap; borders = dark ~50% black, 1 physical px crisp-snapped, works at 100%/125%/150% DPI; outline each bar segment; Settings toggle "Panel borders" default ON; canvas + bars only; order gap tweak now → borders next.
- Code: `BAR_CAP_GAP` 2.0→1.0, test renamed `bar_parts_three_segments_with_1px_gaps` updated (body 65px at 73px bar). Borders recorded as FEATURES item 12 (gear RPM → 13, perf → 14) + PLAN queue updated; no border code yet (next item).
- Verified: clippy clean, tests 8/8, release PASS 4.19 MB. Owner live test pending for gap look.

### 111. Fix: top cap gap rendered 2px at 125% DPI (2026-12-16)
- Owner: top cap gap doesn't look like 1px. Probe of live render (125% scaling, isolated temp copy, solid bg) measured top gap = 2 physical rows, bottom gap = 1 row: 1 logical px = 1.25 physical and bar edges sat on fractional physical offsets (6 logical = 7.5 physical), so the top gap straddled two rows.
- Fix: `bar_parts(bar_top, bar_h, ppp)` now snaps segment edges/caps/gap to physical pixel grid (cap = round(3×ppp), gap = max(1, round(1×ppp)), body = remainder). At 125%: cap 4 / gap 1 / body 100 / gap 1 / cap 4 physical px; at 100%: 3 / 1 / 80 / 1 / 3. New test `bar_parts_snap_to_physical_pixels_at_125_dpi`.
- Verified: clippy clean, tests 9/9, release PASS; live probe re-measured gaps = 1 physical row top and bottom (symmetric). Owner recheck pending.

### 112. Item 12 built: panel borders (2026-12-16)
- Config: `borders` key (default 1 = on; old configs without key load on), wired through `lib.rs` Config/load/save + `UiSettings`/save_cfg/live-reload/deferred-apply changed checks; Settings checkbox "Panel borders" in Display after "Show pedal %" (fits, verified screenshot). README features updated.
- Draw: `border_rects(r, ppp)` = 4 strips of 1 physical px, edges snapped outward to device pixel grid (floor min, ceil max, thickness = 1/ppp) so fractional edges stay crisp at 100/125/150% DPI and cover fill slivers; `draw_border()` fills them with `Color32::from_black_alpha(128)` (~50% black). Applied to trace canvas (drawn after trace/text) and to each bar segment (top cap, body, bottom cap) in both layouts; gaps stay undrawn.
- Verified: clippy clean, tests 10/10 (new `border_strips_are_one_physical_pixel_snapped`), release PASS 4.19 MB; smoke at 125% DPI isolated probe: on/off diff confirms 1-physical-row/col borders (trace over track 44→22, over pill 17→8; bar red 231→115) with gaps untouched, live reload `borders=0` works, old 9-line config saved `borders=1`. Owner live test pending.

### 113. Item 11 polish: cap 3px→4px logical, gap fixed 1 physical px (2026-12-16)
- Owner's screenshot (downscaled 0.8× thumbnail of 125% render) made gaps look uneven; native probe proved symmetric 1-physical-px gaps but showed the 1px segment border left only 1px colored fill inside a 3px cap at 100% DPI. Owner picked option 3 (cap 4–5px, keep 1px gap).
- Code: `BAR_CAP_H` 3.0→4.0; removed `BAR_CAP_GAP` const, `gap_px = 1.0` (exactly 1 physical px at every DPI, including 150% where round(1×1.5) was 2). Tests updated: `bar_parts_three_segments_with_1px_gaps` (4px cap / 63px body at 73px bar), `bar_parts_snap_to_physical_pixels_at_any_dpi` (loops 100/125/150/200%: snapped edges, cap round(4×ppp), gaps exactly 1 physical px).
- Verified: clippy clean, tests 10/10, release PASS 4.19 MB; live probe at 125% with borders on: top cap rows = border, 3px fill, border (5 physical px), gap 1 row bg, body; bottom symmetric (border, 1 row gap, border, 3px fill, border). Owner live test pending.

### 114. Item 13 built: gear RPM shift indicator (2026-12-16)
- Struct: `Vehicle` now exposes `engine_rpm` @356 (f64) + `engine_max_rpm` @532 (rF2 mEngineMaxRPM) with compile-time offset asserts; padding split (`_unused3` 24B, `_unused6a` 88B, `_unused6b` 206B), size still VEHICLE_SIZE. `Sample` gains `rpm` (finite clamp 0..40k) + `max_rpm` (sanitized telemetry max, 0 = missing); `Shared` gains `learned_peak_rpm`.
- Logic (pure, unit-tested): `sane_max_rpm` (finite, 1,000–30,000); `update_learned_peak` records RPM just before each forward-gear upshift (prev gear ≥1, gear increases, rpm > 0), max across session; `effective_max_rpm` = telemetry max else learned peak; `shift_fill` warns forward gears only at ≥95% (returns bar fill = rpm/max clamped 0..1); `gear_color` = forward white normally / RED on warning, R RED, N white, disconnected dim `-`. Reader clears learned peak on session restart and disconnect.
- Draw: forward gear normal color changed yellow→white; warning = gear RED + thin bar above gear (w = 0.06w, h = max(0.035h, 2px), centered on gear, y = cy−0.285h): dark track + RED fill left→right with RPM (full solid red at max), only drawn in warning zone; no blinking. No new settings/config keys.
- Tests: 13/13 (new `shift_indicator_threshold_and_sanity`, `learned_peak_records_rpm_before_forward_upshift`, `gear_colors_follow_shift_warning`). Clippy clean, release PASS 4.19 MB; smoke: idle render unchanged (no bar, gear dim/N white). Owner live driving test pending (cannot simulate shared memory).

### 115. v2.0 Native Win32 + Direct2D rewrite planned (2026-12-16, no code)
- Owner approved full rewrite off `eframe`/OpenGL onto native Win32 + Direct2D + DirectWrite to break the OpenGL/dual-viewport GPU (~2–3%) and RAM (~113 MB) floor for uninterrupted LMU driving.
- Created `REWRITE_PLAN.md`: targets (<1% GPU driving, <1% CPU driving, 0% idle via `GetMessageW`, ~10–25 MB RAM, <1 MB exe), full feature & config parity checklist, clean module layout (`lib.rs`, `telemetry.rs`, `bmp.rs`, `layout.rs`, `render.rs`, `settings.rs`, `tray.rs`, `main.rs`), risks/mitigations, and 4 phased milestones on branch `v2-d2d`.
- Updated `PLAN.md` and `FEATURES.md` (item 14 marked superseded; items 15–18 track Phases 1–4). `PRIORITIES.md` left untouched per its lock. `README.md` stays on v1.0.0 until v2.0 merges.
- No code written; awaiting owner go to branch `v2-d2d` and start Phase 1 (and whether to stash or commit the uncommitted Item 14 `eframe` diff first).

### 116. v2.0 Native Win32 + Direct2D rewrite built on `v2-d2d` (2026-12-16)
- Checkpointed Item 14 `eframe` diff + docs on `main` (`8e21c6a`), created branch `v2-d2d`.
- Dropped `eframe` + `raw-window-handle` + `windows-sys`; switched to minimal `windows 0.58` (Win32 + Direct2D + DirectWrite + GDI + Shell + Controls + HiDpi).
- Split cleanly into `src/lib.rs` (zero GUI deps, `[f32; 2]` pos), `src/telemetry.rs` (60 Hz spin-lock reader waking UI via `PostMessageW`), `src/bmp.rs` (added load-time box-downscale to ~2× display size + premul BGRA upload), `src/layout.rs` (pure geometry/colors), `src/render.rs` (Direct2D/DirectWrite HUD with batched ABS polylines, reused point buffers, `D2DERR_RECREATE_TARGET` recovery, hardware wheel rotation), `src/settings.rs` (native Win32 DPI-scaled Settings window, zero GPU context), `src/tray.rs` (multi-size ICO `ICONDIR` parser + tray menu), `src/main.rs` (event-driven `GetMessageW` loop, adaptive 30/15/0 fps, `WS_EX_NOACTIVATE`, `LWA_ALPHA` opacity/hide, `WS_EX_TOOLWINDOW`, `Win+D` un-minimize, 1 s config/BMP watch, single-instance).
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test --all-targets` 16/16 pass, `cargo build --release` PASS — exe **488.5 KB** (was 4.19 MB).
- Smoke (isolated temp copy, 125% DPI): native screenshots verify crisp 1-physical-px borders/gaps, wheel, text outline, and Settings logo/layout; idle Settings-open CPU **0.0156 s / 6 s** (was 1.55 s), auto-hidden **0.0000 s / 4 s** (`WS_EX_TOOLWINDOW` set), RAM **52.1–55.9 MB WS / 57.5–60.0 MB private** (was 113 MB WS / 222 MB private).
- Pending: owner live LMU driving test (CPU/GPU/RAM in Task Manager, trace smoothness, ABS yellow, RPM shift bar, custom skins, drag, `Win+D`, tray) before merging `v2-d2d` → `main`.

### 117. v2.0 driving CPU/GPU optimization (2026-12-16)
- Live monitor on `v2-d2d` during LMU driving showed 2.2–3.3% CPU / 2.2–2.6% GPU / 61.8 MB WS.
- Fixes: cached `IDWriteTextLayout` + `DrawTextLayout` (replaces 9× per-label `DrawText` layout allocs) + 4-tap diagonal outline + grayscale text AA (`src/render.rs`); precomputed 5-point smoothed trace arrays once per frame (`src/render.rs`); skipped `WS_EX_LAYERED` when visible at 100% opacity so Direct2D presents directly without DWM layered readback (`src/main.rs`, re-enabled automatically for opacity <100% or hidden); reader wakes UI at 30 Hz instead of 60 Hz (`src/telemetry.rs`).
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 16/16 pass, `cargo build --release` PASS. Ready for owner relaunch + live re-measure in LMU.

### 118. v2.0.0 Phase 4 complete: software Direct2D live-verified, cleanup, merged to `main` (2026-12-16)
- Live thread + GPU-engine profile of hardware Direct2D (`eae906e`) caught cross-GPU stall on hybrid system (dGPU `0x10c80` 1.47% → iGPU `0xe235` 0.8%, UI thread burning 1,437 ms / 3 s).
- Switched `ID2D1HwndRenderTarget` to `D2D1_RENDER_TARGET_TYPE_SOFTWARE` (`e59f1f1`). Re-measured live in LMU (PID 8832, 16 cores, 10 s): **CPU 0.05–1.07% (avg 0.51%)**, **GPU 0.69–0.85% (avg 0.77%, <1% hit)**, **RAM 35.5–36.1 MB WS / 67–68.5 MB Priv**, 18–20 threads / 287–288 handles.
- Phase 4 cleanup: deleted unused `assets/logo.rgba` (replaced by multi-size `assets/logo.ico`), bumped `Cargo.toml` to `2.0.0`, aligned `README.md`, `PLAN.md`, `FEATURES.md`, `REWRITE_PLAN.md`.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test --all-targets` 16/16 pass, `cargo build --release` PASS (~490 KB). Merged `v2-d2d` → `main` and pushed `origin/main` (no tag/release yet — awaiting explicit owner go).

### 119. v2.0.0 GitHub release published (2026-12-16)
- Owner approved release. Tagged `v2.0.0` on `7b62afb`, pushed tag, created GitHub release with `target\release\lmu-osd.exe` (492 KB) attached: https://github.com/marky0-commit/LMU-OSD/releases/tag/v2.0.0.
- Updated `README.md` / `PLAN.md` status to released.

### 120. Post-v2.0.0 feature queue planned (2026-12-16, no code)
- Owner selected 4 zero-perf-cost features: (19) `km/h` ↔ `mph` toggle, (20) filtered vs unfiltered trace toggle, (21) FFB clip dot, (22) Settings polish (Win32 dark mode + Reset position).
- Recorded in `FEATURES.md` (items 19–22) and `PLAN.md` Next queue, enforcing one-feature-at-a-time order and zero perf regression vs v2.0.0 baseline (<1% GPU, ~0.5% avg CPU, ~36 MB WS). No code written.

### 121. Steering wheel sync bugfix planned first in queue (2026-12-16, no code)
- Owner live test: full physical turn only rotates OSD wheel ~half turn.
- Root cause confirmed: (a) reads `filtered_steering` (@436) instead of raw `unfiltered_steering` (@404); (b) hardcoded `cur.steering * 2.2` rad = 252° lock-to-lock (~half of GT3 480°–540°). Fix = raw `@404` + auto per-car `mPhysicalSteeringWheelRange` (`180–1080°` sanity check) with `steer_deg` fallback (default `540°`, `180..=900°` Settings slider) when LMU reports `0.0`.
- Updated item 19 in `FEATURES.md` and `PLAN.md`. Zero perf impact. No code written.

### 122. Item 19 built: steering wheel sync fix (2026-12-16)
- `src/telemetry.rs`: exposed `unfiltered_steering` (`f64` @404) and `physical_steering_range` (`f32` @692, `mPhysicalSteeringWheelRange`) with compile-time offset asserts; switched `Sample.steering` from `filtered_steering` to raw `unfiltered_steering`; added `sane_steer_range` (`180..=1080`), `effective_steer_range`, `steering_rad`, and unit test `steering_range_auto_and_fallback_math`.
- `src/lib.rs`, `src/main.rs`, `src/settings.rs`: added `steer_deg` config key (default `540`, `180..=900`, old configs default `540`) + "Steering lock fallback" slider in Settings Display + live config reload.
- `src/render.rs`: replaced hardcoded `cur.steering * 2.2` with `steering_rad(cur.steering, effective_steer_range(cur.steer_range_deg, cfg.steer_deg))`.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 17/17 pass, `cargo build --release` PASS (494 KB); isolated smoke verified Settings fits cleanly (481×660 at 125% DPI). Owner checked: works fine.

### 123. Item 20 built: `km/h` ↔ `mph` speed unit toggle (2026-12-16)
- `src/lib.rs`, `src/main.rs`, `src/settings.rs`: added `mph` config key (`mph=0/1`, default `0`, old configs default `km/h`), "Speed in mph" checkbox in Settings Display, and live config reload.
- `src/layout.rs`, `src/render.rs`: added `display_speed(kph, mph)` (`× 0.621371` rounded + `"km/h"`/`"mph"` cached in DirectWrite layout cache) + unit test `speed_conversion_kph_and_mph`.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 18/18 pass, `cargo build --release` PASS (495 KB). Owner live test pending before item 21.

### 124. Item 21 built: filtered vs unfiltered trace toggle (2026-12-16)
- `src/telemetry.rs`: exposed `filtered_throttle` (`f64` @420) and `filtered_brake` (`f64` @428) with compile-time offset asserts; added `Sample::pedals(filtered)` + unit test `sample_pedals_selects_filtered_or_unfiltered`; wired into `telemetry_changed` and torn-read bounds check.
- `src/lib.rs`, `src/main.rs`, `src/settings.rs`, `src/render.rs`: added `filtered=0/1` config key (default `0` = raw driver pedals), "Filtered trace (TC/ABS)" checkbox in Settings Display, live reload, and switched trace + bars + `%` numbers to `pedals(cfg.filtered)`.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 19/19 pass, `cargo build --release` PASS (495.5 KB). Owner live test pending before item 22.

### 125. Item 22 built: FFB clip indicator dot (2026-12-17)
- `src/telemetry.rs`: exposed `steering_shaft_torque` (`f64` @452, compile-asserted); added `is_ffb_clipping(torque_nm)` (`|torque| >= 12.0 Nm`) + unit test `ffb_clip_detects_high_torque`; wired into `Sample.ffb_clipping` and `telemetry_changed`.
- `src/lib.rs`, `src/main.rs`, `src/settings.rs`, `src/render.rs`: added `ffb_clip=0/1` config key (default `1`, old configs default `1`), "FFB clip dot" checkbox in Settings Display, live reload, and tiny red `FillEllipse` at top-right of wheel only while clipping.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 20/20 pass, `cargo build --release` PASS (496 KB). Owner live test pending before item 23.

### 126. Item 23 built: Settings dark mode + Reset position (2026-12-17)
- `Cargo.toml`: added `Win32_Graphics_Dwm` feature to `windows 0.58`.
- `src/settings.rs`: dark titlebar (`DwmSetWindowAttribute` `DWMWA_USE_IMMERSIVE_DARK_MODE`), dark window/control brush (`rgb(32,32,32)`) + crisp light text (`WM_CTLCOLORSTATIC`/`WM_CTLCOLORBTN` + `SetWindowTheme`), clean tick-free sliders (`TBS_NOTICKS`), and **"Reset position"** button beside "Quit overlay".
- `src/main.rs`: handles `WM_SETTINGS_RESET_POS` → snaps pill to bottom-center of primary monitor work area (`SPI_GETWORKAREA`), ensures visible, saves config, repaints.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 20/20 pass, `cargo build --release` PASS (**498 KB**); isolated smoke screenshot verified dark Settings UI (481×750, no clipping) and `Reset position` moved pill to `(691, 855)`. Zero driving perf cost. Owner check pending.

### 127. Item 24 planned: pit speed limiter yellow gear + speed (2026-12-17, no code)
- Owner request: turn gear + speed yellow when pit speed limiter is active.
- Planned in `FEATURES.md` (item 24) and `PLAN.md`: expose `mSpeedLimiter` (`u8` @604, compile-asserted) from existing `Vehicle` struct; when `connected && speed_limiter`, gear + speed render `YELLOW`; wired into `telemetry_changed`. Zero perf impact, no new config/UI needed. No code written yet.

### 128. Item 24 built: pit speed limiter yellow gear + speed + unit (2026-12-17)
- `src/telemetry.rs`: exposed `speed_limiter` (`u8` @604, `mSpeedLimiter`, compile-asserted); added `Sample.speed_limiter` + wired into `telemetry_changed`.
- `src/layout.rs`, `src/render.rs`: `gear_color()` and new `speed_colors()` render gear, speed, and `km/h`/`mph` in `YELLOW` while `connected && speed_limiter` (restores normal colors when off) + unit test `speed_limiter_turns_gear_speed_unit_yellow`.
- Verified: `cargo clippy --all-targets -- -D warnings` clean, `cargo test` 21/21 pass, `cargo build --release` PASS (**498 KB**, +0 B). Owner live LMU pit-limiter toggle check pending.

### 129. Storage cleanup + v2.1.0 release (2026-12-17)
- Owner confirmed items 19–24 working live in LMU (PID 3336, 16 cores, 10 s: CPU 0.03–0.87% avg 0.35%, GPU 0.71–0.87% avg 0.78%, WS 35.3–36.2 MB, 498 KB exe).
- Backed up owner's beside-exe files (`bg.bmp`, `wheel.bmp`, `lmu-osd-config.txt`), purged stale `target/` (was 1,941.9 MB from pre-v2 `eframe` + debug builds), ran fresh `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets` (21/21 pass), `cargo build --release`, removed `target\debug` so only clean release remains, and restored owner files.
- Bumped `Cargo.toml` to `2.1.0`, updated `README.md` and `PLAN.md`, pushed `main`, tagged `v2.1.0`, and published GitHub release with `lmu-osd.exe`.

## Pending / Next
- See `PLAN.md` (current plan, supersedes this list).
- Live verification leftovers: driving perf numbers, trace smoothness in LMU.

## Rules for every future task
- Update this file after each task/change (append entry: date, done, files, build status, pending).
- Mandatory post-work report in chat: files, summary, build status, ready-to-test notes.
- Caveman ultra + ponytail full mode unless user says stop.
- Never launch LMU or simulate live session; user tests live.
