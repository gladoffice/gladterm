//! `gladterm theme`
use super::{Answer, Order, settings::found};
use crate::{
    tabs::{Tabs, preferences::Saved},
    theme::{
        Appearance, Color, Preferences,
        exchange::{self, Format as FileFormat, Import},
        library::{BUILTINS, FOLLOW, Family, Layer, Library, Parts, fits, is_own},
    },
};
use anyhow::Result;
use gladterm_control::commands::{
    Code, Failure, Nothing,
    theme::{
        Colors, Exported, Format, InWindow, Mode, Part, Source, ThemeColors, ThemeInfo, ThemeList,
        ThemeState,
    },
};
use gpui::{AppContext, Context, Window};
use std::path::Path;

fn layer(part: Part) -> Layer {
    match part {
        Part::Interface => Layer::Ui,
        Part::Terminal => Layer::Terminal,
        Part::Editor => Layer::Editor,
    }
}

fn mode(options: &Preferences) -> Mode {
    if options.is_light() {
        Mode::Light
    } else {
        Mode::Dark
    }
}

/// No choice means every part.
fn chosen(parts: &[Part], part: Part) -> bool {
    parts.is_empty() || parts.contains(&part)
}

fn parts_of(id: &str, family: &Family) -> Vec<Part> {
    let has = |part: &Part| fits(id, family, layer(*part));
    Part::ALL.into_iter().filter(has).collect()
}

fn used_by(options: &Preferences, id: &str) -> Vec<Part> {
    let uses = |part: &Part| options.id(layer(*part)) == id;
    Part::ALL.into_iter().filter(uses).collect()
}

fn state(saved: &Saved, id: &str) -> ThemeState {
    ThemeState {
        theme: id.to_owned(),
        name: saved
            .library
            .get(id)
            .map_or(id, |family| &family.name)
            .to_owned(),
        used_by: used_by(&saved.options, id),
        mode: mode(&saved.options),
    }
}

fn find<'a>(library: &'a Library, theme: &str) -> Result<&'a (String, Family), Failure> {
    library
        .find(theme)
        .ok_or_else(|| Failure::missing(format!("No theme {theme:?}. See theme list.")))
}

/// Refuse a part without colors before anything changes.
fn require(id: &str, family: &Family, parts: &[Part]) -> Result<(), Failure> {
    let missing = |part: &&Part| !fits(id, family, layer(**part));
    match parts.iter().find(missing) {
        Some(part) => Err(Failure::usage(format!(
            "The theme {:?} has no colors for the {}.",
            family.name,
            part.name()
        ))),
        None => Ok(()),
    }
}

/// The ID of a theme that belongs to the user. Built-in themes cannot change.
pub(super) fn own(id: &str) -> Result<String, Failure> {
    if is_own(id) {
        Ok(id.to_owned())
    } else {
        Err(Failure::usage(format!("{id:?} is a built-in theme.")))
    }
}

pub(super) fn confirm(yes: bool, theme: &str) -> Result<(), Failure> {
    if yes {
        return Ok(());
    }
    Err(Failure::usage(format!(
        "Add --yes to delete {theme:?}. It cannot be restored."
    )))
}

/// Check the target of an export. Writing checks it once more.
pub(super) fn export_target(path: &Path, replace: bool) -> Result<(), Failure> {
    if replace || path.symlink_metadata().is_err() {
        return Ok(());
    }
    Err(Failure::new(
        Code::Failed,
        format!("{} exists. Add --replace to overwrite it.", path.display()),
    ))
}

/// The theme to import from a file with one or several.
pub(super) fn choose<T>(
    mut themes: Vec<T>,
    choice: Option<&str>,
    name: impl Fn(&T) -> &str,
) -> Result<T, Failure> {
    const SHOWN: usize = 20;
    let index = match choice {
        None if themes.len() == 1 => Some(0),
        None => None,
        Some(choice) => {
            let mut named = (0..themes.len()).filter(|&i| name(&themes[i]) == choice);
            match (named.next(), named.next()) {
                (Some(i), None) => Some(i),
                _ => choice
                    .parse()
                    .ok()
                    .and_then(|n: usize| n.checked_sub(1))
                    .filter(|&i| i < themes.len()),
            }
        }
    };
    if let Some(index) = index {
        return Ok(themes.swap_remove(index));
    }
    let names = themes.iter().take(SHOWN).enumerate();
    let mut list: Vec<_> = names
        .map(|(i, theme)| format!("{}  {}", i + 1, name(theme).escape_debug()))
        .collect();
    if themes.len() > SHOWN {
        list.push(format!("and {} more", themes.len() - SHOWN));
    }
    Err(Failure::usage(format!(
        "Choose a theme in this file with --theme NAME or its number:\n{}",
        list.join("\n")
    )))
}

