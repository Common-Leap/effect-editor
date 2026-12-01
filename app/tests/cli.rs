//! The program's commands without a window.

use std::process::Command;

use eff_edit::container::{self, Container};
use eff_edit::edits::{EffMod, EmitterRoster, EmitterSlot, NewEffect, NewPart};

fn program() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_effect-editor"));
    command.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    command
}

fn made() -> Vec<u8> {
    let eff = EffMod {
        created: vec![NewEffect {
            entry_name: "made".into(),
            set_name: "P_made".into(),
        }],
        rosters: vec![EmitterRoster {
            set_name: "P_made".into(),
            entry_name: "made".into(),
            set_idx: usize::MAX,
            slots: vec![EmitterSlot {
                name: "glow".into(),
                new_part: Some(NewPart::Glow),
                ..Default::default()
            }],
        }],
        ..Default::default()
    };
    eff_edit::export::rebuild_eff_bytes(&container::blank(Container::Eff), &eff, None).unwrap()
}

#[test]
fn check_reports_a_file_and_fails_on_one_that_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("made.eff");
    std::fs::write(&good, made()).unwrap();
    let bad = dir.path().join("bad.eff");
    std::fs::write(&bad, b"EFFN but nothing after").unwrap();
    let out = program().arg("--check").arg(&good).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("vfx 22, 1 effects, 1 parts, 0 textures"),
        "{text}"
    );
    let out = program()
        .arg("--check")
        .arg(&good)
        .arg(&bad)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("1 of 2 files failed"));
}

#[test]
fn render_draws_a_made_effect_to_a_picture() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("made.eff");
    std::fs::write(&file, made()).unwrap();
    let picture = dir.path().join("frame.png");
    let out = program()
        .args(["--render", file.to_str().unwrap(), "made", "12"])
        .arg(&picture)
        .args(["256", "256"])
        .output()
        .unwrap();
    if !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no GPU") {
        eprintln!("skipped: no GPU");
        return;
    }
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let image = image::open(&picture).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (256, 256));
    let bright = image.pixels().filter(|p| p[0] > 200 && p[1] > 150).count();
    assert!(bright > 100, "only {bright} bright pixels");
    let out = program()
        .args(["--render", "only-a-file"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}
