//! Hold back a logout, restart or shutdown in GNOME, and in desktops with the
//! same service. GNOME then lists GladTerm with the reason in its own question.
//! The portal for this is no replacement. It guesses the program, and GNOME
//! refuses a request without one. KDE closes Wayland windows first, which ask
//! by themselves.
use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _};
use std::env;
use zbus::Connection;

const NAME: &str = "org.gnome.SessionManager";
const PATH: &str = "/org/gnome/SessionManager";
/// Only the end of the session. The computer can still sleep.
const LOGOUT: u32 = 1;

/// Send why the session should not end now, or None once it can. The connection
/// exists only between these two. Without the service nothing happens.
pub fn inhibitor(cx: &App) -> Sender<Option<&'static str>> {
    let (send, reasons) = async_channel::unbounded();
    cx.background_spawn(async move {
        if let Some(app) = desktop_entry() {
            follow(reasons, &app, Connection::session).await;
        }
    })
    .detach();
    send
}

/// GNOME lists only programs that it finds in its menu.
fn desktop_entry() -> Option<String> {
    let app = gladterm_control::app_id().ok()?;
    // Snap puts its own name in front. Programs in a terminal of another snap
    // inherit the variable.
    let snap = env::var_os("SNAP").is_some_and(|snap| {
        !snap.is_empty() && env::current_exe().is_ok_and(|exe| exe.starts_with(snap))
    });
    Some(if snap {
        format!("gladterm_{app}")
    } else {
        app.into()
    })
}

async fn follow<F: Future<Output = zbus::Result<Connection>>>(
    reasons: Receiver<Option<&'static str>>,
    app: &str,
    connect: impl Fn() -> F,
) {
    let mut held: Option<(Connection, u32)> = None;
    while let Ok(mut reason) = reasons.recv().await {
        while let Ok(newer) = reasons.try_recv() {
            reason = newer;
        }
        let next = match reason {
            Some(reason) => hold(connect().await, app, reason).await.ok(),
            None => None,
        };
        // Another reason takes over before the old one goes.
        if let Some((bus, cookie)) = std::mem::replace(&mut held, next) {
            let _ = bus
                .call_method(Some(NAME), PATH, Some(NAME), "Uninhibit", &cookie)
                .await;
        }
    }
}

async fn hold(
    bus: zbus::Result<Connection>,
    app: &str,
    reason: &str,
) -> zbus::Result<(Connection, u32)> {
    let bus = bus?;
    // Without the number of an X11 window.
    let body = (app, 0_u32, reason, LOGOUT);
    let reply = bus
        .call_method(Some(NAME), PATH, Some(NAME), "Inhibit", &body)
        .await?;
    let cookie = reply.body().deserialize()?;
    Ok((bus, cookie))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context as _, Result};
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
        time::Duration,
    };
    use zbus::{connection::Builder, fdo::DBusProxy};

    /// A bus of this test alone.
    struct Bus(Child);

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn bus() -> Result<(Bus, String)> {
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()?;
        let out = bus.stdout.take().context("No address")?;
        let bus = Bus(bus);
        let mut address = String::new();
        BufReader::new(out).read_line(&mut address)?;
        Ok((bus, address.trim().to_owned()))
    }

    #[derive(Debug, PartialEq)]
    enum Call {
        Inhibit(String, u32, String, u32),
        Uninhibit(u32),
    }

    struct Manager {
        calls: Sender<Call>,
        last: u32,
    }

    #[zbus::interface(name = "org.gnome.SessionManager")]
    impl Manager {
        fn inhibit(&mut self, app: String, window: u32, reason: String, flags: u32) -> u32 {
            let _ = self
                .calls
                .try_send(Call::Inhibit(app, window, reason, flags));
            self.last += 1;
            self.last
        }

        fn uninhibit(&self, cookie: u32) {
            let _ = self.calls.try_send(Call::Uninhibit(cookie));
        }
    }

    async fn clients(bus: &Connection) -> Result<usize> {
        let names = DBusProxy::new(bus).await?.list_names().await?;
        Ok(names.iter().filter(|name| name.starts_with(':')).count())
    }

    async fn lifecycle() -> Result<()> {
        let (_bus, address) = bus()?;
        let connect = || async { Builder::address(address.as_str())?.build().await };
        let (send, reasons) = async_channel::unbounded();
        let (calls, called) = async_channel::unbounded();
        let steps = async {
            // A desktop without the service.
            let server = connect().await?;
            assert!(hold(connect().await, "gladterm", "unsaved").await.is_err());
            server
                .object_server()
                .at(PATH, Manager { calls, last: 6 })
                .await?;
            server.request_name(NAME).await?;
            let inhibit = |reason: &str| Call::Inhibit("gladterm".into(), 0, reason.into(), 1);

            send.try_send(Some("unsaved"))?;
            assert_eq!(called.recv().await?, inhibit("unsaved"));
            send.try_send(Some("busy"))?;
            assert_eq!(called.recv().await?, inhibit("busy"));
            assert_eq!(called.recv().await?, Call::Uninhibit(7));
            send.try_send(None)?;
            assert_eq!(called.recv().await?, Call::Uninhibit(8));
            // Nothing stays open while nothing is unsaved.
            while clients(&server).await? != 1 {
                async_io::Timer::after(Duration::from_millis(5)).await;
            }
            assert!(called.is_empty());
            anyhow::Ok(())
        };
        let follow = async {
            follow(reasons, "gladterm", connect).await;
            anyhow::bail!("The task ended")
        };
        futures_lite::future::or(steps, follow).await
    }

    #[test]
    fn a_logout_is_held_back_only_while_there_is_a_reason() -> Result<()> {
        async_io::block_on(futures_lite::future::or(lifecycle(), async {
            async_io::Timer::after(Duration::from_secs(20)).await;
            anyhow::bail!("No answer on the private bus")
        }))
    }
}
