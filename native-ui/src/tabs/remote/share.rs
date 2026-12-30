//! A share lasts only as long as its visible panel. No saved credentials.
use super::*;
use crate::platform::process;
use futures_lite::io::{AsyncBufReadExt, BufReader};
use gpui::{Bounds, ClipboardItem, Render, Task, canvas, fill, point, size};
use qrcode::{Color, QrCode};
use std::process::Stdio;

enum State {
    Setup,
    Starting,
    Waiting(String, QrCode),
    Connected,
    Ended(&'static str),
}

pub(super) struct Share {
    addresses: Vec<(String, String)>,
    network: Option<usize>,
    tunnel: Entity<Draft>,
    control: bool,
    state: State,
    task: Option<Task<()>>,
}

impl Share {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let addresses: Vec<_> = crate::platform::local::lan_addresses();
        Self {
            network: (!addresses.is_empty()).then_some(0),
            addresses,
            tunnel: cx.new(|cx| {
                let mut field = Draft::terminal_field("Cloudflare", "https://term.example.com", cx);
                field.focus = field.focus.tab_stop(true);
                field
            }),
            control: false,
            state: State::Setup,
            task: None,
        }
    }

    /// off, starting, waiting or connected, and whether a device may type.
    pub(super) fn sharing(&self) -> (&'static str, bool) {
        let state = match self.state {
            State::Setup | State::Ended(_) => return ("off", false),
            State::Starting => "starting",
            State::Waiting(..) => "waiting",
            State::Connected => "connected",
        };
        (state, self.control)
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let mut cmd = match launcher() {
            Ok(cmd) => cmd,
            Err(_) => {
                self.state = State::Ended("Open GladTerm from the local launcher and try again.");
                cx.notify();
                return;
            }
        };
        cmd.args(["share", "--pipe"]);
        if let Some(i) = self.network {
            cmd.args(["--lan", &self.addresses[i].1]);
        } else {
            let url = self.tunnel.read(cx).text().trim();
            let host = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("wss://"))
                .unwrap_or(url)
                .trim_end_matches('/');
            if !host.contains('.')
                || !host
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
            {
                self.state = State::Ended("Enter your tunnel hostname, such as term.example.com.");
                cx.notify();
                return;
            }
            cmd.args(["--tunnel", &format!("wss://{host}")]);
        }
        if self.control {
            cmd.arg("--control");
        }
        self.state = State::Starting;
        cx.notify();
        self.task = Some(cx.spawn(async move |this,cx| {
            let run = async {
                let mut helper = Helper(cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?);
                let mut lines = BufReader::new(process::pipe(helper.0.stdout.take().unwrap())?).lines();
                use futures_lite::StreamExt;
                while let Some(line) = lines.next().await {
                    let text = line?;
                    let state = if text == "connected" {State::Connected} else {
                        let qr = QrCode::new(text.as_bytes()).map_err(io::Error::other)?;
                        State::Waiting(text,qr)
                    };
                    if this.update(cx, |view,cx| {view.state = state; cx.notify();}).is_err(){break;}
                }
                Ok::<_,io::Error>(())
            };
            let result = run.await;
            let _ = this.update(cx, |view,cx| {
                view.state = State::Ended(match view.state {
                    State::Connected => "Disconnected. Create a new code to reconnect.",
                    State::Waiting(..) if result.is_ok() => "Code expired. Create a new one and scan within two minutes.",
                    _ if view.network.is_none() => "Could not start sharing. Check your hostname and whether port 7676 is free.",
                    _ => "Could not start sharing. Check your network and open a local session.",
                });
                cx.notify();
            });
        }));
    }
}

