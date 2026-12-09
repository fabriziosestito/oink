//! Links the citro2d stack and compiles the C helpers. Runs on the host:
//! DEVKITPRO and DEVKITARM point at the devkitPro installation (local, or
//! /opt/devkitpro inside the oink-3ds container).

fn main() {
    let dkp = match std::env::var("DEVKITPRO") {
        Ok(dkp) => dkp,
        Err(_) => panic!(
            "DEVKITPRO is not set: the oink-3ds build needs devkitPro \
             (locally, or inside the container with make 3ds PODMAN=1)"
        ),
    };
    let dka = std::env::var("DEVKITARM")
        .expect("DEVKITARM is not set: the oink-3ds build needs devkitARM");

    // The runtime PNG decoder (lodepng) and the texture helpers, compiled
    // with the devkitARM cross compiler and the libctru ABI flags, the same
    // set ctru-sys uses.
    let mut build = cc::Build::new();
    build
        .file("c/lodepng.c")
        .file("c/images.c")
        .include("c")
        .include(format!("{dkp}/libctru/include"))
        .define("ARM11", None)
        .define("__3DS__", None)
        .flag("-march=armv6k")
        .flag("-mtune=mpcore")
        .flag("-mfloat-abi=hard")
        .flag("-mfpu=vfp")
        .flag("-mtp=soft")
        .compiler(format!("{dka}/bin/arm-none-eabi-gcc"))
        .archiver(format!("{dka}/bin/arm-none-eabi-ar"))
        .flag("-O2")
        .flag("-w")
        .compile("oink3ds_c");

    // Static link order: citro2d first, then the citro3d it depends on.
    println!("cargo:rustc-link-search=native={dkp}/libcitro2d/lib");
    println!("cargo:rustc-link-search=native={dkp}/libcitro3d/lib");
    println!("cargo:rustc-link-lib=citro2d");
    println!("cargo:rustc-link-lib=citro3d");
}
