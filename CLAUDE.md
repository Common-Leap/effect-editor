# Effect Editor: working notes

- UI work follows `.claude/skills/clean-ui/SKILL.md` (no explanatory subtitles, hover text for
  explanations, hide controls that cannot act, prove each screen with a snapshot). README, release
  notes and UI text follow the global humanizer skill.
- Tests: `EFF_CORPUS_ROOT=<folder holding effect/> cargo test --workspace`. The corpus is the
  game's 328 extracted `.eff` files; tests that need it skip without it, so a green run without
  it proves less. Run full test runs and workspace Clippy through `heavy`.
- Window tests render on the GPU headless (`crates/eff_editor/tests/ui.rs`); never open the app
  on the user's desktop to look at it.
- The effect libraries live in their own repositories under `~/Workshop/` and on GitHub
  (`Common-Leap/eff_attrs`, `eff_textures`, `eff_shadergen`, `eff_edit`, `eff_preview`), taken here
  by git tag. Each has its own CLAUDE.md. Other games' `.ptcl` tests live in `eff_edit`
  (`EFF_SWITCH_EFFECTS=~/.cache/builds/effect-editor/switch-effects`). Backups and dumps are
  read-only.
- To work on a library and the editor together, add a local `[patch."https://github.com/Common-Leap/<crate>"]`
  entry pointing at `../<crate>` in the workspace Cargo.toml, and remove it before committing.
  Release in dependency order: tag the library, move its tag in the libraries that depend on it,
  then here, then in Visionary. A build must hold one copy of each crate.
- Visionary takes `eff_ui` and `eff_editor` from a release tag of this repository and the libraries
  from their own tags. A change to a crate's public API needs Visionary to build and its suite to
  pass too.
- `eff_wgpu` (effect rendering) lives in its own repository; keep it lean and do not move editor
  concerns into it.
- Commits carry code only; the user is the sole author (no AI trailers).
