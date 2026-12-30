//! The HTML that GitHub shows in a README, mapped to the same rows as Markdown.
use super::{
    Align, Atom, Builder, DEPTH, Inline, Kind, Leaf, Length, Picture, Sources, Table, Token, Undo,
    clean, html,
};
use std::sync::Arc;

/// The longest description of a picture in bytes.
const LABEL: usize = 1024;

/// Elements whose own appearance does not matter. Their text still shows.
const PLAIN: &[&str] = &[
    "abbr", "audio", "bdi", "bdo", "body", "button", "canvas", "caption", "clippath", "col",
    "colgroup", "data", "defs", "embed", "font", "form", "g", "head", "html", "iframe", "input",
    "label", "link", "meta", "noscript", "object", "option", "path", "rect", "rp", "rt", "ruby",
    "select", "small", "source", "span", "svg", "tbody", "textarea", "tfoot", "thead", "time",
    "title", "track", "video", "wbr",
];

impl Builder<'_> {
    pub(super) fn html(&mut self, source: &str, lines: &[(usize, usize)]) {
        for token in html::tokens(source) {
            if !(self.wanted)() {
                return;
            }
            let (Token::Open { source: part, .. }
            | Token::Close { source: part, .. }
            | Token::Text(part)) = &token;
            let offset = part.as_ptr().addr() - source.as_ptr().addr();
            let (start, at) = lines[lines.partition_point(|line| line.0 <= offset) - 1];
            self.at = at + offset - start;
            match token {
                Token::Text(text) => self.html_text(text),
                Token::Close { name, source } => {
                    if let Some(at) = self.elements.iter().rposition(|e| e.name == name) {
                        self.close_elements(at);
                    } else if !known(&name) {
                        self.push(&clean(source), self.style);
                    }
                }
                Token::Open {
                    name,
                    attributes,
                    source,
                } => self.element(&name, attributes, source),
            }
        }
    }

    fn html_text(&mut self, text: &str) {
        let text = clean(&html::decode(text));
        if let Some((_, code)) = &mut self.code {
            return code.push_str(&text);
        }
        // Collapse white space, but keep the no-break space.
        let mut words = String::with_capacity(text.len());
        let mut space = self.inline.text.is_empty() || self.inline.text.ends_with([' ', '\n']);
        for c in text.chars() {
            let blank = matches!(c, ' ' | '\n' | '\t');
            if !blank || !space {
                words.push(if blank { ' ' } else { c });
            }
            space = blank;
        }
        self.text(&words);
    }

    fn element(&mut self, name: &str, attributes: &str, source: &str) {
        let attribute = |wanted| html::attribute(attributes, wanted);
        if let Some(id) = attribute("id").or_else(|| attribute("name").filter(|_| name == "a")) {
            self.pending_anchors.push(id.into_owned());
        }
        let align = attribute("align").and_then(|align| {
            Some(match align.to_ascii_lowercase().as_str() {
                "left" => Align::Left,
                "center" | "middle" => Align::Center,
                "right" => Align::Right,
                _ => return None,
            })
        });
        let old = self.style;
        let style = &mut self.style;
        let mut styled = true;
        match name {
            "b" | "strong" => style.bold = true,
            "i" | "em" | "cite" | "var" | "dfn" => style.italic = true,
            "s" | "del" | "strike" => style.strike = true,
            "u" | "ins" => style.underline = true,
            "mark" => style.mark = true,
            "code" | "tt" | "samp" => style.code = true,
            "kbd" => style.key = true,
            "sub" => style.shift = -1,
            "sup" => style.shift = 1,
            _ => styled = false,
        }
        if styled {
            return self.open(name, Undo::Style(old));
        }
        match name {
            "br" => self.push("\n", self.style),
            "hr" => {
                self.flush();
                self.row(Kind::Rule, 1.5, 1.5);
            }
            "a" => {
                if let Some(target) = attribute("href") {
                    self.link(target.into_owned());
                    self.elements.last_mut().unwrap().name = name.to_owned();
                }
            }
            "img" => {
                let address = attribute("src").unwrap_or_default().into_owned();
                let alt = clean(&attribute("alt").unwrap_or_default());
                let sources = self.picture.take().unwrap_or_default();
                let dark = sources
                    .dark
                    .or_else(|| sources.light.as_ref().map(|_| address.clone()));
                self.show_picture(sources.light.unwrap_or(address), dark, alt, attributes);
            }
            "picture" => {
                self.picture = Some(Sources::default());
                self.open(name, Undo::Picture);
            }
            "source" => {
                let address = attribute("srcset").and_then(|set| {
                    let first = set.split(',').next()?.split_whitespace().next()?;
                    Some(first.to_owned())
                });
                let media = attribute("media").unwrap_or_default().replace(' ', "");
                if let Some(sources) = &mut self.picture {
                    if media.contains("prefers-color-scheme:dark") {
                        sources.dark = address;
                    } else if media.contains("prefers-color-scheme:light") {
                        sources.light = address;
                    }
                }
            }
            "p" | "div" | "center" | "section" | "article" | "header" | "footer" | "figure"
            | "figcaption" | "nav" | "main" | "address" | "aside" | "dl" | "dt" | "dd" => {
                self.block(name, align, Leaf::Paragraph);
                if name == "center" {
                    self.align = Some(Align::Center);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.block(name, align, Leaf::Heading(name.as_bytes()[1] - b'0'));
            }
            "pre" => {
                self.flush();
                let language = attribute("lang").unwrap_or_default().into_owned();
                self.code = Some((language, String::new()));
                self.open(name, Undo::Code);
            }
            "blockquote" => {
                self.flush();
                self.quote(None);
                self.open(name, Undo::Frame);
            }
            "ul" | "ol" => {
                self.flush();
                let start = attribute("start").and_then(|n| n.parse().ok());
                self.list((name == "ol").then_some(start.unwrap_or(1)));
                self.open(name, Undo::List);
            }
            "li" if self.table.is_none() => {
                // The end tag is optional.
                let list = self.elements.iter().rposition(|e| e.name != "li");
                self.close_elements(list.map_or(0, |at| at + 1));
                self.flush();
                self.item();
                self.open(name, Undo::Item);
            }
            "li" => {
                self.cell_item();
            }
            "details" => {
                self.flush();
                if self.details.len() == DEPTH {
                    return self.open(name, Undo::Style(old));
                }
                let id = self.document.details.len();
                self.document.details.push(attribute("open").is_some());
                self.details.push(id);
                self.open(name, Undo::Details);
            }
            "summary" if !self.details.is_empty() => {
                let details = self.elements.iter().rev().find(|e| e.name == "details");
                let shown = details.is_some_and(|e| matches!(e.undo, Undo::Details));
                let leaf = if shown {
                    Leaf::Summary
                } else {
                    Leaf::Paragraph
                };
                self.block(name, None, leaf);
            }
            "table" if self.table.is_some() => {
                self.separate();
                self.inner += 1;
                self.open(name, Undo::Inner);
            }
            "tr" if self.inner > 0 => self.separate(),
            "td" | "th" if self.inner > 0 => {
                self.space();
                self.style.bold |= name == "th";
                self.open(name, Undo::Style(old));
            }
            "table" => {
                self.flush();
                self.table = Some(Table {
                    align: Vec::new(),
                    rows: Vec::new(),
                    header: false,
                    decisive: Vec::new(),
                    hash: 0,
                });
                self.open(name, Undo::Table);
            }
            "tr" => {
                self.close_cells();
                self.end_table_row();
            }
            "td" | "th" if self.table.is_some() => {
                self.close_cells();
                self.inline = Inline::default();
                let table = self.table.as_mut().unwrap();
                if name == "th" {
                    // A header can also stand at the start of each row.
                    table.header |= table.rows.is_empty();
                    self.style.bold = true;
                }
                self.open(name, Undo::Cell(old, align));
            }
            _ if PLAIN.contains(&name) => {}
            // Text such as Vec<String> is not HTML at all.
            _ => {
                self.push(&clean(source), self.style);
            }
        }
    }

    fn block(&mut self, name: &str, align: Option<Align>, leaf: Leaf) {
        self.flush();
        self.open(name, Undo::Block(self.align, self.leaf));
        self.align = align.or(self.align);
        if self.table.is_none() {
            self.leaf = leaf;
        }
    }

    /// The end tags of cells and rows are optional.
    fn close_cells(&mut self) {
        if let Some(at) = self
            .elements
            .iter()
            .rposition(|e| matches!(e.undo, Undo::Cell(..)))
        {
            self.close_elements(at);
        }
    }

    pub(super) fn show_picture(
        &mut self,
        light: String,
        dark: Option<String>,
        alt: String,
        attributes: &str,
    ) {
        let remote = |address: &String| {
            address.contains("://") || address.starts_with("//") || address.starts_with("data:")
        };
        if light.is_empty() {
            return self.text(&alt);
        }
        let alt = alt[..alt.floor_char_boundary(LABEL)].to_owned();
        if !remote(&light) && !dark.as_ref().is_some_and(remote) {
            let length = |name| Length::parse(&html::attribute(attributes, name)?);
            let picture = Picture {
                path: light,
                dark,
                alt,
                width: length("width"),
                height: length("height"),
            };
            return self.atom(Atom::Picture(Arc::new(picture)));
        }
        // Never request it. Lead to the address or the link around the image.
        let depth = self.elements.len();
        let label = if alt.trim().is_empty() {
            let name = light.split(['?', '#']).next().unwrap_or("");
            let name = name.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            if light.starts_with("data:") {
                String::new()
            } else {
                clean(name)
            }
        } else {
            alt
        };
        if self.link.is_none() && !light.starts_with("data:") {
            self.link(light);
        }
        self.atom(Atom::Remote);
        // Keep the symbol on the same line as its label.
        self.push("\u{a0}", self.style);
        self.push(label.trim(), self.style);
        self.close_elements(depth);
    }
}

fn known(name: &str) -> bool {
    PLAIN.contains(&name)
        || matches!(
            name,
            "a" | "p"
                | "br"
                | "hr"
                | "img"
                | "li"
                | "tr"
                | "td"
                | "th"
                | "ul"
                | "ol"
                | "pre"
                | "div"
                | "table"
                | "summary"
                | "details"
                | "picture"
                | "center"
                | "code"
        )
}
