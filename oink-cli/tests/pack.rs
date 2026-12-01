//! `oink pack` turns the shipped demo into an archive that plays.

use std::path::PathBuf;
use std::process::{Command, Output};

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/high-pass")
}

fn oink(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_oink"))
        .args(args)
        .output()
        .expect("the oink binary runs")
}

#[test]
fn packs_the_demo_and_the_archive_loads() {
    let out = std::env::temp_dir().join(format!("oink-pack-test-{}.oink", std::process::id()));
    let output = oink(&[
        "pack",
        example().to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("The High Pass"), "{stdout}");

    let text = std::fs::read_to_string(&out).unwrap();
    let archive = oink_bundle::Archive::decode(&text).unwrap();
    assert_eq!(archive.title, "The High Pass");
    assert!(archive.images.contains_key("art/shrine.png"));
    assert!(archive.images.contains_key("art/keeper.png"));

    let mut engine = archive.load(Some(7)).unwrap();
    let event = engine.start().unwrap();
    assert!(matches!(event, oink_core::Event::Scene { .. }));
    std::fs::remove_file(&out).unwrap();
}
