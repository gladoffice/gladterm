//! What the plugin in the TUI reports: one short line for each change of the
//! screen, through a pipe in the private folder of this session.
use super::Result;
use serde::Deserialize;
use tokio::{io::AsyncReadExt, sync::mpsc};

#[derive(Debug, Deserialize, PartialEq)]
pub struct Row {
    pub pid: u32,
    pub version: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub session: Option<String>,
    pub model: Option<Picked>,
}

/// The model that the TUI has selected. The service learns it only with the next
/// message from there.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Picked {
    #[serde(rename = "providerID")]
    pub provider: String,
    #[serde(rename = "modelID", alias = "id")]
    pub model: String,
}

pub struct Route {
    /// Where the plugin writes.
    pub address: String,
    rows: mpsc::Receiver<Row>,
    /// Only the first process that reports is the TUI of this terminal. A tool
    /// in it could start another one with the same environment.
    pid: Option<u32>,
}

const LONGEST: usize = 4096;

/// Give complete lines to `rows`. Anything else ends the reports.
async fn read(mut pipe: impl AsyncReadExt + Unpin, rows: &mpsc::Sender<Row>) -> Option<()> {
    let mut held = Vec::new();
    loop {
        if pipe.read_buf(&mut held).await.ok()? == 0 {
            return Some(());
        }
        while let Some(end) = memchr::memchr(b'\n', &held) {
            let line: Vec<_> = held.drain(..=end).collect();
            rows.send(serde_json::from_slice(&line).ok()?).await.ok()?;
        }
        if held.len() > LONGEST {
            return None;
        }
    }
}

impl Route {
    fn new(address: String, rows: mpsc::Receiver<Row>) -> Self {
        Self {
            address,
            rows,
            pid: None,
        }
    }

    #[cfg(unix)]
    pub fn listen(folder: &std::path::Path) -> Result<Self> {
        use std::os::unix::ffi::OsStrExt;
        use tokio::net::unix::pipe::OpenOptions;
        let path = folder.join("route");
        let name = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: the path ends with a zero byte and outlives the call.
        if unsafe { libc::mkfifo(name.as_ptr(), 0o600) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let pipe = OpenOptions::new().open_receiver(&path)?;
        // While this end is open, the pipe does not end between two reports.
        let writer = OpenOptions::new().open_sender(&path)?;
        let (send, rows) = mpsc::channel(16);
        tokio::spawn(async move {
            let _writer = writer;
            read(pipe, &send).await;
        });
        let address = path.into_os_string().into_string();
        Ok(Self::new(
            address.map_err(|_| "Use a UTF-8 session path.")?,
            rows,
        ))
    }

    #[cfg(windows)]
    pub fn listen(folder: &std::path::Path) -> Result<Self> {
        use tokio::net::windows::named_pipe::ServerOptions;
        // The random name of the private folder.
        let name = folder.parent().and_then(|dir| dir.file_name());
        let name = name.and_then(|name| name.to_str()).ok_or("No session.")?;
        let address = format!(r"\\.\pipe\gladterm-{name}");
        // Nobody else can own a pipe with this name before us.
        let mut pipe = ServerOptions::new()
            .first_pipe_instance(true)
            .access_outbound(false)
            .create(&address)?;
        let (send, rows) = mpsc::channel(16);
        let route = Self::new(address.clone(), rows);
        tokio::spawn(async move {
            loop {
                if pipe.connect().await.is_err() {
                    return;
                }
                // The next report must find a pipe while this one is read.
                let next = ServerOptions::new().access_outbound(false).create(&address);
                // A client that closed its end looks like an error here.
                read(&mut pipe, &send).await;
                match next {
                    Ok(next) => pipe = next,
                    Err(_) => return,
                }
            }
        });
        Ok(route)
    }

    /// The next report. `None` means that no other can follow.
    pub async fn next(&mut self) -> Option<Row> {
        loop {
            let row = self.rows.recv().await?;
            if *self.pid.get_or_insert(row.pid) == row.pid {
                return Some(row);
            }
        }
    }

    /// The last of the reports that arrived by now. A page of a plugin does not
    /// hide the conversation before it.
    pub async fn latest(&mut self) -> Option<Row> {
        // The plugin writes at once. Let the reader see it.
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let mut last = None;
        while let Ok(row) = self.rows.try_recv() {
            let shown = ["home", "session"].contains(&&*row.kind);
            if *self.pid.get_or_insert(row.pid) == row.pid && shown {
                last = Some(row);
            }
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, time::Duration};

    #[tokio::test]
    async fn only_the_first_process_reports() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("opencode");
        std::fs::create_dir(&folder).unwrap();
        let mut route = Route::listen(&folder).unwrap();
        let address = route.address.clone();
        let write = async |text: &str| {
            let open = || std::fs::OpenOptions::new().write(true).open(&address);
            // Windows needs a moment between two reports.
            let mut file = open();
            for _ in 0..100 {
                if cfg!(unix) || file.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
                file = open();
            }
            file.unwrap().write_all(text.as_bytes()).unwrap();
        };
        write("{\"pid\":7,\"version\":\"2.6.6\",\"type\":\"home\"}\n").await;
        let row = route.next().await.unwrap();
        assert_eq!((row.kind.as_str(), row.session), ("home", None));
        assert_eq!(route.latest().await, None);
        for row in [
            r#"{"pid":8,"version":"2.6.6","type":"session","session":"b"}"#,
            r#"{"pid":7,"version":"2.6.6","type":"session","session":"a"}"#,
            r#"{"pid":7,"version":"2.6.6","type":"session","session":"c"}"#,
            r#"{"pid":7,"version":"2.6.6","type":"plugin"}"#,
        ] {
            write(&format!("{row}\n")).await;
        }
        assert_eq!(route.latest().await.unwrap().session.as_deref(), Some("c"));
    }
}
