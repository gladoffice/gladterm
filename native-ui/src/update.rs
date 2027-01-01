//! Learn about a newer release. GladTerm only tells people about it and never
//! downloads or installs one. The request says nothing about the user or the
//! installed version.
use crate::{
    i18n::{msg, tr},
    platform::{files, install::Install},
    theme::Preferences,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{App, AsyncApp, Global, Task, prelude::*};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LATEST: &str = "https://api.github.com/repos/gladoffice/gladterm/releases/latest";
const DAY: u64 = 24 * 60 * 60;
/// Let the first shell start before the first request.
const STARTUP: Duration = Duration::from_secs(5);
/// One request, and how long another window waits for its result.
const REQUEST: Duration = Duration::from_secs(15);
const TURN: Duration = Duration::from_secs(20);
const FILE: &str = "update.json";
const RESPONSE_BYTES: u64 = 1024 * 1024;
const NOTES_CHARS: usize = 16_000;

#[derive(Clone, Deserialize, Serialize)]
pub struct Release {
    pub version: Version,
    pub notes: String,
}

impl Release {
    /// Read GitHub's description of a release. Tag and notes are untrusted.
    fn parse(response: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        struct Response {
            tag_name: String,
            body: Option<String>,
        }
        let Response { tag_name, body } = serde_json::from_slice(response)?;
        let version = tag_name
            .strip_prefix('v')
            .filter(|tag| tag.len() <= 64)
            .and_then(|tag| Version::parse(tag).ok())
            .context("unexpected release tag")?;
        let hidden = |c: char| {
            c.is_control() && c != '\n'
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        };
        let notes = body.unwrap_or_default();
        let notes = notes.trim().chars().filter(|&c| !hidden(c));
        Ok(Self {
            version,
            notes: notes.take(NOTES_CHARS).collect(),
        })
    }

    /// Built from the checked version instead of an address in the response.
    pub fn page(&self) -> String {
        format!(
            "https://github.com/gladoffice/gladterm/releases/tag/v{}",
            self.version
        )
    }
}

/// What every window and the next start need to know.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Saved {
    checked: u64,
    release: Option<Release>,
    dismissed: Option<Version>,
}

impl Saved {
    fn path() -> std::io::Result<PathBuf> {
        Ok(files::state_dir()?.join(FILE))
    }

    /// A missing or damaged file only leads to another check.
    fn read(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// The only way to change the file. Everyone else waits for `work`, so nobody
    /// sees a check without its result or writes an older state.
    fn change(path: &Path, work: impl FnOnce(&mut Self)) -> std::io::Result<Self> {
        let _turn = files::lock_state_within(path, TURN)?;
        let mut saved = Self::read(path);
        work(&mut saved);
        files::write_state(path, &saved)?;
        Ok(saved)
    }

    fn dismiss(&mut self, version: Option<Version>) {
        self.dismissed = self.dismissed.take().max(version);
    }

    /// Seconds until the next automatic check. A time in the future comes from
    /// a wrong clock and must not stop the checks.
    fn wait(&self, now: u64) -> u64 {
        now.checked_sub(self.checked)
            .map_or(0, |age| DAY.saturating_sub(age))
    }

    fn newer(&self, installed: &Version) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > *installed)
    }
}

fn load() -> Saved {
    Saved::path().map_or_else(|_| Saved::default(), |path| Saved::read(&path))
}

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Checking,
    Done,
    Failed(String),
}

#[derive(Default)]
pub struct Updates {
    saved: Saved,
    // The result of the last check a person asked for.
    status: Status,
}
impl Global for Updates {}

impl Updates {
    pub fn newer(&self) -> Option<&Release> {
        self.saved.newer(&installed())
    }

    pub fn dismissed(&self, release: &Release) -> bool {
        self.saved.dismissed.as_ref() >= Some(&release.version)
    }

    pub fn checking(&self) -> bool {
        matches!(self.status, Status::Checking)
    }

    pub fn failed(&self) -> bool {
        matches!(self.status, Status::Failed(_))
    }

    pub fn message(&self) -> Option<String> {
        match (&self.status, self.newer()) {
            (Status::Checking, _) => Some(tr("Checking for updates…").into()),
            (Status::Failed(e), _) => Some(msg("Could not check for updates. {}", &[e])),
            (_, Some(release)) => Some(msg("GladTerm {} is available.", &[&release.version])),
            (Status::Done, None) => Some(tr("GladTerm is up to date.").into()),
            (Status::Idle, None) => None,
        }
    }
}

pub fn installed() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("package version")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// The release to point out in the title bar.
pub fn notice(cx: &App) -> Option<&Release> {
    let updates = cx.global::<Updates>();
    updates
        .newer()
        .filter(|_| cx.global::<Preferences>().check_updates)
        .filter(|release| !updates.dismissed(release))
}