fn list(options: &Preferences, library: &Library, part: Option<Part>) -> ThemeList {
    let mut themes: Vec<_> = BUILTINS
        .iter()
        .chain(&library.users)
        .map(|(id, family)| ThemeInfo {
            theme: id.clone(),
            name: family.name.clone(),
            source: if is_own(id) {
                Source::User
            } else {
                Source::Builtin
            },
            parts: parts_of(id, family),
            used_by: used_by(options, id),
        })
        .collect();
    for id in Part::ALL.map(|part| options.id(layer(part))) {
        if id != FOLLOW && themes.iter().all(|theme| theme.theme != id) {
            let used_by = used_by(options, id);
            themes.push(ThemeInfo {
                theme: id.to_owned(),
                name: id.strip_prefix("user:").unwrap_or(id).to_owned(),
                source: Source::Missing,
                parts: used_by.clone(),
                used_by,
            });
        }
    }
    themes.retain(|theme| part.is_none_or(|part| theme.parts.contains(&part)));
    ThemeList {
        mode: mode(options),
        interface: options.id(Layer::Ui).to_owned(),
        terminal: options.id(Layer::Terminal).to_owned(),
        editor: options.id(Layer::Editor).to_owned(),
        interface_background: options.use_scheme_background,
        themes,
    }
}

fn colors(mut parts: Parts, only: &[Part]) -> Colors {
    let has = [
        parts.ui.is_some(),
        parts.terminal.is_some(),
        parts.editor.is_some(),
    ];
    Part::ALL
        .into_iter()
        .zip(has)
        .filter(|(part, has)| *has && chosen(only, *part))
        .map(|(part, _)| {
            let names = part.colors().into_iter().enumerate();
            let colors =
                names.map(|(i, name)| (name, String::from(*layer(part).slot(&mut parts, i).1)));
            (part, colors.collect())
        })
        .collect()
}

fn select(saved: &mut Saved, theme: &str, parts: &[Part]) -> Result<ThemeState> {
    if theme == FOLLOW {
        if parts != [Part::Editor] {
            return Err(Failure::usage("Only the editor can follow. Add --for editor.").into());
        }
        saved
            .options
            .select_family(Layer::Editor, FOLLOW, &saved.library)?;
        return Ok(state(saved, FOLLOW));
    }
    let (id, family) = find(&saved.library, theme)?.clone();
    require(&id, &family, parts)?;
    let options = &mut saved.options;
    let follows = parts.is_empty() && options.id(Layer::Editor) == FOLLOW;
    for part in parts_of(&id, &family) {
        let keep = part == Part::Editor && follows && family.has(Layer::Terminal);
        if chosen(parts, part) && !keep {
            options.select_family(layer(part), &id, &saved.library)?;
        }
    }
    Ok(state(saved, &id))
}

fn set(
    saved: &mut Saved,
    part: Part,
    mode: Option<Mode>,
    name: Option<String>,
    colors: &[String],
) -> Result<ThemeState> {
    if colors.is_empty() {
        return Err(Failure::usage("Name a color, such as background=#101820.").into());
    }
    let layer = layer(part);
    let light = mode.map_or(saved.options.is_light(), |mode| mode == Mode::Light);
    for text in colors {
        let (index, color) = part.assignment(text)?;
        let color = Color::try_from(color.to_owned())
            .map_err(|e| Failure::usage(format!("{e} ({text:?})")))?;
        let paint = &mut saved.options.paint[usize::from(light)];
        *layer.slot(paint, index).1 = color;
    }
    let Saved {
        options, library, ..
    } = saved;
    match name {
        Some(name) => library.save_copy(options, layer, name)?,
        None => library.stage(options),
    }
    let id = options.id(layer).to_owned();
    Ok(state(saved, &id))
}

