//! A standalone Rust plugin. Depends only on serde_json and the standard library.
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn handle(event: &Value) -> Result<Value, &'static str> {
    match event["kind"].as_str() {
        Some("draft") => {
            let text = event["text"].as_str().ok_or("Expected draft text")?;
            Ok(
                json!({"text": text.strip_prefix("/upper ").map(str::to_uppercase).as_deref().unwrap_or(text)}),
            )
        }
        Some("screen") => {
            let mut blocks = Vec::new();
            for entry in event["lines"].as_array().ok_or("Expected screen lines")? {
                let text = entry.as_str().ok_or("Expected a text line")?;
                if text.is_empty() {
                    continue;
                }
                let (style, text) = match text.strip_prefix("# ") {
                    Some(title) => ("title", title),
                    None => ("body", text),
                };
                let mut block = json!({"style":style, "text":text});
                if let Some(at) = text.find("https://") {
                    let url = text[at..].split_whitespace().next().unwrap();
                    let start = text[..at].chars().count();
                    block["links"] = json!([[start, start + url.chars().count()]]);
                }
                blocks.push(block);
            }
            Ok(json!({"blocks":blocks, "readonly":false}))
        }
        _ => Err("Expected screen or draft"),
    }
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let event: Value = serde_json::from_str(&line?)?;
        let response = match handle(&event) {
            Ok(document) => json!([null, document]),
            Err(message) => json!([message, null]),
        };
        serde_json::to_writer(&mut out, &response)?;
        writeln!(out)?;
        out.flush()?;
    }
    Ok(())
}
