//! Local ACP overrides. Looking up an entry never starts its executable.
use crate::i18n::{msg, tr};
use anyhow::{Context, Result, ensure};
use gpui::{Image, ImageFormat};
use resvg::usvg;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    sync::{Arc, LazyLock, RwLock},
};

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub svg: String,
    #[serde(skip)]
    pub icon: Option<Arc<Image>>,
}

impl Agent {
    pub fn hint(&self) -> String {
        let command = shlex::try_join(
            std::iter::once(self.program.as_str()).chain(self.args.iter().map(String::as_str)),
        )
        .unwrap_or_default();
        format!("{} · ACP    {command}", self.name)
    }

    pub fn validate(&mut self) -> Result<()> {
        ensure!(
            crate::worker::profile::acp_name(&format!("acp:{}", self.id)).is_some()
                && !matches!(self.id.as_str(), "codex" | "claude"),
            "ID · a–z 0–9 . _ -"
        );
        ensure!(
            !self.name.trim().is_empty() && !self.name.contains(char::is_control),
            "{}",
            tr("Name")
        );
        ensure!(
            !self.program.is_empty()
                && !self.program.contains(char::is_control)
                && (Path::new(&self.program).is_absolute()
                    || crate::plugin_paths::valid_name(&self.program))
                && self.args.iter().all(|arg| !arg.contains('\0')),
            "{}",
            tr("Choose an executable program.")
        );
        self.icon = logo(&self.svg)?;
        Ok(())
    }
}

pub fn logo(source: &str) -> Result<Option<Arc<Image>>> {
    if source.trim().is_empty() {
        return Ok(None);
    }
    ensure!(source.len() <= 256 * 1024, "SVG ≤ 256 KiB");
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    let invalid =
        |e: &dyn std::fmt::Display| anyhow::anyhow!(msg("Cannot preview {}. {}", &[&"SVG", e]));
    let xml = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(source, xml).map_err(|e| invalid(&e))?;
    ensure!(
        crate::svg::ICON.holds(&document),
        "{}",
        tr("Image too large. Open a smaller image or inspect the source.")
    );
    let tree = usvg::Tree::from_xmltree(&document, &opts).map_err(|e| invalid(&e))?;
    let size = tree.size();
    let scale = 96. / size.width().max(size.height());
    let transform = usvg::Transform::from_scale(scale, scale).post_translate(
        (96. - size.width() * scale) * 0.5,
        (96. - size.height() * scale) * 0.5,
    );
    let pixmap = crate::svg::draw(&tree, transform, (96, 96))
        .with_context(|| tr("Image too large. Open a smaller image or inspect the source."))?;
    ensure!(
        pixmap.pixels().iter().any(|p| p.alpha() > 0),
        "{}",
        msg("Cannot preview {}. {}", &[&"SVG", &tr("Image")])
    );
    Ok(Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        pixmap.encode_png()?,
    ))))
}

fn load() -> Result<Vec<Agent>> {
    let path = crate::plugin_paths::config_dir()?.join("acp.json");
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    parse(&fs::read(path)?)
}

fn parse(data: &[u8]) -> Result<Vec<Agent>> {
    let mut entries: Vec<Agent> = serde_json::from_slice(data)?;
    let mut ids = std::collections::HashSet::new();
    for a in &mut entries {
        a.validate()?;
        ensure!(
            ids.insert(a.id.clone()),
            "{} · {}",
            a.id,
            tr("That name is taken. Choose a different name.")
        );
    }
    Ok(entries)
}

static SAVED: LazyLock<RwLock<Result<Vec<Agent>>>> = LazyLock::new(|| RwLock::new(load()));

/// Why saved agents are missing. Try again in case the file has been repaired.
pub fn error() -> Option<String> {
    let mut saved = SAVED.write().unwrap();
    if saved.is_err() {
        *saved = load();
    }
    saved.as_ref().err().map(|e| format!("acp.json · {e:#}"))
}

/// Read acp.json again. The agents in use stay if it is missing or unusable.
pub fn reload() -> Result<()> {
    if crate::plugin_paths::config_dir()?
        .join("acp.json")
        .try_exists()?
    {
        let new = load().map_err(|e| anyhow::anyhow!("acp.json · {e:#}"))?;
        *SAVED.write().unwrap() = Ok(new);
    }
    Ok(())
}

pub fn custom() -> Vec<Agent> {
    SAVED.read().unwrap().as_ref().cloned().unwrap_or_default()
}

pub fn get(id: &str) -> Option<Agent> {
    SAVED
        .read()
        .unwrap()
        .as_ref()
        .ok()?
        .iter()
        .find(|a| a.id == id)
        .cloned()
}

/// The position and name of a saved agent.
pub fn place(id: &str) -> Option<(usize, String)> {
    let saved = SAVED.read().unwrap();
    let agents = saved.as_ref().ok()?;
    let at = agents.iter().position(|a| a.id == id)?;
    Some((at, agents[at].name.clone()))
}

pub fn update(id: &str, entry: Option<Agent>) -> Result<()> {
    let mut entries = load()?;
    entries.retain(|a| a.id != id);
    if let Some(a) = entry {
        entries.push(a);
    }
    save(entries)
}

pub fn save_source(text: &str) -> Result<()> {
    save(parse(text.as_bytes())?)
}

fn save(entries: Vec<Agent>) -> Result<()> {
    let path = crate::plugin_paths::config_dir()?.join("acp.json");
    crate::theme::write(&path, &serde_json::to_vec_pretty(&entries)?, true)?;
    *SAVED.write().unwrap() = Ok(entries);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unknown_keys_instead_of_dropping_them_on_the_next_save() {
        let entry = r#"{"id":"test-cli","name":"Test","program":"test-cli","args":[]}"#;
        assert!(parse(format!("[{entry}]").as_bytes()).is_ok());
        let newer = entry.replace("\"args\"", "\"env\":{},\"args\"");
        let error = parse(format!("[{newer}]").as_bytes()).err().unwrap();
        assert!(error.to_string().contains("env"), "{error}");
    }

    #[test]
    fn rasterize_a_user_logo_without_opening_external_resources() {
        let icon=logo(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 12"><rect width="32" height="12" fill="red"/></svg>"#).unwrap();
        assert!(icon.is_some());
        assert!(logo("<svg").is_err());
        assert!(logo(r#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><image href="file:///unavailable" width="12" height="12"/></svg>"#).is_err());
        assert!(logo(" ").unwrap().is_none());
    }
}
