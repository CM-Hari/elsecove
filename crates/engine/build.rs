fn main() {
    // The same as for the app itself: see docs/decisions/0002-localhost-through-the-proxy.md.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        println!("cargo:rustc-link-arg-examples=-Wl,-platform_version,macos,14.0,14.5");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
