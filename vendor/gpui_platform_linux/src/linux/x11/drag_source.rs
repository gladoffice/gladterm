// Added by GladTerm. The source of a file drag to other programs: XDND with the
// copy action only. Windows of this process take the files directly. See NOTICE.md.
use std::time::{Duration, Instant};

use gpui::{CursorStyle, ExternalPaths, FileDragPaths};
use gpui_util::ResultExt as _;
use x11rb::{
    connection::{Connection as _, RequestConnection as _},
    protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode,
        SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, Window,
    },
    wrapper::ConnectionExt as _,
    xcb_ffi::XCBConnection,
};

use super::{XcbAtoms, check_reply, get_reply};

const VERSION: u32 = 5;
/// A target that answers the release later than this gets nothing.
const PATIENCE: Duration = Duration::from_secs(5);

/// A window of another program that takes drops.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) window: Window,
    /// Gets the messages for the window.
    receiver: Window,
    version: u32,
}

impl Target {
    pub(crate) fn find(xcb: &XCBConnection, atoms: &XcbAtoms, window: Window) -> Option<Self> {
        let property = |window, atom| {
            let request = xcb.get_property(false, window, atom, AtomEnum::ANY, 0, 1);
            request.ok()?.reply().ok()?.value32()?.next()
        };
        // A proxy that is gone or belongs to a program that crashed does not name itself.
        let receiver = property(window, atoms.XdndProxy)
            .filter(|&proxy| property(proxy, atoms.XdndProxy) == Some(proxy))
            .unwrap_or(window);
        let version = property(receiver, atoms.XdndAware)?.min(VERSION);
        (version >= 3).then_some(Self {
            window,
            receiver,
            version,
        })
    }
}

pub(crate) struct FileDrag {
    pub(crate) paths: ExternalPaths,
    pub(crate) source: Window,
    pub(crate) target: Option<Target>,
    /// The time of the event that started the drag.
    since: u32,
    uris: String,
    accepted: bool,
    /// The target has not answered the last position.
    waiting: bool,
    /// The pointer moved meanwhile: the place and the time.
    next: Option<(u32, u32)>,
    released: Option<(Instant, u32)>,
    dropped: bool,
}

impl FileDrag {
    pub(crate) fn start(
        xcb: &XCBConnection,
        atoms: &XcbAtoms,
        source: Window,
        paths: &FileDragPaths,
        since: u32,
    ) -> Option<Self> {
        let uris = crate::linux::file_uri_list(paths);
        // The answer to a target must fit into one request.
        if uris.is_empty() || uris.len() + 64 > xcb.maximum_request_bytes() {
            log::warn!("cannot offer {} bytes of file names", uris.len());
            return None;
        }
        check_reply(
            || "Failed to own the XDND selection",
            xcb.set_selection_owner(source, atoms.XdndSelection, since),
        )
        .log_err()?;
        // The server ignores a time before the last change of the owner.
        let owner = get_reply(
            || "Failed to read the owner of the XDND selection",
            xcb.get_selection_owner(atoms.XdndSelection),
        )
        .log_err()?;
        if owner.owner != source {
            log::warn!("another program owns the XDND selection");
            return None;
        }
        let paths = paths.entries().iter().map(|(path, _)| path.clone());
        Some(Self {
            paths: ExternalPaths(paths.collect()),
            source,
            target: None,
            since,
            uris,
            accepted: false,
            waiting: false,
            next: None,
            released: None,
            dropped: false,
        })
    }

    fn send(&self, xcb: &XCBConnection, kind: u32, [a, b, c, d]: [u32; 4]) {
        let Some(target) = self.target else { return };
        let data = [self.source, a, b, c, d];
        let message = ClientMessageEvent::new(32, target.window, kind, data);
        check_reply(
            || "Failed to send an XDND message",
            xcb.send_event(false, target.receiver, EventMask::NO_EVENT, message),
        )
        .log_err();
    }

