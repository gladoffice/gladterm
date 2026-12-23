//! The macOS menu bar. Its keys work before the focused view sees them, so it
//! only holds commands that every application has.
use crate::i18n::tr;
use gpui::{App, KeyBinding, Menu, MenuItem, actions};

/// Report that no window can open, then end the program. Someone who started it
/// from the Finder sees no other output.
pub fn no_window(error: &anyhow::Error) -> ! {
    let title = tr("GladTerm cannot open its window. macOS reported a graphics error.");
    eprintln!("{title} {error:#}");
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run {title, detail}"])
        .args(["-e", "display alert title message detail as critical"])
        .args(["-e", "end run", title, &format!("{error:#}")])
        .spawn();
    std::process::exit(1);
}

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