impl Render for Share {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let button = |label: &'static str, active: bool| {
            crate::button::stop(crate::button::button(label, tr(label)), cx)
                .px_3()
                .py_1()
                .rounded_md()
                .bg(rgb(if active { ui.accent } else { ui.control }))
                .when(active, |s| s.text_color(rgb(ui.on_accent)))
                .hover(|s| s.bg(rgb(if active { ui.accent_hover } else { ui.hover })))
                .child(tr(label))
        };
        let option = |label, on: bool| button(label, on).aria_toggled(on.into());
        let note = |text| {
            div()
                .text_color(rgb(ui.muted))
                .text_size(crate::theme::ui_text(cx))
                .child(crate::speech::text(tr(text)))
        };
        let body = div().flex().flex_col().gap_3();
        let permissions = if self.control {
            "Control allowed. This device can run commands as you."
        } else {
            "Read only. This device can see all session screens."
        };
        match &self.state {
            State::Setup | State::Ended(_) => {
                let mut routes = div().flex().flex_wrap().gap_2();
                for (i,(name, address)) in self.addresses.iter().enumerate() {
                    routes = routes.child(option("Wi-Fi / LAN", self.network == Some(i)).id(("lan",i))
                        .aria_description(format!("{name} {address}"))
                        .child(format!(" · {name} {address}"))
                        .on_click(cx.listener(move |s,_,_,cx| {s.network=Some(i); s.state=State::Setup;cx.notify();})));
                }
                routes = routes.child(option("Cloudflare Tunnel", self.network.is_none()).on_click(cx.listener(|s,_,_,cx| {s.network=None;s.state=State::Setup;cx.notify();})));
                body.child(note("Choose the network both devices use. For a phone, join the same Wi-Fi."))
                    .when(self.addresses.is_empty(),|el|el.child(note("No private IPv4 address. Connect to Wi-Fi and reopen this panel.")))
                    .child(routes)
                    .when(self.network.is_none(), |el|el.child(note("Point your own Cloudflare Tunnel to http://127.0.0.1:7676 and enter its public hostname.")).child(self.tunnel.clone()))
                    .child(div().flex().gap_2()
                        .child(option("Read only",!self.control).on_click(cx.listener(|s,_,_,cx| {s.control=false;cx.notify();})))
                        .child(option("Allow control",self.control).on_click(cx.listener(|s,_,_,cx| {s.control=true;cx.notify();}))))
                    .child(note(permissions))
                    .child(note("Anyone with the code can connect once. Only share it privately with a trusted device."))
                    .when_some(if let State::Ended(reason) = self.state {Some(reason)}else{None},|el,reason|el.child(div().text_color(rgb(ui.warning)).text_size(crate::theme::ui_text(cx)).child(crate::speech::news(tr(reason)))))
                    .child(div().flex().child(button("Create pairing code",true).on_click(cx.listener(|s,_,_,cx|s.start(cx)))))
            }
            State::Starting => body.child(note("Starting…")),
            State::Waiting(code,qr) => {
                let code=code.clone();
                let width=qr.width();
                let pixels=qr.to_colors();
                let scale=(240/(width+8)).max(1) as f32;
                body.items_center()
                    .child(note("Scan in GladTerm on your phone within two minutes, or copy the code to another computer."))
                    .child(canvas(|_,_,_|(), move |bounds,(),w,_| {
                        w.paint_quad(fill(bounds,rgb(0xffffff)));
                        for (i,color) in pixels.iter().enumerate() {
                            if *color==Color::Dark {
                                let origin=bounds.origin+point(px((4+i%width) as f32*scale),px((4+i/width) as f32*scale));
                                w.paint_quad(fill(Bounds::new(origin,size(px(scale),px(scale))),rgb(0x000000)));
                            }
                        }
                    }).size(px((width+8) as f32 * scale)).flex_none())
                    .child(note(permissions))
                    .child(button("Copy invitation",false).on_click(move |_,_,cx|cx.write_to_clipboard(ClipboardItem::new_string(code.clone()))))
            }
            State::Connected => body.child(crate::speech::news(tr("Device connected. Close this panel to disconnect."))).child(note(permissions)),
        }.when(matches!(self.state, State::Waiting(..)|State::Connected|State::Starting),|el|el.child(
            button("Stop sharing",false).text_color(rgb(ui.error)).on_click(cx.listener(|s,_,_,cx|{s.task=None;s.state=State::Setup;cx.notify();}))))
    }
}
