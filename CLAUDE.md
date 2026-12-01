# Effect Editor: working notes

- UI work follows `.claude/skills/clean-ui/SKILL.md` (no explanatory subtitles, hover text for
  explanations, hide controls that cannot act, prove each screen with a snapshot).
- Tests: `EFF_CORPUS_ROOT=<folder holding effect/> cargo test --workspace`. The corpus is the
  game's 328 extracted `.eff` files; tests that need it skip without it, so a green run without
  it proves less. Run full test runs and workspace Clippy through `heavy`.
- Window tests render on the GPU headless (`crates/eff_editor/tests/ui.rs`); never open the app
  on the user's desktop to look at it.
- The crates are shared with Visionary (`~/Workshop/Visionary`, branch `effect-libraries`, path
  dependencies on this checkout). A change to a crate's public API needs Visionary to build and its
  suite to pass too.
- `eff_wgpu` (effect rendering) lives in its own repository; keep it lean and do not move editor
  concerns into it.
- Commits carry code only; the user is the sole author (no AI trailers).