    pub(crate) fn point_at(
        &mut self,
        xcb: &XCBConnection,
        atoms: &XcbAtoms,
        target: Option<Target>,
        (x, y): (i16, i16),
        time: u32,
    ) {
        if self.target != target {
            self.leave(xcb, atoms);
            self.target = target;
            if let Some(target) = target {
                let types = [target.version << 24, atoms.TextUriList, 0, 0];
                self.send(xcb, atoms.XdndEnter, types);
            }
        }
        if self.target.is_some() {
            let place = u32::from(x as u16) << 16 | u32::from(y as u16);
            self.next = Some((place, time));
            if !self.waiting {
                self.send_position(xcb, atoms);
            }
        }
    }

    fn send_position(&mut self, xcb: &XCBConnection, atoms: &XcbAtoms) {
        if let Some((place, time)) = self.next.take() {
            self.waiting = true;
            let position = [0, place, time, atoms.XdndActionCopy];
            self.send(xcb, atoms.XdndPosition, position);
        }
    }

    pub(crate) fn leave(&mut self, xcb: &XCBConnection, atoms: &XcbAtoms) {
        if !self.dropped {
            self.send(xcb, atoms.XdndLeave, [0; 4]);
        }
        self.target = None;
        self.accepted = false;
        self.waiting = false;
        self.next = None;
    }

    /// The drop follows the answer to the last position.
    pub(crate) fn release(&mut self, time: u32) {
        self.released = Some((Instant::now(), time));
    }

    pub(crate) fn status(
        &mut self,
        xcb: &XCBConnection,
        atoms: &XcbAtoms,
        from: Window,
        flags: u32,
        action: u32,
    ) {
        if !self.waiting || self.target.is_none_or(|target| target.window != from) {
            return;
        }
        self.waiting = false;
        // The original files stay, so a target that wants to move them gets nothing.
        self.accepted = flags & 1 == 1 && action == atoms.XdndActionCopy;
        if self.next.is_some() {
            self.send_position(xcb, atoms);
        } else if let Some((since, time)) = self.released {
            if self.accepted && since.elapsed() < PATIENCE {
                self.send(xcb, atoms.XdndDrop, [0, time, 0, 0]);
                self.dropped = true;
            } else {
                self.leave(xcb, atoms);
            }
        }
    }

    /// Whether the target has all it needs.
    pub(crate) fn finished(&self, from: Window) -> bool {
        self.dropped && self.target.is_some_and(|target| target.window == from)
    }

    pub(crate) fn cursor(&self) -> CursorStyle {
        if self.accepted {
            CursorStyle::DragCopy
        } else {
            CursorStyle::OperationNotAllowed
        }
    }
}

/// Give a target the file names, or refuse if no drag offers them.
pub(crate) fn answer(
    drag: Option<&FileDrag>,
    xcb: &XCBConnection,
    atoms: &XcbAtoms,
    request: &SelectionRequestEvent,
) -> anyhow::Result<()> {
    // Old programs name no property.
    let property = match request.property {
        x11rb::NONE => request.target,
        property => property,
    };
    let drag = drag.filter(|drag| {
        // A request from before this drag means an earlier one. The time wraps around.
        let early = request.time != x11rb::CURRENT_TIME
            && (request.time.wrapping_sub(drag.since) as i32) < 0;
        request.selection == atoms.XdndSelection && !early
    });
    let (to, target) = (request.requestor, request.target);
    let given = match drag {
        Some(_) if target == atoms.TARGETS => {
            let types = [atoms.TARGETS, atoms.TextUriList];
            xcb.change_property32(PropMode::REPLACE, to, property, AtomEnum::ATOM, &types)?
                .check()?;
            true
        }
        Some(drag) if target == atoms.TextUriList => {
            let uris = drag.uris.as_bytes();
            xcb.change_property8(PropMode::REPLACE, to, property, target, uris)?
                .check()?;
            true
        }
        _ => false,
    };
    let notice = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: to,
        selection: request.selection,
        target,
        property: if given { property } else { x11rb::NONE },
    };
    xcb.send_event(false, to, EventMask::NO_EVENT, notice)?
        .check()?;
    xcb.flush()?;
    Ok(())
}
