//! Tab names and renaming.
use super::{
    Client, Group, Panel, Tabs,
    docks::Item,
    launcher,
    layout::{Axis, Tile},
};
use crate::{
    agents::Kind,
    chat_view::{Draft, TextEdit},
    i18n::{msg, tr},
    theme::{Theme, ui_text},
    views::project::short_path,
    worker::profile::Detector,
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, SharedString,
    Window, div, prelude::*, rgb,
};
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

pub(super) struct Titles {
    pub(super) input: Entity<Draft>,
    /// The position of the tab. It follows the tab when others close.
    pub(super) rename: usize,
    _subscription: gpui::Subscription,
}

impl Titles {
    fn valid(&self, cx: &App) -> bool {
        let name = self.input.read(cx).text().trim();
        name.is_empty() || crate::worker::caption(name, 80)
    }
}

/// The tab of a session says PTY and its number, so the name has both words.
pub(crate) fn session_title(id: u64) -> String {
    msg("Session {}", &[&format!("(PTY) {id}")])
}

/// The last part of a folder. The host can run another system.
pub(super) fn last_part(path: &str) -> &str {
    let separators: &[char] = if path.starts_with('/') {
        &['/']
    } else {
        &['/', '\\']
    };
    path.rsplit(separators)
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

/// The whole folder of a session as the folder menu writes it. The home folder of
/// another computer is not known here.
pub(super) fn shown_path(path: &str, local: bool) -> String {
    static HOME: LazyLock<Option<PathBuf>> = LazyLock::new(std::env::home_dir);
    short_path(Path::new(path), HOME.as_deref().filter(|_| local))
}

/// A session outside its own tab and the rows of Sessions: its name, its number
/// and the last part of its folder, as far as they are known.
pub(crate) fn session_name(id: u64, name: Option<&str>, folder: Option<&str>) -> String {
    let title = session_title(id);
    let parts = [name, Some(title.as_str()), folder.map(last_part)];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

pub(super) enum Header<'a> {
    Terminal(&'a Client),
    Tool(&'a Item, &'a App),
}

/// The icon of a pane, kept apart from the entities that show it.
#[derive(Clone, PartialEq)]
pub(super) enum Mark {
    Tool(Item),
    Chat(Detector),
    Agent(SharedString),
    Terminal,
}

impl Mark {
    /// The logo of the agent in a session, or a terminal if it has none.
    pub(super) fn of(agent: Option<&str>, chat: Option<&Detector>) -> Self {
        match agent.filter(|name| crate::icons::has_mark(name)) {
            Some(name) => Self::Agent(name.to_owned().into()),
            None => chat.map_or(Self::Terminal, |chat| Self::Chat(chat.clone())),
        }
    }

    pub(super) fn icon(&self) -> Div {
        self.sized(match self {
            Self::Chat(_) | Self::Agent(_) => 19.,
            Self::Tool(_) | Self::Terminal => 18.,
        })
    }

    pub(super) fn sized(&self, size: f32) -> Div {
        div().flex_none().child(match self {
            Self::Tool(item) => item.icon(size),
            Self::Chat(detector) => detector.mark(size),
            Self::Agent(name) => {
                crate::icons::agent_mark(name, size).unwrap_or_else(|| crate::icon!("bot", size))
            }
            Self::Terminal => crate::icon!("terminal", size),
        })
    }
}

impl Client {
    /// The entry of the New menu that started this terminal, if it still exists.
    pub(super) fn launched_entry(&self) -> Option<&str> {
        let launched = self.launched.as_ref().map(|launch| launch.entry.as_str());
        launched.filter(|id| Kind::Tui.known(id))
    }

    /// The agent in this terminal, for its logo.
    pub(super) fn terminal_agent(&self) -> Option<String> {
        let launched = self.launched_entry().map(launcher::terminal::reader);
        launched.or_else(|| self.recognized.map(str::to_owned))
    }

    /// The name of the agent, as the user calls the entry that started it.
    pub(super) fn agent_name(&self) -> Option<String> {
        self.launched_entry()
            .and_then(|id| Kind::Tui.name(id))
            .or_else(|| Some(self.chat.as_ref()?.harness.title.clone()))
            .or_else(|| Some(launcher::terminal::title(self.recognized?)?.to_owned()))
    }

    /// The current folder, or where the session started if nobody told.
    pub(super) fn shown_folder(&self) -> Option<String> {
        let known = self.place.clone();
        known.or_else(|| self.view.folder.lock().unwrap().clone())
    }

    /// What the tooltip of its tab starts with.
    pub(super) fn place_title(&self, title: &str) -> String {
        let folder = self.shown_folder();
        let local = self.route.host().is_none();
        let folder = folder.map(|path| shown_path(&path, local));
        let name = self.named.clone().filter(|name| name != title);
        let parts = [name, Some(title.to_owned()), folder];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    pub(super) fn session_name(&self) -> String {
        let folder = self.shown_folder();
        session_name(self.view.id, self.named.as_deref(), folder.as_deref())
    }
}

impl Header<'_> {
    pub(super) fn base_title(&self) -> String {
        match self {
            Self::Tool(item, cx) => item.caption(cx),
            Self::Terminal(page) => {
                let name = page.agent_name();
                format!("{} {}", name.as_deref().unwrap_or("PTY"), page.view.id)
            }
        }
    }

    fn with_host(&self, title: String) -> String {
        if let Self::Terminal(page) = self
            && let Some(host) = page.route.host()
        {
            return format!("{title} · {}", host.target);
        }
        title
    }

    pub(super) fn default_title(&self) -> String {
        self.with_host(self.base_title())
    }

    pub(super) fn tab_title(&self, group: &Group) -> String {
        self.with_host(group.name.clone().unwrap_or_else(|| self.base_title()))
    }

    pub(super) fn mark(&self) -> Mark {
        match self {
            Self::Tool(item, _) => Mark::Tool((*item).clone()),
            Self::Terminal(page) => match (page.launched_entry(), &page.chat, page.recognized) {
                (Some(id), ..) => Mark::Agent(launcher::terminal::reader(id).into()),
                (_, Some(chat), _) => Mark::Chat(chat.harness.detector.clone()),
                (.., Some(program)) => Mark::Agent(program.into()),
                _ => Mark::Terminal,
            },
        }
    }

    pub(super) fn tab_mark(&self, group: &Group) -> Div {
        if self.mark() == Mark::Terminal
            && let Tile::Split { axis, .. } = group.tree
        {
            return div().flex_none().child(match axis {
                Axis::Across => crate::icon!("columns-2", 18.),
                Axis::Down => crate::icon!("rows-2", 18.),
            });
        }
        self.mark().icon()
    }
}

impl Tabs {
    pub(super) fn view_header<'a>(&'a self, key: u64, cx: &'a App) -> Header<'a> {
        match self.tools.get(&key) {
            Some(item) => Header::Tool(item, cx),
            None => Header::Terminal(self.pages[self.index(key)].1.read(cx)),
        }
    }

    pub(super) fn tab_title(&self, index: usize, cx: &App) -> String {
        let group = &self.groups[index];
        self.view_header(group.selected, cx).tab_title(group)
    }

    pub(super) fn open_titles(&mut self, rename: usize, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let placeholder = self
                .view_header(self.groups[rename].selected, cx)
                .base_title();
            let mut field = Draft::field(tr("Tab"), placeholder, cx);
            if let Some(name) = &self.groups[rename].name {
                field.set_text(name.clone(), cx);
                field.edit(TextEdit::SelectAll, w, cx);
            }
            field
        });
        let focus = input.read(cx).focus.clone();
        let subscription = cx.observe(&input, |_, _, cx| cx.notify());
        self.present(
            Panel::Titles(Titles {
                input,
                rename,
                _subscription: subscription,
            }),
            w,
            cx,
        );
        w.focus(&focus, cx);
    }

    fn save_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Titles(panel)) = &self.panel else {
            return;
        };
        let i = panel.rename;
        if panel.input.read(cx).composing() || !panel.valid(cx) {
            return;
        }
        let text = panel.input.read(cx).text().trim();
        self.groups[i].name = (!text.is_empty()).then(|| text.to_owned());
        self.report_tab("tab.renamed", i, cx);
        self.dismiss_panel(w, cx);
    }

    pub(super) fn title_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Titles(panel)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || panel.input.read(cx).composing() || event.prefer_character_input
        {
            return;
        }
        let key = &event.keystroke;
        if key.key == "enter" {
            cx.stop_propagation();
            if event.is_held || key.modifiers != Modifiers::default() {
                return;
            }
            self.save_name(w, cx);
        } else if key.key == "escape" && key.modifiers == Modifiers::default() {
            self.dismiss_panel(w, cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn render_titles(&self, panel: &Titles, card: Div, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let header = div().flex().gap_3().items_center();
        let title = div()
            .flex_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(ui_text(cx));
        let hint = || div().text_size(ui_text(cx)).text_color(rgb(ui.muted));
        let i = panel.rename;
        let button = |label| {
            super::picker::button(ui, label)
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        let valid = panel.valid(cx);
        card.child(
            header
                .child(title.child(tr("Rename tab")))
                .child(hint().child(self.view_header(self.groups[i].selected, cx).base_title()))
                .child(Self::panel_close(cx)),
        )
        .child(panel.input.clone())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    hint()
                        .flex_1()
                        .when(!valid, |s| s.text_color(rgb(ui.warning)))
                        .child(tr(if valid {
                            "Leave blank to restore the default name."
                        } else {
                            "Use one line of up to 80 characters."
                        })),
                )
                .child(
                    button("Cancel")
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.dismiss_panel(w, cx))),
                )
                .child(
                    button("Save")
                        .when(!valid, |s| crate::button::disabled(s).opacity(0.5))
                        .when(valid, |s| {
                            s.bg(rgb(ui.accent))
                                .text_color(rgb(ui.on_accent))
                                .hover(|s| s.bg(rgb(ui.accent_hover)))
                                .on_click(cx.listener(|tabs, _, w, cx| tabs.save_name(w, cx)))
                        }),
                ),
        )
    }
}

#[test]
fn a_session_has_one_name_everywhere() {
    assert_eq!(session_title(129), "Session (PTY) 129");
    let folder = Some("/home/sam/work/shop/");
    assert_eq!(
        session_name(3, Some("dev server"), folder),
        "dev server · Session (PTY) 3 · shop"
    );
    assert_eq!(session_name(3, None, None), "Session (PTY) 3");
}

#[test]
fn a_name_ends_with_the_last_folder_of_any_host() {
    for (path, name) in [
        ("/home/sam/imezh", "imezh"),
        ("/home/sam/项目/", "项目"),
        ("/", "/"),
        (r"/srv/a\b", r"a\b"),
        (r"C:\Users\sam\web", "web"),
        (r"C:\", "C:"),
    ] {
        assert_eq!(last_part(path), name);
    }
}

#[test]
fn only_a_path_of_this_computer_starts_at_the_home_folder() {
    let home = std::env::home_dir().unwrap();
    let path = home.join("shop").display().to_string();
    assert!(shown_path(&path, true).starts_with('~'));
    assert_eq!(shown_path(&path, false), path);
}
