#[path = "../packaging/windows/resources.rs"]
mod resources;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    resources::embed(
        "../packaging/windows".as_ref(),
        &[("gladterm-ui", "GladTerm")],
    );
}
