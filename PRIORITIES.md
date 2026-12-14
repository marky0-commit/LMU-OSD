# PRIORITIES — DO NOT EDIT

Locked principles for this app. Do not modify this file without explicit
instruction from the owner (Mark Harvey Dolera). Future work must obey it.

## Performance (non-negotiable)

- CPU: idle <1% (Task Manager), driving low single-digit %. GPU: idle ~0%,
  driving ≤ ~3%. RAM ~50 MB. Exe < 5 MB (release, `lto` + `codegen-units=1` + `strip`).
- Repaint only on new telemetry (`elapsed` change). Driving cap 30 fps;
  idle heartbeat only. No busy loops — bounded spin-lock only.
- Reader thread polls shared memory at 60 Hz into a 300-sample ring buffer.
  No per-frame allocations beyond the snapshot copy.
- Feathering off; trace drawn per-sample but stepped only if perf regresses.

## Simplicity / bloat rules

- No WebView. No heavy dependencies. Stdlib / platform features first.
- Single-purpose overlay + one settings exe. No features nobody asked for.
- Deletion beats addition. No abstraction/config/option without a user.

## Reliability rules

- Never crash if LMU is absent, in menu, or closing. Graceful hidden/waiting states.
- Window must reappear immediately when session starts; hide must leave nothing behind.
- Single instance only — newest launch wins, old instances killed.
- Portable config beside the exes (`lmu-overlay-config.txt`); exes stay in same folder.
- Borderless/windowed LMU assumed (exclusive fullscreen may hide overlay).

## Process rules

- **One feature at a time (owner rule, strict):** build, polish, verify, and
  owner-test ONE feature completely before starting the next. Never work on
  multiple features in the same change or batch. If the owner or the assistant
  tries to break this rule, the assistant must scold/call it out immediately
  and stop until exactly one feature is queued.
- Verify every change: `cargo clippy` clean, `cargo build --release`, smoke-launch both exes.
- Append outcome to `TASKS.md` after every task; keep `PLAN.md` current.
- Never launch LMU or simulate a session — owner tests live.
- No GitHub release/tag until owner explicitly says go. Private repo until then.
