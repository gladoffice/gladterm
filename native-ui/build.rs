//! Give the Windows program its icon. GPUI adds the manifest.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        println!("cargo:rerun-if-changed=gladterm.rc");
        println!("cargo:rerun-if-changed=../assets/gladterm.ico");
        embed_resource::compile_for("gladterm.rc", ["gladterm-ui"], embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
