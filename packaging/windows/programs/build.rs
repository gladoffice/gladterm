#[path = "../resources.rs"]
mod resources;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut programs = vec![("gladterm-start", "GladTerm")];
    if std::env::var_os("CARGO_FEATURE_PLACEHOLDER").is_some() {
        programs.extend([
            ("gladterm", "GladTerm command line"),
            ("gladtermd", "GladTerm session service"),
            ("gladterm-adapter", "GladTerm Chat adapter"),
            ("gladterm-acp", "GladTerm ACP adapter"),
            ("gladterm-codex", "GladTerm Codex adapter"),
            ("gladterm-claude", "GladTerm Claude Code adapter"),
            ("gladterm-ui", "GladTerm"),
        ]);
    }
    resources::embed("..".as_ref(), &programs, true);
}
