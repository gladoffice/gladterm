//! The macOS menu bar. Its keys work before the focused view sees them, so it
//! only holds commands that every application has.
use crate::i18n::tr;
use gpui::{App, KeyBinding, Menu, MenuItem, actions};

actions!(gladterm, [Settings, Hide, Quit]);

pub fn install(cx: &mut App, settings: fn(&mut App), quit: fn(&mut App)) {
    cx.on_action(move |_: &Settings, cx| settings(cx));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(move |_: &Quit, cx| quit(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.set_menus([Menu::new("GladTerm").items([
        MenuItem::action(tr("Settings"), Settings),
        MenuItem::separator(),
        MenuItem::action(tr("Hide GladTerm"), Hide),
        MenuItem::action(tr("Quit GladTerm"), Quit),
    ])]);
}
