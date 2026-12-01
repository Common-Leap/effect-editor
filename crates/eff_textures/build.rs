fn main() {
    // `image_dds`'s encoder is `intel_tex_2`, which links prebuilt ISPC/C++ objects. Those
    // objects reference the C++ personality routine, so anything linking this crate needs the
    // C++ runtime.
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => println!("cargo:rustc-link-lib=dylib=stdc++"),
        Ok("macos") => println!("cargo:rustc-link-lib=dylib=c++"),
        _ => {}
    }
}
