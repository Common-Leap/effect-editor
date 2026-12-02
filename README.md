# Effect Editor

An editor for Nintendo Switch particle effects. It opens Super Smash Bros. Ultimate's effect files
(`.eff`) and the particle files (`.ptcl`) of other games built on the same `nn::vfx` runtime, and
draws Smash Ultimate's effects in a 3D view with the game's own shaders.

Builds for Linux and Windows are on the [releases page](https://github.com/Common-Leap/effect-editor/releases).
The Linux build needs glibc 2.44 or newer. Both need a GPU with Vulkan, or Direct3D 12 on Windows.

## What it edits

Each part of an effect shows all 758 named settings, its own sections (custom shader data,
stripes, magnets and the rest), and its texture slots. Fields nobody has named yet are under Other
values. Effects list their parts, start frames and bones.

You can make new files, new effects, and new parts from five presets: basic, glow, sparks, smoke
and ring. Each new part gets a shader built from its settings. When you change a setting the
shader was compiled for, such as facing, stretching, key counts, blending or texture inputs, the
editor builds the shader again.

The Shaders tab lists each program with the parts that draw with it, its inputs, its Maxwell
code, the WGSL the 3D view runs, and the settings it was compiled for.

An unedited file saves byte for byte. Edits rewrite only what they touch, and the editor refuses
to save a file that fails the checks the game's loader relies on.

## Games and versions

| Game | vfx version |
| --- | --- |
| Breath of the Wild | 20 |
| Super Smash Bros. Ultimate | 22 |
| Super Mario Odyssey, Super Mario 3D World + Bowser's Fury, Link's Awakening | 22 |
| Tears of the Kingdom | 51 |
| Super Mario Bros. Wonder | 52 |

Files from these games open, edit, take new effects and parts, and save. Each one has been tested
file by file: every part writes back to the game's bytes, and on a sample of files every setting
changes on its own.
Shader building and the 3D view work on Smash Ultimate's files only. A new part in another game's
file is saved without a shader, and the editor tells you.

## Command line

```sh
effect-editor [FILE]
effect-editor --check FILE...
effect-editor --render FILE EFFECT FRAME OUT.png [WIDTH HEIGHT]
```

`--check` reads each file and reports what fails. `--render` draws one frame of an effect to a PNG.

## Build

```sh
cargo run --release -p effect_editor -- path/to/ef_mario.eff
```

`rust-toolchain.toml` pins the Rust version.

## Crates

The editor is built on libraries that live in their own repositories:

| Crate | Contents |
| --- | --- |
| [`eff_attrs`](https://github.com/Common-Leap/eff_attrs) | Every setting of a part as a table of ids, labels, getters and setters |
| [`eff_textures`](https://github.com/Common-Leap/eff_textures) | Effect textures to and from PNG, in each texture's own format |
| [`eff_shadergen`](https://github.com/Common-Leap/eff_shadergen) | Smash Ultimate shaders built from a part's settings |
| [`eff_edit`](https://github.com/Common-Leap/eff_edit) | Loading, edits, export and validation of effect files |
| [`eff_preview`](https://github.com/Common-Leap/eff_preview) | Smash Ultimate's frame for a 3D view: effects, floor, bloom and colour grading |
| [`eff_wgpu`](https://github.com/Common-Leap/eff_wgpu) | Effect simulation and the shader translation to WGSL |
| [`effect_library`](https://crates.io/crates/effect_library) | The file format |

This repository holds the editor itself:

| Crate | Contents |
| --- | --- |
| `eff_ui` | The egui kit: theme, icons, property rows, curve editor, tree and timeline |
| `eff_editor` | The editor: document with undo, outline, inspector, textures, shaders and the 3D view |
| `app` | The `effect-editor` program |

[Visionary](https://github.com/Common-Leap/Visionary) uses the same crates for its effect editing
and preview.

## Tests

```sh
cargo test --workspace
```

The window tests (`crates/eff_editor/tests/ui.rs`) render on the GPU without opening a window.
Set `UPDATE_SNAPSHOTS=1` to write new reference pictures after an intended change. Set
`EFF_CORPUS_ROOT` to a folder holding Smash Ultimate's extracted `effect/` folder to run the tests
that read the game's files; they skip without it.

## License

MIT. The Phosphor icon font in `crates/eff_ui/assets` has its own MIT license.
