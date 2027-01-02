//! The title bar icon for a newer release and what it opens.
use super::{
    Tabs,
    toolbar::{Content, tip},
};
use crate::speech::Spoken;
use crate::{
    button::button,
    context_menu::popup,
    fonts::Face,
    i18n::{msg, tr},
    platform::install::Install,
    theme::{Theme, ui_text, ui_width},
    update::{self, Release, Updates},
};
use gpui::{
    ClipboardItem, Context, Div, FontWeight, KeyDownEvent, MouseButton, Role, ScrollHandle,
    SharedString, Stateful, Window, div, prelude::*, px, relative, rgb,
};

const INSTRUCTIONS: &str = "https://gladterm.com/docs/#update-or-uninstall";

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Copy,
    Page,
    Instructions,
    Dismiss,
}

pub(super) struct Details {
    release: Release,
    steps: String,
    command: Option<String>,
    copied: bool,
    cursor: Option<Choice>,
    scroll: ScrollHandle,
}

impl Details {
    fn new(release: Release) -> Self {
        let (steps, command) = instructions(Install::get(), &release.version.to_string());
        Self {
            release,
            steps,
            command,
            copied: false,
            cursor: None,
            scroll: ScrollHandle::new(),
        }
    }

    fn step(&mut self, back: bool) {
        let mut order = vec![Choice::Page, Choice::Instructions, Choice::Dismiss];
        if self.command.is_some() {
            order.insert(0, Choice::Copy);
        }
        if back {
            order.reverse();
        }
        let next = order
            .iter()
            .position(|&choice| Some(choice) == self.cursor)
            .map_or(0, |i| (i + 1) % order.len());
        self.cursor = Some(order[next]);
    }

    fn scroll_by(&self, lines: f32) {
        let mut offset = self.scroll.offset();
        offset.y = (offset.y - px(22. * lines)).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(offset);
    }
}

/// How to update this kind of installation, and a command that does it.
pub(super) fn instructions(install: Install, version: &str) -> (String, Option<String>) {
    let arch = std::env::consts::ARCH;
    let package = |kind: &str, command: String| {
        let text = msg(
            "Download the {} package from the release page, then run this command in the same folder.",
            &[&kind],
        );
        (text, Some(command))
    };
    let run = |command: &str| {
        (
            tr("Run this command in a terminal.").to_owned(),
            Some(command.to_owned()),
        )
    };
    match install {
        Install::Script => run("curl -fsSL https://gladterm.com/install.sh | sh"),
        Install::Nix => (
            tr("If GladTerm is in your Nix profile, run this command in a terminal. If you start it with nix run, add --refresh once.")
                .into(),
            Some("nix profile upgrade gladterm".into()),
        ),
        Install::Deb => {
            let arch = match arch {
                "x86_64" => "amd64",
                "aarch64" => "arm64",
                other => other,
            };
            package(
                ".deb",
                format!("sudo apt install ./gladterm-{version}-linux-{arch}.deb"),
            )
        }
        Install::Rpm => package(
            ".rpm",
            format!("sudo dnf install ./gladterm-{version}-linux-{arch}.rpm"),
        ),
        // GitHub signs where a package comes from. The package has no signature,
        // and zypper would stop there.
        Install::Zypper => package(
            ".rpm",
            format!("sudo zypper install --allow-unsigned-rpm ./gladterm-{version}-linux-{arch}.rpm"),
        ),
        // pacman does not allow a hyphen in a version.
        Install::Arch => package(
            ".pkg.tar.zst",
            format!(
                "sudo pacman -U ./gladterm-{}-1-{arch}.pkg.tar.zst",
                version.replacen('-', "", 1)
            ),
        ),
        Install::AppImage => (
            tr("Download the new AppImage from the release page and use it instead of the old one.")
                .into(),
            // A download is not executable.
            Some(format!("chmod +x ./gladterm-{version}-linux-{arch}.AppImage")),
        ),
        Install::Homebrew => run("brew update && brew upgrade --cask gladterm"),
        // Without the option snapd waits until every session has ended.
        Install::Snap => run("sudo snap refresh --ignore-running gladterm"),
        Install::Scoop => (
            tr("End your sessions and close GladTerm, then run this command in another terminal.")
                .into(),
            // The service goes on without sessions, and Scoop would refuse.
            Some("gladterm stop; scoop update; scoop update gladterm".into()),
        ),
        Install::MacApp => (
            tr("Download the new app from the release page, quit GladTerm and replace it in Applications.")
                .into(),
            None,
        ),
        Install::WindowsSetup => (
            tr("Download the new installer from the release page and run it. Your sessions can keep running.")
                .into(),
            None,
        ),
        Install::WindowsZip => (
            tr("End your sessions, run .\\gladterm.exe stop and close all GladTerm windows. Then replace the GladTerm folder with the one in the new ZIP archive from the release page.")
                .into(),
            None,
        ),
        Install::Source => (
            tr("Update your checkout to this release and build it again.").into(),
            None,
        ),
        Install::Other => (
            tr("Follow the update instructions for your installation.").into(),
            None,
        ),
    }
}