/// Hide this release until a newer one appears.
pub fn dismiss(version: Version, cx: &mut App) {
    let version = Some(version);
    cx.global_mut::<Updates>().saved.dismiss(version.clone());
    cx.refresh_windows();
    files::with_state(FILE, move |path| {
        Saved::change(path, |saved| saved.dismiss(version)).map(|_| ())
    });
}

/// Check soon after the start and then once a day. One timer sleeps in between.
pub fn start(cx: &mut App) {
    cx.set_global(Updates::default());
    cx.spawn(async |cx| {
        // An earlier check may already know a newer release.
        let saved = cx.background_spawn(async { load() }).await;
        show(saved, cx).await;
        async_io::Timer::after(STARTUP).await;
        loop {
            let enabled = cx.update(|cx| cx.global::<Preferences>().check_updates);
            let saved = if enabled {
                ask(true).await
            } else {
                Ok(cx.background_spawn(async { load() }).await)
            };
            let mut wait = 0;
            // Nobody asked for this check, so a failure stays silent.
            if let Ok(saved) = saved {
                wait = saved.wait(now());
                show(saved, cx).await;
            }
            let wait = if wait == 0 { DAY } else { wait };
            async_io::Timer::after(Duration::from_secs(wait)).await;
        }
    })
    .detach();
}

async fn show(mut saved: Saved, cx: &AsyncApp) {
    // A window tells how to update this kind of installation.
    cx.background_spawn(async { Install::get() }).await;
    cx.update(|cx| {
        let updates = cx.global_mut::<Updates>();
        // The file may not have the last dismissal yet.
        saved.dismiss(updates.saved.dismissed.take());
        updates.saved = saved;
        cx.refresh_windows();
    });
}

/// Check because a person asked. [`Updates::message`] tells the result.
pub fn check(cx: &mut App) -> Task<()> {
    cx.global_mut::<Updates>().status = Status::Checking;
    cx.refresh_windows();
    cx.spawn(async |cx| {
        let status = match ask(false).await {
            Ok(saved) => {
                show(saved, cx).await;
                Status::Done
            }
            Err(e) => Status::Failed(format!("{e:#}")),
        };
        cx.update(|cx| {
            cx.global_mut::<Updates>().status = status;
            cx.refresh_windows();
        });
    })
}

/// The request blocks. Keep it off the threads that serve the interface.
async fn ask(automatic: bool) -> Result<Saved> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        // Window tests serve a fixture on the loopback interface. No other
        // address can take the place of GitHub.
        let port = std::env::var_os("GLADTERM_UPDATE_PORT")
            .map(|port| port.to_str().and_then(|p| p.parse().ok()).unwrap_or(0));
        let _ = tx.send_blocking(
            Saved::path()
                .map_err(Into::into)
                .and_then(|path| refresh(&path, automatic, now, || fetch(port))),
        );
    });
    rx.recv().await?
}

/// Ask once a day, even if GitHub cannot be reached, or because a person wants it.
fn refresh(
    path: &Path,
    automatic: bool,
    now: impl FnOnce() -> u64,
    fetch: impl FnOnce() -> Result<Release>,
) -> Result<Saved> {
    let mut result = Ok(());
    let saved = Saved::change(path, |saved| {
        let now = now();
        if automatic && saved.wait(now) > 0 {
            return;
        }
        saved.checked = now;
        result = fetch().map(|release| saved.release = Some(release));
    })?;
    result.map(|()| saved)
}

