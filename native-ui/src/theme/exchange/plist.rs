//! Property lists from iTerm2 and TextMate.
use crate::theme::Color;
use anyhow::{Result, bail};
use roxmltree::Node;

/// Parse XML. Property lists start with a document type.
pub fn parse(text: &str) -> Result<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    Ok(roxmltree::Document::parse_with_options(text, options)?)
}

pub fn root<'a>(document: &'a roxmltree::Document) -> Result<Node<'a, 'a>> {
    match document.root_element().first_element_child() {
        Some(node) if node.has_tag_name("dict") => Ok(node),
        _ => bail!("plist"),
    }
}

pub fn get<'a>(dict: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    dict.children()
        .find(|node| node.has_tag_name("key") && node.text() == Some(name))?
        .next_sibling_element()
}

pub fn text<'a>(dict: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    get(dict, name)?.text()
}

/// iTerm2 stores each channel as a number from 0 to 1.
pub fn channels(dict: Node, under: Color) -> Option<Color> {
    let number = |name: &str| text(dict, name)?.trim().parse::<f32>().ok();
    let mut rgb = 0;
    for name in ["Red Component", "Green Component", "Blue Component"] {
        rgb = rgb << 8 | (number(name)?.clamp(0., 1.) * 255.).round() as u32;
    }
    let alpha = number("Alpha Component").unwrap_or(1.).clamp(0., 1.);
    Some(under.mix(Color(rgb), (alpha * 100.).round() as u32))
}
