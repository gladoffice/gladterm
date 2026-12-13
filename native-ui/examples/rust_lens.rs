//! A standalone plugin. Its only direct dependency is gladterm-plugin.
use gladterm_plugin::{
    Block, Composer, DraftAction, Reply, Request, Screen, Section, SectionKind, serve,
};

fn url(line: &str) -> Option<(usize, &str)> {
    let at = line.find("https://")?;
    Some((at, line[at..].split_whitespace().next()?))
}

fn link_groups(blocks: &[Block]) -> Vec<Section> {
    let mut groups = Vec::new();
    let mut start = 0;
    for run in blocks.chunk_by(|a, b| a.links.is_empty() == b.links.is_empty()) {
        if run.len() >= 2 && !run[0].links.is_empty() {
            groups.push(Section {
                id: format!("links-{}", groups.len()),
                kind: SectionKind::Card,
                title: "Links".into(),
                start,
                count: run.len(),
                action: Some(DraftAction {
                    id: "urls".into(),
                    label: "Extract URLs".into(),
                }),
            });
        }
        start += run.len();
    }
    groups
}

fn handle(request: Request) -> Result<Reply, String> {
    match request {
        Request::Draft { text, action } => {
            let text = match action.as_deref() {
                Some("urls") => text
                    .lines()
                    .filter_map(url)
                    .map(|(_, value)| value)
                    .collect::<Vec<_>>()
                    .join("\n"),
                Some("upper") => text.to_uppercase(),
                Some("lower") => text.to_lowercase(),
                None => text
                    .strip_prefix("/upper ")
                    .map(str::to_uppercase)
                    .unwrap_or(text),
                Some(id) => return Err(format!("Unknown draft action {id}")),
            };
            Ok(Reply::Draft { text })
        }
        Request::Events { .. } => Err("Use this plugin without --events.".into()),
        Request::Screen { lines } => {
            let mut blocks = Vec::new();
            for mut text in lines {
                if text.is_empty() {
                    continue;
                }
                let style = if text.starts_with("# ") {
                    text.drain(..2);
                    "title"
                } else {
                    "body"
                };
                let mut links = vec![];
                if let Some((at, url)) = url(&text) {
                    let start = text[..at].chars().count();
                    links.push((start, start + url.chars().count()));
                }
                blocks.push(Block {
                    style: style.into(),
                    text,
                    links,
                });
            }
            Ok(Reply::Screen(Screen {
                sections: link_groups(&blocks),
                blocks,
                composer: Some(Composer {
                    label: "Text tools".into(),
                    placeholder: "Type a draft to change its case".into(),
                    rows: 3,
                    monospace: true,
                    side: true,
                }),
                actions: vec![
                    DraftAction {
                        id: "upper".into(),
                        label: "Uppercase".into(),
                    },
                    DraftAction {
                        id: "lower".into(),
                        label: "Lowercase".into(),
                    },
                ],
                ..Screen::default()
            }))
        }
    }
}

fn main() -> std::io::Result<()> {
    serve(handle)
}