/// Ask GitHub, or the test fixture on this loopback port.
fn fetch(port: Option<u16>) -> Result<Release> {
    // The deprecation asks for post-quantum key exchange. Release notes are public.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(port.is_none())
        .proxy(port.map_or_else(ureq::Proxy::try_from_env, |_| None))
        .max_redirects(0)
        .timeout_global(Some(REQUEST))
        .user_agent("GladTerm")
        .build()
        .into();
    let url = port.map_or_else(|| LATEST.into(), |port| format!("http://127.0.0.1:{port}/"));
    let mut response = agent.get(url).call()?;
    // Following a redirect could send the request to another host.
    ensure!(response.status() == 200, "HTTP {}", response.status());
    let body = response.body_mut().with_config().limit(RESPONSE_BYTES);
    Release::parse(&body.read_to_vec()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::{io::Read, net::TcpListener};

    fn release(tag: &str) -> Result<Release> {
        Release::parse(&serde_json::to_vec(
            &serde_json::json!({ "tag_name": tag }),
        )?)
    }

    #[test]
    fn prereleases_are_ordered_before_the_release() {
        let versions = [
            "v1.0.0-alpha.0.dev.8",
            "v1.0.0-alpha.0.dev.10",
            "v1.0.0-alpha.1",
            "v1.0.0-alpha.2",
            "v1.0.0-beta.1",
            "v1.0.0",
            "v1.0.1-alpha.1",
        ]
        .map(|tag| release(tag).unwrap());
        for (i, installed) in versions.iter().enumerate() {
            for (j, latest) in versions.iter().enumerate() {
                let saved = Saved {
                    release: Some(latest.clone()),
                    ..Default::default()
                };
                assert_eq!(saved.newer(&installed.version).is_some(), j > i);
            }
        }
        assert!(installed() >= versions[0].version);
    }

    #[test]
    fn tags_and_notes_are_checked() {
        for tag in [
            "",
            "v",
            "1.0.0",
            "v1",
            "v1.0.0/../x",
            "v1.0.0 <b>",
            "nightly",
        ] {
            assert!(release(tag).is_err(), "{tag}");
        }
        assert!(release(&format!("v1.0.0-{}", "a".repeat(80))).is_err());
        assert!(Release::parse(b"<html>").is_err());

        let notes = format!("\n# New\r\n\x1b[31m\u{202e}red{}", "x".repeat(NOTES_CHARS));
        let response = serde_json::json!({ "tag_name": "v2.0.0-rc.1", "body": notes });
        let release = Release::parse(&serde_json::to_vec(&response).unwrap()).unwrap();
        assert!(release.notes.starts_with("# New\n[31mredx"));
        assert_eq!(release.notes.len(), NOTES_CHARS);
        assert_eq!(
            release.page(),
            "https://github.com/gladoffice/gladterm/releases/tag/v2.0.0-rc.1"
        );
    }

    #[test]
    fn one_attempt_a_day_even_when_it_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/update.json");
        let start = 1_000_000;
        assert_eq!(Saved::read(&path).wait(start), 0);
        assert!(refresh(&path, true, || start, || anyhow::bail!("offline")).is_err());
        assert_eq!(Saved::read(&path).wait(start + 60), DAY - 60);
        assert_eq!(Saved::read(&path).wait(start + DAY), 0);
        assert_eq!(Saved::read(&path).wait(start - 1), 0);

        fs::write(&path, "{").unwrap();
        assert_eq!(Saved::read(&path).wait(start), 0);
    }

    #[test]
    fn others_wait_for_a_check_and_keep_its_result() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update.json");
        let old = Some(Version::new(1, 0, 0));
        let (started, begun) = std::sync::mpsc::channel();
        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let first = s.spawn(|| {
                let fetch = move || {
                    started.send(()).unwrap();
                    answered.recv().unwrap();
                    release("v2.0.0")
                };
                refresh(&path, true, || DAY * 9, fetch).unwrap();
            });
            begun.recv().unwrap();
            let second =
                s.spawn(|| refresh(&path, true, || DAY * 9, || panic!("a second request")));
            let dismissal = s.spawn(|| Saved::change(&path, |saved| saved.dismiss(old.clone())));
            std::thread::sleep(Duration::from_millis(100));
            assert!(!second.is_finished() && !dismissal.is_finished());
            let busy = files::lock_state_within(&path, Duration::ZERO).unwrap_err();
            assert_eq!(busy.kind(), std::io::ErrorKind::TimedOut);
            answer.send(()).unwrap();
            first.join().unwrap();
            assert!(second.join().unwrap().unwrap().release.is_some());
            dismissal.join().unwrap().unwrap();
        });
        let saved = Saved::read(&path);
        assert_eq!(saved.release.unwrap().version, Version::new(2, 0, 0));
        assert_eq!(saved.dismissed, old);
        // A person can ask at any time, and a dismissal stays.
        let saved = refresh(&path, false, || DAY * 9, || release("v3.0.0")).unwrap();
        assert_eq!(saved.release.unwrap().version, Version::new(3, 0, 0));
        assert_eq!(saved.dismissed, old);
    }

    fn serve(response: Vec<u8>) -> (Result<Release>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            // The client hangs up early on an oversized answer.
            let _ = stream.write_all(&response);
            String::from_utf8(request).unwrap()
        });
        (fetch(Some(port)), server.join().unwrap())
    }

    fn answer(status: &str, body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {status}\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        [head.as_bytes(), body].concat()
    }

    #[test]
    fn requests_say_nothing_about_the_user_and_refuse_odd_answers() {
        let body = br#"{"tag_name":"v9.0.0","body":"Notes","draft":false}"#;
        let (release, request) = serve(answer("200 OK", body));
        assert_eq!(release.unwrap().version, Version::new(9, 0, 0));
        let request = request.to_lowercase();
        let mut names: Vec<_> = request
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once(':').map(|(name, _)| name))
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["accept", "host", "user-agent"]);
        assert!(request.contains("user-agent: gladterm\r\n"), "{request}");
        assert!(!request.contains(env!("CARGO_PKG_VERSION")));

        for status in [
            "302 Found",
            "403 Forbidden",
            "429 Too Many Requests",
            "500 Error",
        ] {
            assert!(serve(answer(status, body)).0.is_err(), "{status}");
        }
        let large = [&body[..], &vec![b' '; RESPONSE_BYTES as usize]].concat();
        assert!(serve(answer("200 OK", &large)).0.is_err());
        assert!(fetch(Some(0)).is_err());
    }
}
