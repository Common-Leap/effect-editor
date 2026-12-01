# Effect Editor

Make and edit Super Smash Bros. Ultimate effect files (`.eff`) and the particle files of other
games built on the same `nn::vfx` runtime (`.ptcl`), with a live 3D view drawn the way the game
draws them.

- **Every setting.** All 758 named settings of a part, the part's own sections (custom shader
  data, stripes, magnets, ...), each part's texture slots, and every remaining field of the format
  at every version under Other values. Effects' parts, start frames and bones.
- **Made from nothing.** New files (`.eff` or `.ptcl`), new effects and new parts from five
  presets, each drawn by a shader built from its settings. Change a compiled setting (facing,
  stretching, key counts, blending, texture inputs) and the shader is built again for it.
- **Exactly the game's picture.** The view runs the game's own compiled shaders, translated to
  WGSL, with the game's simulation, bloom and colour grading, in the same order as Visionary's
  viewport (`eff_preview::scene`).
- **Safe files.** An unedited file saves byte for byte. Edits rewrite only what they touch, and
  every written file passes the checks the game's loader relies on, or is not written.
- **Shaders in the open.** Each program with the parts that draw with it, its inputs, its Maxwell
  code, the WGSL the preview runs and the settings it was compiled for.

## Crates

| Crate | What it is |
| --- | --- |
| `eff_attrs` | Every setting of a part as a table: id, label, group, type, getter and setter, at every format version (`raw` for the fields nobody has named). |
| `eff_textures` | Texture pools to and from PNG, in each texture's own format. |
| `eff_edit` | The edit record, the export that applies it, validation, new parts and files, bare `.ptcl`. |
| `eff_shadergen` | Maxwell vertex and pixel shaders built from a part's settings. |
| `eff_preview` | The game's frame for an editor's 3D view: effects, floor, scene copy, distortion, bloom and grading. |
| `eff_ui` | The egui kit both apps are built from: theme, icons, property rows, curve editor, tree, timeline. |
| `eff_editor` | The editor: document with undo, outline, inspector, textures, shaders and the 3D view. |
| `app` | The `effect-editor` program. |

[Visionary](https://github.com/Common-Leap/Visionary) uses these crates for its effect editing
and its effect preview. The effect simulation and the shader translation are
[`eff_wgpu`](https://github.com/Common-Leap/eff_wgpu); the file format is
[`effect_library`](https://crates.io/crates/effect_library).

## Build and run

```sh
cargo run --release -p effect_editor -- path/to/ef_mario.eff
```

Rust is pinned by `rust-toolchain.toml`.

## Test

```sh
EFF_CORPUS_ROOT=/path/to/export cargo test --workspace
```

`EFF_CORPUS_ROOT` is the folder holding the game's extracted `effect/` folder. Without it the
tests that read the game's files skip and say so. The window tests (`crates/eff_editor/tests/ui.rs`)
and the preview tests render on the GPU; set `UPDATE_SNAPSHOTS=1` to write new reference
pictures after an intended change.

`EFF_SWITCH_EFFECTS` points `crates/eff_edit/tests/other_games.rs` at other games' particle
files, one folder per game holding `.ptcl` files (Breath of the Wild at vfx 20; Odyssey, 3D World
and Link's Awakening at 22; Tears of the Kingdom at 51; Wonder at 52). For every file, every part
must write back to the game's own bytes; for a spread of files, every setting must change on its
own and an edit through the export must leave every other part, texture, model and shader as it
was.

## Format versions

The reader and writer handle every vfx version `effect_library` knows: before 22, 22 (Smash
Ultimate), 36, 37 to 40, 41 to 49, 50 and 51, and 52 (four more animation channels), each with
its own layout. The format fixes for 20, 51 and 52 live on EffectLibraryRust's `newer-versions`
branch, used through `[patch.crates-io]` until it is released. A file of any of them
opens, edits, takes new effects and parts, and saves; the tests make and read back files at each
side of every layout change. Shaders are built for Smash Ultimate's version only: a new part in a
file of another version is written without one, and the build says so. The 3D view draws Smash
Ultimate's files.