fn import(
    saved: &mut Saved,
    theme: Import,
    parts: &[Part],
    name: Option<String>,
) -> Result<ThemeState> {
    let only_light = theme.only_light();
    let name = name.unwrap_or_else(|| saved.library.unique(&theme.name));
    let family = Family::complete(name, theme.modes, &saved.options.paint);
    require("", &family, parts)?;
    let included = Part::ALL.map(|part| family.has(layer(part)) && chosen(parts, part));
    let id = saved
        .library
        .import(&mut saved.options, family, included, only_light)?;
    Ok(state(saved, &id))
}

/// The chosen format or the one that the file name shows.
fn format(choice: Option<Format>, file: &str) -> Result<FileFormat, Failure> {
    let all = FileFormat::colors(Some(Layer::Terminal));
    if let Some(choice) = choice {
        let id = serde_json::to_value(choice).unwrap();
        let id = id.as_str().unwrap().replace('-', "");
        return Ok(all
            .into_iter()
            .find(|format| format.name().to_lowercase().replace(' ', "") == id)
            .expect("every format has a name"));
    }
    let suffix = |format: &FileFormat| format.suffix(false);
    let fits = |format: &FileFormat| !suffix(format).is_empty() && file.ends_with(suffix(format));
    let length = |format: &FileFormat| suffix(format).len();
    let fitting: Vec<_> = all.into_iter().filter(fits).collect();
    let longest = fitting.iter().map(length).max();
    let mut best = fitting.into_iter().filter(|f| Some(length(f)) == longest);
    match (best.next(), best.next()) {
        (Some(format), None) => Ok(format),
        _ => Err(Failure::usage(
            "The file name does not tell the format. Add --format FORMAT.",
        )),
    }
}

struct Export {
    file: String,
    theme: Option<String>,
    part: Option<Part>,
    format: Option<Format>,
    mode: Option<Mode>,
    replace: bool,
}

