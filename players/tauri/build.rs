use std::path::Path;
use std::{env, fs};

use oink_bundle::Archive;

const DEMO: &str = "../../examples/high-pass";
const DICE: &str = "../assets/dice";

fn main() {
    println!("cargo:rerun-if-changed={DEMO}");
    println!("cargo:rerun-if-changed={DICE}");
    pack_demo();
    copy_dice();
    tauri_build::build();
}

fn pack_demo() {
    let text = Archive::pack(Path::new(DEMO))
        .and_then(|archive| archive.encode())
        .expect("the demo game packs");
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    fs::write(Path::new(&out).join("demo.oink"), text).expect("the demo game writes");
}

fn copy_dice() {
    fs::create_dir_all("ui/dice").expect("the dice folder opens");
    for entry in fs::read_dir(DICE).expect("the dice photos read") {
        let from = entry.expect("the dice photos list").path();
        let to = Path::new("ui/dice").join(from.file_name().expect("a photo has a name"));
        let bytes = fs::read(&from).expect("a dice photo reads");
        // `tauri dev` watches this folder, so an equal file must stay untouched.
        if fs::read(&to).ok().as_deref() != Some(&bytes[..]) {
            fs::write(&to, bytes).expect("a dice photo writes");
        }
    }
}
