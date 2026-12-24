//! The macOS menu bar. Its keys work before the focused view sees them, so it
//! only holds commands that every application has.
use crate::i18n::tr;
use gpui::{App, AsyncApp, KeyBinding, Menu, MenuItem, OsAction, actions};
use objc2::{
    class, ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, Imp, Sel},
    sel,
};
use objc2_app_kit::NSApplicationTerminateReply;
use std::cell::OnceCell;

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

actions!(
    gladterm,
    [Settings, Hide, Quit, Cut, Copy, Paste, SelectAll]
);

/// Whether the application may end now. Otherwise it has asked the user. The
/// flag tells that the user logs out, restarts or shuts down.
type MayQuit = fn(&mut App, bool) -> bool;

thread_local! {
    static MAY_QUIT: OnceCell<(AsyncApp, MayQuit)> = const { OnceCell::new() };
}

/// GPUI ends the program at once when the Dock or the system asks it to quit.
/// Add the question that its application delegate lacks, before that object
/// exists.
pub fn ask_before_quit() {
    let name = c"GPUIApplicationDelegate";
    let class = AnyClass::get(name).expect("GPUI registers its delegate at start");
    // SAFETY: the function has the signature of the method, which returns an
    // unsigned integer and takes one object.
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<
                extern "C-unwind" fn(
                    &AnyObject,
                    Sel,
                    *mut AnyObject,
                ) -> NSApplicationTerminateReply,
                Imp,
            >(should_terminate),
            c"Q@:@".as_ptr(),
        )
    };
    assert!(added.as_bool(), "GPUI now asks before it quits");
}

/// Refusing also stops a logout, as in other applications. The system names
/// this one as the reason. Answering later would block every window but a
/// modal one until then.
extern "C-unwind" fn should_terminate(
    _: &AnyObject,
    _: Sel,
    _: *mut AnyObject,
) -> NSApplicationTerminateReply {
    let may = MAY_QUIT.with(|hook| {
        hook.get()
            .is_none_or(|(cx, may_quit)| cx.update(|cx| may_quit(cx, session_ends())))
    });
    if may {
        NSApplicationTerminateReply::TerminateNow
    } else {
        NSApplicationTerminateReply::TerminateCancel
    }
}

/// Whether the usual window opens now. Otherwise the system shows a minimized one.
type OpenMain = fn(&mut App) -> bool;

thread_local! {
    static OPEN_MAIN: OnceCell<(AsyncApp, OpenMain)> = const { OnceCell::new() };
}

/// Run this for a click on the icon in the Dock. GPUI has a callback for it but
/// leaves it out while any window is visible.
pub fn on_reopen(cx: &App, open_main: OpenMain) {
    OPEN_MAIN.with(|hook| _ = hook.set((cx.to_async(), open_main)));
    let name = c"GPUIApplicationDelegate";
    let class = AnyClass::get(name).expect("GPUI registers its delegate at start");
    // SAFETY: the function has the signature of the method that it replaces, so
    // the types of the class stay in use.
    let replaced = unsafe {
        ffi::class_replaceMethod(
            std::ptr::from_ref(class).cast_mut(),
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, Bool) -> Bool,
                Imp,
            >(should_handle_reopen),
            std::ptr::null(),
        )
    };
    assert!(replaced.is_some(), "GPUI no longer handles the Dock");
}

extern "C-unwind" fn should_handle_reopen(
    _: &AnyObject,
    _: Sel,
    _: *mut AnyObject,
    _: Bool,
) -> Bool {
    let opened = OPEN_MAIN.with(|hook| {
        hook.get()
            .is_some_and(|(cx, open_main)| cx.update(|cx| open_main(cx)))
    });
    Bool::new(!opened)
}

/// The system gives a reason when it quits everything.
fn session_ends() -> bool {
    const REASON: u32 = u32::from_be_bytes(*b"why?");
    // SAFETY: both objects can be missing, and a message to nil returns nil.
    unsafe {
        let manager: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: Option<Retained<AnyObject>> = msg_send![&manager, currentAppleEvent];
        event.is_some_and(|event| {
            let reason: Option<Retained<AnyObject>> =
                msg_send![&event, attributeDescriptorForKeyword: REASON];
            reason.is_some()
        })
    }
}

pub fn install(cx: &mut App, settings: fn(&mut App), quit: fn(&mut App), may_quit: MayQuit) {
    MAY_QUIT.with(|hook| _ = hook.set((cx.to_async(), may_quit)));
    cx.on_action(move |_: &Settings, cx| settings(cx));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(move |_: &Quit, cx| quit(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    // Only the file dialogs of the system use the Edit menu. The views of GPUI
    // see their keys first. The context of these bindings exists nowhere.
    const DIALOG: Option<&str> = Some("FileDialog");
    cx.bind_keys([
        KeyBinding::new("cmd-x", Cut, DIALOG),
        KeyBinding::new("cmd-c", Copy, DIALOG),
        KeyBinding::new("cmd-v", Paste, DIALOG),
        KeyBinding::new("cmd-a", SelectAll, DIALOG),
    ]);
    translate(cx);
}

/// Show the menus in the current language.
pub fn translate(cx: &App) {
    cx.set_menus([
        Menu::new("GladTerm").items([
            MenuItem::action(tr("Settings"), Settings),
            MenuItem::separator(),
            MenuItem::action(tr("Hide GladTerm"), Hide),
            MenuItem::action(tr("Quit GladTerm"), Quit),
        ]),
        Menu::new(tr("Edit")).items([
            MenuItem::os_action(tr("Cut"), Cut, OsAction::Cut),
            MenuItem::os_action(tr("Copy"), Copy, OsAction::Copy),
            MenuItem::os_action(tr("Paste"), Paste, OsAction::Paste),
            MenuItem::os_action(tr("Select all"), SelectAll, OsAction::SelectAll),
        ]),
    ]);
}
