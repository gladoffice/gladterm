#[path = "../packaging/windows/resources.rs"]
mod resources;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // GPUI links a manifest of its own. Packaging replaces it.
    resources::embed(
        "../packaging/windows".as_ref(),
        &[("gladterm-ui", "GladTerm")],
        false,
    );
    // The first thread gets one megabyte on Windows and eight on Linux.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
}
