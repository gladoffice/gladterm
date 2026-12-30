//! FFmpeg, which reads videos. The small one that comes with GladTerm knows the
//! usual formats. That of the system may know more.
use super::{
    files, preview,
    process::{self, Pipe, pipe},
};
use futures_lite::{future, io::AsyncReadExt as _};
use std::{
    env,
    fs::File,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Stdio},
    time::{Duration, Instant},
};

/// Several large pictures for each of its threads.
const MEMORY: u64 = 2 << 30;
/// A search in a file without an index on a slow disk takes a while.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often to check the memory of a program that prints nothing.
const LOOK: Duration = Duration::from_millis(100);

/// The programs to try, in this order.
pub fn programs() -> impl Iterator<Item = PathBuf> {
    // On Windows its folder can be on PATH, see build_ffmpeg.py.
    let name = if cfg!(windows) {
        "gladterm-ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let own = if cfg!(test) {
        // Cargo decides where the program of the tests goes.
        Some(concat!(env!("CARGO_MANIFEST_DIR"), "/target/release/own").into())
    } else {
        let own = env::current_exe().ok();
        // macOS gives the link that started the program.
        own.map(|own| files::canonicalize(&own).unwrap_or(own))
    };
    let beside = own.map(|own| own.with_file_name(name));
    let beside = beside.filter(|path| path.is_file());
    beside.into_iter().chain(["ffmpeg".into()])
}

/// The output of a program that runs until this is dropped.
pub struct Output {
    child: Child,
    pipe: Pipe<ChildStdout>,
}

impl Output {
    pub fn start(program: &Path, file: &File, args: &[&str]) -> io::Result<Self> {
        let mut command = preview::command(program);
        command
            .args(args)
            .current_dir("/")
            .stdin(files::reopen(file)?)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        process::in_background(&mut command);
        process::limit_memory(&mut command, MEMORY);
        let mut child = command.spawn()?;
        let output = child.stdout.take().ok_or(ErrorKind::BrokenPipe)?;
        #[cfg(target_os = "linux")]
        // Fewer steps for a large picture. The usual size works as well.
        let _ = rustix::pipe::fcntl_setpipe_size(&output, 1 << 20);
        let ready = process::adopt(&child).and_then(|()| pipe(output));
        match ready {
            Ok(pipe) => Ok(Self { child, pipe }),
            Err(error) => {
                end(&mut child);
                Err(error)
            }
        }
    }

    /// Fill this part, or less of it at the end. Returns how much.
    pub async fn read(&mut self, part: &mut [u8]) -> io::Result<usize> {
        let id = self.child.id();
        if process::exceeds_memory(id, MEMORY) {
            return Err(ErrorKind::OutOfMemory.into());
        }
        let mut filled = 0;
        while filled < part.len() {
            let count = future::or(self.pipe.read(&mut part[filled..]), async {
                let since = Instant::now();
                while since.elapsed() < PATIENCE {
                    async_io::Timer::after(LOOK).await;
                    if process::exceeds_memory(id, MEMORY) {
                        return Err(ErrorKind::OutOfMemory.into());
                    }
                }
                Err(ErrorKind::TimedOut.into())
            });
            match count.await? {
                0 => break,
                count => filled += count,
            }
        }
        Ok(filled)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        end(&mut self.child);
    }
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use async_io::block_on;

    fn sh(script: &str) -> Output {
        let file = tempfile::tempfile().unwrap();
        Output::start("sh".as_ref(), &file, &["-c", script]).unwrap()
    }

    #[test]
    fn output_comes_in_whole_parts_until_its_end() {
        let mut output = sh("head -c 1000000 /dev/zero >&2; printf 123; sleep 0.1; printf 4567");
        let mut part = [0; 5];
        assert_eq!(block_on(output.read(&mut part)).unwrap(), 5);
        assert_eq!(&part, b"12345");
        assert_eq!(block_on(output.read(&mut part)).unwrap(), 2);
        assert_eq!(&part[..2], b"67");
        assert_eq!(block_on(output.read(&mut part)).unwrap(), 0);
    }

    #[test]
    fn a_decoder_stays_far_below_the_memory_limit() {
        let Some(program) = programs().find(|program| {
            let run = std::process::Command::new(program).arg("-version").output();
            run.is_ok_and(|run| run.status.success())
        }) else {
            return;
        };
        let file = File::open("tests/data/colors.mkv").unwrap();
        let args = "-nostdin -threads 4 -i fd: -map 0:V:0 -f rawvideo -vf format=bgra pipe:1";
        let args: Vec<_> = args.split(' ').collect();
        let mut output = Output::start(&program, &file, &args).unwrap();
        block_on(output.read(&mut vec![0; 640 * 360 * 4 * 9])).unwrap();
        let status = format!("/proc/{}/status", output.child.id());
        let status = std::fs::read_to_string(status).unwrap();
        let peak = status.lines().find_map(|line| line.strip_prefix("VmPeak:"));
        let peak = peak.unwrap().trim().trim_end_matches(" kB");
        assert!(peak.parse::<u64>().unwrap() * 1024 < MEMORY / 2, "{status}");
    }

    #[test]
    fn a_program_that_never_ends_stops_when_nobody_listens() {
        // One writes all the time, and the other one never.
        for script in ["exec yes", "exec sleep 60"] {
            let output = sh(script);
            let process = PathBuf::from(format!("/proc/{}", output.child.id()));
            assert!(process.exists());
            drop(output);
            assert!(!process.exists());
        }
        let mut output = sh("exec sleep 60");
        let process = PathBuf::from(format!("/proc/{}", output.child.id()));
        let reading = async {
            let _ = output.read(&mut [0; 9]).await;
            // The task owns the output.
            drop(output);
        };
        // A task that is dropped while it reads.
        let mut reading = Box::pin(reading);
        assert!(block_on(future::poll_once(&mut reading)).is_none());
        drop(reading);
        assert!(!process.exists());
    }
}
