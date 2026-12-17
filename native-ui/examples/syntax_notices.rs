//! Append notices from the exact syntax bundle used in the Linux release.
fn main() {
    println!("\nSyntax definitions curated by bat and bundled by two-face");
    println!("{}", two_face::acknowledgement::url());
    for license in two_face::acknowledgement::listing().for_syntaxes() {
        println!("\n{}\n\n{}", license.rel_path.display(), license.text);
    }
}
