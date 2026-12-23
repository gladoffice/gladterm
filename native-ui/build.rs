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
}