impl Tabs {
    pub(super) fn update_button(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let release = update::notice(cx)?;
        let theme = Theme::get(cx);
        let label = msg("GladTerm {} is available.", &[&release.version]);
        Some(
            button("update", label.clone())
                .tooltip(tip(label))
                .flex_none()
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .hover(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 17).0)))
                .active(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 28).0)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(crate::icon!("circle-arrow-up", 20.).text_color(rgb(theme.ui().link)))
                .on_click(cx.listener(|tabs, _, w, cx| tabs.open_update(w, cx))),
        )
    }

    pub(super) fn open_update(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(release) = cx.global::<Updates>().newer().cloned() {
            self.show_content(Content::Update(Details::new(release)), w, cx);
        }
    }

    /// Run the command from the palette, a shortcut or the CLI. The result must
    /// not take the keyboard from a terminal, so it appears as a notice.
    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if cx.global::<Updates>().checking() {
            return self.show_result(tr("Checking for updates…").into(), cx);
        }
        self.show_progress("Checking for updates…", cx);
        let check = update::check(cx);
        cx.spawn(async move |tabs, cx| {
            check.await;
            let _ = tabs.update(cx, |tabs, cx| tabs.finish_update_check(cx));
        })
        .detach();
    }

    pub(super) fn update_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Content::Update(details)) = self.view_menu.as_mut().map(|m| &mut m.content) else {
            return;
        };
        match e.keystroke.key.as_str() {
            "escape" => return self.dismiss_menu(w, cx),
            "tab" => details.step(e.keystroke.modifiers.shift),
            "enter" | "space" if !e.is_held => {
                if let Some(choice) = details.cursor {
                    return self.choose_update(choice, w, cx);
                }
            }
            "up" => details.scroll_by(-1.),
            "down" => details.scroll_by(1.),
            "pageup" => details.scroll_by(-8.),
            "pagedown" => details.scroll_by(8.),
            _ => return,
        }
        cx.notify();
    }

    fn choose_update(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Content::Update(details)) = self.view_menu.as_mut().map(|m| &mut m.content) else {
            return;
        };
        match choice {
            Choice::Copy => {
                if let Some(command) = &details.command {
                    cx.write_to_clipboard(ClipboardItem::new_string(command.clone()));
                    details.copied = true;
                    cx.notify();
                }
                return;
            }
            Choice::Page => cx.open_url(&details.release.page()),
            Choice::Instructions => cx.open_url(INSTRUCTIONS),
            Choice::Dismiss => update::dismiss(details.release.version.clone(), cx),
        }
        self.dismiss_menu(w, cx);
    }

    pub(super) fn render_update(&self, details: &Details, cx: &Context<Self>) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let title = msg("GladTerm {} is available.", &[&details.release.version]);
        let action = |choice: Choice, label: &'static str| {
            button(("update-choice", choice as usize), label)
                .flex_none()
                .px_3()
                .py(px(3.))
                .rounded_md()
                .border_1()
                .border_color(rgb(if details.cursor == Some(choice) {
                    ui.text
                } else {
                    ui.border
                }))
                .bg(rgb(ui.control))
                .text_color(rgb(ui.text))
                .hover(|s| s.bg(rgb(ui.hover)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(label)
                .said_when(details.cursor == Some(choice), label)
                .on_click(cx.listener(move |tabs, _, w, cx| tabs.choose_update(choice, w, cx)))
        };
        let notes = SharedString::from(details.release.notes.clone());
        popup(cx)
            .id("update")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .occlude()
            .absolute()
            .top(px(crate::BAR + 4.))
            .right(px(16.))
            .w(ui_width(cx, 520.))
            .max_w(relative(0.94))
            .max_h(relative(0.86))
            .p_3()
            .gap_2()
            .line_height(ui_text(cx) + px(7.))
            .child(
                div()
                    .flex_none()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_color(rgb(ui.muted)).child(gpui::text!(msg(
                        "Installed version: {}",
                        &[&update::installed()]
                    )))),
            )
            .when(!notes.is_empty(), |s| {
                s.child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .min_h(px(60.))
                        .max_h(px(260.))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ui.border))
                        .bg(rgb(ui.field))
                        .child(
                            div()
                                .id("release-notes")
                                .min_h_0()
                                .overflow_y_scroll()
                                .track_scroll(&details.scroll)
                                .pl_3()
                                .pr_4()
                                .py_2()
                                .whitespace_normal()
                                .text_color(rgb(ui.text))
                                .child(gpui::text!(notes)),
                        )
                        .children(crate::scrollbar::vertical(&details.scroll, cx)),
                )
            })
            .child(
                div()
                    .flex_none()
                    .whitespace_normal()
                    .child(gpui::text!(details.steps.clone())),
            )
            .when_some(details.command.clone(), |s, command| {
                let copy = tr(if details.copied { "Copied" } else { "Copy" });
                s.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(ui.field))
                                .text_color(rgb(ui.text))
                                .font(Face::Terminal.current(cx))
                                .child(gpui::text!(command)),
                        )
                        .child(action(Choice::Copy, copy)),
                )
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(action(Choice::Page, tr("Open release page")))
                    .child(action(Choice::Instructions, tr("Update instructions")))
                    .child(action(Choice::Dismiss, tr("Dismiss this version"))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_commands_name_the_published_files() {
        let command = |install| instructions(install, "1.0.0-alpha.2").1;
        let arch = std::env::consts::ARCH;
        assert_eq!(
            command(Install::Rpm).unwrap(),
            format!("sudo dnf install ./gladterm-1.0.0-alpha.2-linux-{arch}.rpm")
        );
        assert_eq!(
            command(Install::Arch).unwrap(),
            format!("sudo pacman -U ./gladterm-1.0.0alpha.2-1-{arch}.pkg.tar.zst")
        );
        if arch == "x86_64" {
            assert_eq!(
                command(Install::Deb).unwrap(),
                "sudo apt install ./gladterm-1.0.0-alpha.2-linux-amd64.deb"
            );
        }
        assert_eq!(
            command(Install::AppImage).unwrap(),
            format!("chmod +x ./gladterm-1.0.0-alpha.2-linux-{arch}.AppImage")
        );
        assert_eq!(
            command(Install::Scoop).unwrap(),
            "gladterm stop; scoop update; scoop update gladterm"
        );
        assert!(command(Install::Other).is_none());
    }
}
