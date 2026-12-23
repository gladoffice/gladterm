//! Windows reports a change of a file only once the program that writes it
//! closes it or the cache is written. Ask for the size instead, less often
//! while nothing happens.
use crate::platform::files::{Inspect, MetadataExt};
use async_io::Timer;
use std::{fs::File, io, time::Duration};

pub struct Watcher {
    file: File,
    seen: State,
    pause: Duration,
}

/// The size and the time of the last change, which a new name also sets.
type State = (u64, i64, i64);

fn state(file: &File) -> io::Result<State> {
    let info = file.info()?;
    Ok((info.len(), info.ctime(), info.ctime_nsec()))
}

const SHORT: Duration = Duration::from_millis(100);
const LONG: Duration = Duration::from_secs(1);

impl Watcher {
    pub fn new(file: &File) -> io::Result<Self> {
        Ok(Self {
            seen: state(file)?,
            file: file.try_clone()?,
            pause: SHORT,
        })
    }

    /// Wait until the file was written, moved or deleted since the last call.
    pub async fn changed(&mut self) -> io::Result<()> {
        loop {
            let now = state(&self.file)?;
            if now != self.seen {
                self.seen = now;
                self.pause = SHORT;
                return Ok(());
            }
            Timer::after(self.pause).await;
            self.pause = (self.pause * 5 / 4).min(LONG);
        }
    }
}

#[test]
fn an_open_file_reports_what_is_appended() {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new().unwrap();
    let mut watcher = Watcher::new(&File::open(file.path()).unwrap()).unwrap();
    file.write_all(b"text").unwrap();
    async_io::block_on(watcher.changed()).unwrap();
}
