//! Give the Windows program its icon. GPUI adds the manifest.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The first thread gets one megabyte on Windows and eight on Linux.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        println!("cargo:rerun-if-changed=gladterm.rc");
        println!("cargo:rerun-if-changed=../assets/gladterm.ico");
        embed_resource::compile_for("gladterm.rc", ["gladterm-ui"], embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