fn export(options: &Preferences, library: &Library, order: Export) -> Result<Exported> {
    let path = Path::new(&order.file);
    let format = format(order.format, &order.file)?;
    // These formats have no place for anything else.
    let part = order
        .part
        .or(format.single_mode().then_some(Part::Terminal));
    if let Some(part) = part
        && !FileFormat::colors(Some(layer(part))).contains(&format)
    {
        return Err(Failure::usage(format!(
            "A {} file cannot hold the colors of the {}.",
            format.name(),
            part.name()
        ))
        .into());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix(format.suffix(false)).unwrap_or(&name);
    let family = match &order.theme {
        None => options.export(name.to_owned(), part.map(layer)),
        Some(theme) => {
            let (id, mut family) = find(library, theme)?.clone();
            require(&id, &family, part.as_slice())?;
            for other in Part::ALL
                .into_iter()
                .filter(|p| part.is_some_and(|o| o != *p))
            {
                family.clear(layer(other));
            }
            name.clone_into(&mut family.name);
            family
        }
    };
    if format != FileFormat::GladTerm && !family.has(Layer::Terminal) && !family.has(Layer::Editor)
    {
        return Err(Failure::usage(format!(
            "A {} file cannot hold the colors of the interface.",
            format.name()
        ))
        .into());
    }
    let light = order
        .mode
        .map_or(options.is_light(), |mode| mode == Mode::Light);
    export_target(path, order.replace)?;
    let bytes = format.export(&family, light, path)?;
    crate::theme::write(path, &bytes, order.replace)?;
    Ok(Exported { file: order.file })
}

impl Tabs {
    pub(super) fn theme_command(
        &mut self,
        request: InWindow,
        _order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List { part } => {
                let options = cx.global::<Preferences>().clone();
                Answer::background(
                    async move { Ok(list(&options, &Library::load()?, part)) },
                    cx,
                )
            }
            InWindow::Show { theme, parts, mode } => {
                let paint = cx.global::<Preferences>().paint;
                Answer::background(
                    async move {
                        let (theme, [dark, light]) = match theme {
                            None => (None, paint),
                            Some(theme) => {
                                let library = Library::load()?;
                                let (id, family) = find(&library, &theme)?;
                                require(id, family, &parts)?;
                                (Some(id.clone()), [family.dark, family.light])
                            }
                        };
                        let show = |this: Mode, paint: Parts| {
                            let wanted = mode.is_none_or(|mode| mode == this);
                            wanted.then(|| colors(paint, &parts))
                        };
                        Ok(ThemeColors {
                            theme,
                            light: show(Mode::Light, light),
                            dark: show(Mode::Dark, dark),
                        })
                    },
                    cx,
                )
            }
            InWindow::Use { theme, parts } => {
                Answer::now(self.change_saved(w, cx, |saved| select(saved, &theme, &parts))?)
            }
            InWindow::Mode { mode } => {
                self.change_saved(w, cx, |saved| {
                    saved.options.appearance = match mode {
                        Mode::Light => Appearance::Light,
                        Mode::Dark => Appearance::Dark,
                    };
                    Ok(())
                })?;
                Answer::now(Nothing)
            }
            InWindow::Set {
                part,
                mode,
                name,
                colors,
            } => Answer::now(
                self.change_saved(w, cx, |saved| set(saved, part, mode, name, &colors))?,
            ),
            InWindow::Duplicate { theme, name } => {
                Answer::now(self.change_saved(w, cx, |saved| {
                    let mut family = find(&saved.library, &theme)?.1.clone();
                    family.name = name.unwrap_or_else(|| saved.library.unique(&family.name));
                    let id = saved.library.add(family)?;
                    Ok(state(saved, &id))
                })?)
            }
            InWindow::Rename { theme, name } => Answer::now(self.change_saved(w, cx, |saved| {
                let old = own(&find(&saved.library, &theme)?.0)?;
                let id = saved.library.rename(&mut saved.options, &old, name)?;
                Ok(state(saved, &id))
            })?),
            InWindow::Delete { theme, yes } => {
                self.change_saved(w, cx, |saved| {
                    let id = own(&find(&saved.library, &theme)?.0)?;
                    confirm(yes, &theme)?;
                    saved.library.remove(&mut saved.options, &id)
                })?;
                Answer::now(Nothing)
            }
            InWindow::Reset { parts } => {
                self.change_saved(w, cx, |saved| {
                    for part in Part::ALL.into_iter().filter(|part| chosen(&parts, *part)) {
                        saved.library.reset(&mut saved.options, layer(part))?;
                    }
                    Ok(())
                })?;
                Answer::now(Nothing)
            }
            InWindow::Import {
                file,
                theme,
                parts,
                name,
            } => {
                // Foreign files can be large. Settings are read after the wait.
                let read = cx.background_spawn(async move {
                    found(&file.0)?;
                    exchange::read_colors(Path::new(&file.0)).map_err(|e| anyhow::anyhow!("{e:#}"))
                });
                let work = cx.spawn_in(w, async move |tabs, cx| {
                    let found = choose(read.await?, theme.as_deref(), |theme| &theme.name)?;
                    tabs.update_in(cx, |tabs, w, cx| {
                        tabs.change_saved(w, cx, |saved| import(saved, found, &parts, name))
                    })?
                });
                Answer::later(work, cx)
            }
            InWindow::Export {
                file,
                theme,
                part,
                format,
                mode,
                replace,
            } => {
                let options = cx.global::<Preferences>().clone();
                let order = Export {
                    file: file.0,
                    theme,
                    part,
                    format,
                    mode,
                    replace,
                };
                Answer::background(
                    async move { export(&options, &Library::load()?, order) },
                    cx,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::file_icons;

    fn saved() -> Saved {
        Saved {
            options: Preferences::default(),
            library: Library::default(),
            icons: file_icons::Library::default(),
        }
    }

    #[test]
    fn names_of_colors_fit_the_colors_of_settings() {
        for part in Part::ALL {
            assert_eq!(part.colors().len(), layer(part).len(), "{part:?}");
        }
        let github = Library::default().get("github").unwrap().dark;
        let all = colors(github, &[]);
        let terminal = github.terminal.unwrap();
        assert_eq!(
            all[&Part::Terminal]["ansi_9"],
            String::from(terminal.ansi[9])
        );
        assert_eq!(
            all[&Part::Terminal]["cursor_text"],
            String::from(terminal.cursor_text)
        );
        let editor = github.editor.unwrap();
        assert_eq!(
            all[&Part::Editor]["property"],
            String::from(editor.syntax.property)
        );
        assert_eq!(
            all[&Part::Editor]["current_line"],
            String::from(editor.current_line)
        );
        assert_eq!(colors(github, &[Part::Editor]).len(), 1);
    }

    #[test]
    fn a_theme_applies_to_its_parts_and_a_following_editor_keeps_following() {
        let mut s = saved();
        let used = select(&mut s, "github", &[]).unwrap().used_by;
        assert_eq!(used, [Part::Terminal]);
        assert_eq!(s.options.id(Layer::Editor), FOLLOW);
        assert_eq!(s.options.id(Layer::Ui), Layer::Ui.default_id());
        select(&mut s, "catppuccin", &[Part::Editor]).unwrap();
        assert_eq!(s.options.id(Layer::Editor), "catppuccin");
        select(&mut s, "github", &[]).unwrap();
        assert_eq!(s.options.id(Layer::Editor), "github");
        assert!(select(&mut s, FOLLOW, &[]).is_err());
        select(&mut s, FOLLOW, &[Part::Editor]).unwrap();
        assert_eq!(s.options.id(Layer::Editor), FOLLOW);
        assert!(select(&mut s, "github", &[Part::Interface]).is_err());
    }

    #[test]
    fn single_colors_become_the_custom_theme() {
        let mut s = saved();
        let colors = ["ansi_1=#010203".to_owned(), "cursor=#040506".to_owned()];
        let light = Some(Mode::Light);
        let new = set(&mut s, Part::Terminal, light, None, &colors).unwrap();
        assert_eq!(new.theme, "custom:terminal");
        assert_eq!(new.used_by, [Part::Terminal]);
        let family = s.library.get(&new.theme).unwrap().clone();
        let [dark, light] = [family.dark, family.light].map(|parts| parts.terminal.unwrap());
        assert_eq!(
            (light.ansi[1], light.cursor),
            (Color(0x010203), Color(0x040506))
        );
        assert_ne!(dark.ansi[1], Color(0x010203));
        // The same colors again change nothing.
        let same = set(&mut s, Part::Terminal, Some(Mode::Light), None, &colors).unwrap();
        assert_eq!((same.theme, s.library.users.len()), (new.theme.clone(), 1));
        let again = ["ansi_1=#010204".to_owned()];
        let again = set(&mut s, Part::Terminal, None, None, &again).unwrap();
        assert_eq!((again.theme, s.library.users.len()), (new.theme.clone(), 1));
        // Its editor colors are only for an editor that follows it.
        assert!(select(&mut s, &new.theme, &[Part::Editor]).is_err());
        assert_eq!(
            list(&s.options, &s.library, Some(Part::Editor))
                .themes
                .len(),
            Library::default().list(Layer::Editor).count()
        );
        let bad = ["ansi_1=red".to_owned()];
        assert!(set(&mut s, Part::Terminal, None, None, &bad).is_err());

        let id = s
            .library
            .rename(&mut s.options, &new.theme, "Mine".into())
            .unwrap();
        assert_eq!(s.options.id(Layer::Terminal), id);
        s.library.remove(&mut s.options, &id).unwrap();
        assert_eq!(s.options.id(Layer::Terminal), "gladterm");
        assert!(s.library.users.is_empty());
        assert!(own("github").is_err());
    }

    #[test]
    fn the_format_comes_from_the_option_or_an_unambiguous_file_name() {
        for (name, expected) in [
            ("/a.gladtheme.json", Some(FileFormat::GladTerm)),
            ("/a.vsix", Some(FileFormat::VsCode)),
            ("/a.json", None),
            ("/a.toml", None),
            ("/a", None),
        ] {
            assert_eq!(format(None, name).ok(), expected, "{name}");
        }
        let names = [
            Format::GladTerm,
            Format::VsCode,
            Format::Zed,
            Format::Iterm,
            Format::Ghostty,
            Format::Kitty,
            Format::Alacritty,
            Format::Wezterm,
            Format::Windows,
        ];
        let found = names.map(|name| format(Some(name), "/a").unwrap());
        assert_eq!(found.to_vec(), FileFormat::colors(Some(Layer::Terminal)));
    }

    #[test]
    fn a_file_with_several_themes_needs_a_choice() {
        let names = || vec!["A", "B", "B"];
        let pick = |choice| choose(names(), choice, |name| *name);
        assert_eq!(pick(Some("A")).unwrap(), "A");
        assert_eq!(pick(Some("3")).unwrap(), "B");
        assert!(pick(None).unwrap_err().message.contains("2  B"));
        assert!(pick(Some("B")).is_err() && pick(Some("4")).is_err());
        assert_eq!(choose(vec!["A"], None, |name| *name).unwrap(), "A");
    }
}
