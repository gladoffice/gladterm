//! A standalone plugin. Its only direct dependency is gladterm-plugin.
use gladterm_plugin::{Block, Composer, DraftAction, Reply, Request, Screen, serve};

fn handle(request: Request) -> Result<Reply, String> {
    match request {
        Request::Draft { text, action } => {
            let text = match action.as_deref() {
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
                if let Some(at) = text.find("https://") {
                    let url = text[at..].split_whitespace().next().unwrap();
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
