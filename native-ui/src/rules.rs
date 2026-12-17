//! Optional, ordered decorations on the projected document. Rules have no
//! callback, no draft input and no way to name a PTY operation.
use unicode_segmentation::UnicodeSegmentation;

pub fn valid_style(style: &str) -> bool {
    matches!(
        style,
        "body" | "markdown" | "title" | "label" | "accent" | "code" | "added" | "removed"
    )
}

pub fn boundaries(text: &str) -> Vec<(usize, usize)> {
    let mut edges = vec![(0, 0)];
    let mut pos = 0;
    for (i, cluster) in text.grapheme_indices(true) {
        pos += cluster.chars().count();
        edges.push((i + cluster.len(), pos));
    }
    edges
}
