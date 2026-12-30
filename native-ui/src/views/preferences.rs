//! Run small preference changes in submission order, even if a pane closes.
use crate::{i18n::msg, theme::Preferences};
use futures_channel::oneshot;
use gpui::{App, AppContext, Global};

#[derive(Default)]
struct Writes(Option<oneshot::Receiver<()>>);
impl Global for Writes {}

impl Writes {
    fn schedule<T, F: FnOnce() -> T>(&mut self, write: F) -> impl Future<Output = T> + use<T, F> {
        let (done, next) = oneshot::channel();
        let previous = self.0.replace(next);
        async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            let result = write();
            let _ = done.send(());
            result
        }
    }
}

pub(super) fn queue<T: Send + 'static, F: FnOnce() -> T + Send + 'static>(
    cx: &mut App,
    write: F,
) -> impl Future<Output = T> + use<T, F> {
    let (send, result) = oneshot::channel();
    let job = cx.default_global::<Writes>().schedule(move || {
        let _ = send.send(write());
    });
    cx.background_spawn(job).detach();
    async move { result.await.unwrap() }
}

pub(super) fn change<F: FnOnce(&mut Preferences) + Send + 'static>(
    cx: &mut App,
    apply: F,
) -> impl Future<Output = Result<(), String>> + use<F> {
    let prefs = cx.global::<Preferences>().clone();
    queue(cx, move || {
        Preferences::saved_or(|| prefs)
            .and_then(|mut disk| {
                apply(&mut disk);
                disk.save()
            })
            .map_err(|e| msg("Check write access to gladterm/settings.json. {}", &[&e]))
    })
}

#[test]
fn wrap_waits_for_the_files_write_and_keeps_both_changes() {
    use futures_lite::future::{block_on, poll_once};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut writes = Writes::default();
    let read = || serde_json::from_slice::<Preferences>(&std::fs::read(&path).unwrap()).unwrap();
    let save = |p: &Preferences| {
        crate::theme::write(&path, p.to_json().unwrap().as_bytes(), true).unwrap()
    };
    let mut settings = Preferences::default();
    save(&settings);
    settings.files.hidden = false;
    let files = writes.schedule(|| save(&settings));
    let mut wrap = std::pin::pin!(writes.schedule(|| {
        let mut disk = read();
        disk.editor_wrap = false;
        save(&disk);
    }));
    assert!(block_on(poll_once(&mut wrap)).is_none());
    block_on(files);
    block_on(wrap);
    let reopened = read();
    assert!(!reopened.files.hidden && !reopened.editor_wrap);
}
