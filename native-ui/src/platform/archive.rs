//! The programs that read and write archives. 7-Zip comes with GladTerm and
//! handles ZIP, 7z and RAR. The tar of the system reads the tar family, except
//! on Windows, where it knows only the names of one language.
use super::{files, preview, process};
use std::{
    borrow::Cow,
    collections::HashMap,
    env,
    ffi::OsStr,
    fs::{self, File},
    io::{self, ErrorKind, Read, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub mod staging;

const BSD: bool = cfg!(target_os = "macos");
/// An archive of programs for macOS can have hundreds of links in the messages.
const ERRORS: usize = 1 << 20;

/// The tar of the system, not that of Homebrew or Git.
const TAR: &str = if BSD { "/usr/bin/tar" } else { "tar" };

/// A program of the system.
pub(super) fn find(name: &str) -> Option<PathBuf> {
    let name = format!("{name}{}", env::consts::EXE_SUFFIX);
    let fixed = preview::ENVIRONMENT.iter().find(|(key, _)| *key == "PATH");
    let folders = fixed
        .map(|(_, folders)| (*folders).into())
        .or_else(|| env::var_os("PATH"))
        .unwrap_or_default();
    env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(&name))
        .find(|path| path.is_file())
}

/// The 7-Zip that comes with this program. That of the system can be older and
/// lack the options that make hostile archives safe.
fn seven_zip() -> Option<PathBuf> {
    let own = if cfg!(test) {
        // Cargo decides where the program of the tests goes.
        concat!(env!("CARGO_MANIFEST_DIR"), "/target/release/own").into()
    } else {
        let own = env::current_exe().ok()?;
        // macOS gives the link that started the program.
        files::canonicalize(&own).unwrap_or(own)
    };
    let name = if cfg!(windows) { "7z.exe" } else { "7zz" };
    Some(own.with_file_name(name)).filter(|path| path.is_file())
}

#[cfg(test)]
thread_local! {
    /// Read tar archives like on Windows.
    pub static ONLY_SEVEN_ZIP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How to read an archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Tar, compressed or not.
    Tar,
    /// One compressed file without a list of names.
    Single,
    /// ZIP, 7z and RAR.
    Members,
}

impl Kind {
    pub fn supports(mime: &str) -> bool {
        Self::plain(mime).is_some()
    }

    fn plain(mime: &str) -> Option<Self> {
        Some(match mime {
            "application/x-tar" => Self::Tar,
            "application/gzip"
            | "application/x-bzip2"
            | "application/x-xz"
            | "application/zstd" => Self::Single,
            "application/zip" | "application/x-7z-compressed" | "application/vnd.rar" => {
                Self::Members
            }
            _ => return None,
        })
    }

    /// Look into a compressed file, because its name can say anything.
    pub fn of(file: &File, mime: &str) -> io::Result<Option<Self>> {
        let kind = Self::plain(mime);
        if kind != Some(Self::Single) {
            return Ok(kind);
        }
        let tar = match holds_tar(file) {
            Err(e) if e.kind() == ErrorKind::OutOfMemory => return Err(e),
            // Without 7-Zip only tar can say more.
            other => other.unwrap_or(true),
        };
        Ok(if tar { Some(Self::Tar) } else { kind })
    }

    /// Whether the tar of the system reads it, not 7-Zip.
    pub fn needs_tar(self) -> bool {
        #[cfg(test)]
        if ONLY_SEVEN_ZIP.get() {
            return false;
        }
        self == Self::Tar && !cfg!(windows)
    }
}

/// Whether a file with a tar inside is compressed.
fn compressed(file: &File) -> io::Result<bool> {
    let mut start = Vec::new();
    files::reopen(file)?.take(512).read_to_end(&mut start)?;
    Ok(!infer::archive::is_tar(&start))
}

fn holds_tar(file: &File) -> io::Result<bool> {
    let args = ["x", "-so", "-bd", preview::STDIN];
    let program = seven_zip().ok_or(ErrorKind::NotFound)?;
    let start = preview::start(file, program, &args, 512)?;
    Ok(infer::archive::is_tar(&start))
}

/// Rows of members, by `tar_row` or as 7-Zip describes them.
pub fn list(file: &File, kind: Kind, max_bytes: usize) -> io::Result<Vec<u8>> {
    if !kind.needs_tar() {
        let program = seven_zip().ok_or(ErrorKind::NotFound)?;
        let args = ["l", "-ba", "-slt", "-sccUTF-8"];
        let rows = if kind == Kind::Tar && compressed(file)? {
            let unpack = ["x", "-so", "-bd", preview::STDIN];
            let args = [&args[..], &["-si", "-ttar"]].concat();
            preview::run_piped(file, (&program, &unpack), (&program, &args), max_bytes)?
        } else {
            let args = [&args[..], &[preview::STDIN]].concat();
            preview::run(file, program, &args, max_bytes)?
        };
        return Ok(if cfg!(windows) {
            unix_lines(&rows)
        } else {
            rows
        });
    }
    if BSD {
        let args = ["--numeric-owner", "-tvf", "-"];
        return preview::run(file, TAR, &args, max_bytes);
    }
    // GNU tar recognizes the compression stream when given a seekable filename.
    let quoting = "--quoting-style=escape";
    let args = ["--numeric-owner", quoting, "-tvf", preview::STDIN];
    preview::run(file, TAR, &args, max_bytes)
}

/// A name in a ZIP file, or a list of them, as the archive has it. 7-Zip keeps
/// bytes that are not UTF-8. macOS allows no such names, so 7-Zip makes each of
/// these bytes a private character there.
pub fn raw(name: &[u8]) -> Cow<'_, [u8]> {
    if BSD { unescape(name) } else { name.into() }
}

fn unescape(name: &[u8]) -> Cow<'_, [u8]> {
    let escaped = |c: char| matches!(c, '\u{ef80}'..='\u{efff}');
    match str::from_utf8(name) {
        Ok(text) if text.contains(escaped) => {
            let mut bytes = Vec::with_capacity(name.len());
            for c in text.chars() {
                if escaped(c) {
                    bytes.push(c as u8);
                } else {
                    bytes.extend(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
            }
            bytes.into()
        }
        _ => name.into(),
    }
}

/// The content of one compressed file, in a file without a name.
pub fn unpack(file: &File, max_bytes: usize) -> io::Result<File> {
    unpack_with(seven_zip().ok_or(ErrorKind::NotFound)?, file, max_bytes)
}

fn unpack_with(program: impl AsRef<OsStr>, file: &File, max_bytes: usize) -> io::Result<File> {
    let (mut out, mut messages) = (tempfile::tempfile()?, Vec::new());
    let args = ["x", "-so", "-bd", preview::STDIN];
    let status =
        preview::write_with_messages(file, program, &args, max_bytes, &mut out, &mut messages)?;
    if status.success() {
        return Ok(out);
    }
    // 7-Zip has the same exit code for a damaged file and for a full disk.
    let messages = String::from_utf8_lossy(&messages);
    let damaged = [
        "Data Error",
        "Unexpected end of data",
        "Cannot open the file as archive",
    ];
    let kind = if damaged.iter().any(|text| messages.contains(text)) {
        ErrorKind::InvalidData
    } else {
        ErrorKind::Other
    };
    Err(io::Error::new(kind, status.to_string()))
}

/// The programs of Windows end a line with two characters.
fn unix_lines(text: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(text);
    text.replace("\r\n", "\n").into_bytes()
}

/// Why a helper did not finish.
#[derive(Debug)]
pub enum Failure {
    /// The archive needs a password, or a different one.
    Password {
        wrong: bool,
    },
    DiskFull,
    NoTar,
    NoSevenZip,
    /// What the helper says.
    Helper(String),
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::DiskFull,
            _ => Self::Io(error),
        }
    }
}

/// Unpack everything into an empty folder, with a file beside it for a while.
/// Without a password an encrypted archive fails. Returns the links that 7-Zip
/// did not make. It leaves an empty file at each of these names.
pub fn extract(
    path: &Path,
    file: &File,
    kind: Kind,
    into: &Path,
    password: Option<&str>,
    canceled: &AtomicBool,
) -> Result<Ignored, Failure> {
    let mut input = Vec::new();
    let mut report = tempfile::tempfile()?;
    let unpacks = kind == Kind::Tar && !kind.needs_tar() && compressed(file)?;
    let tar = into.with_file_name("tar");
    let mut cmd;
    if kind.needs_tar() {
        cmd = preview::command(TAR);
        // Other options are for the user who made the archive.
        cmd.args(["--no-same-owner", "--no-same-permissions"]);
        cmd.args(["-xf", if BSD { "-" } else { preview::STDIN }])
            .stdin(files::reopen(file)?);
    } else {
        let program = seven_zip().ok_or(Failure::NoSevenZip)?;
        // From a pipe 7-Zip would not notice a damaged tar.
        if unpacks {
            let mut cmd = preview::command(&program);
            cmd.args(["x", "-so", "-bd", "--"])
                .arg(path)
                .stdin(Stdio::null())
                .stdout(File::create_new(&tar)?);
            let ended = run(vec![cmd], &[], canceled)?;
            if !matches!(ended.codes[0], Some(0 | 1)) {
                return Err(ended.failure(into));
            }
            #[cfg(windows)]
            files::copy_mark(path, &tar);
        }
        cmd = preview::command(program);
        // It reads a password only if it needs one. Links may lead to another
        // folder of the archive. Higher levels of -snld are not safe: 7-Zip
        // sets the times of folders last, and a link in place of a folder, or
        // a hard link to such a link, passes them on to a folder outside.
        cmd.args(["x", "-y", "-bd", "-bsp0", "-sccUTF-8", "-spd", "-snld"]);
        if cfg!(windows) {
            // Files from the Internet keep their mark.
            cmd.arg("-snz");
        }
        if kind == Kind::Tar {
            // A later member of the same name is a newer version of the file.
            cmd.arg("-ttar");
        } else {
            // Two names can be the same one here, such as README and readme. The
            // later file gets a number.
            cmd.arg("-aou");
        }
        let path = if unpacks { "../tar".as_ref() } else { path };
        cmd.arg("--").arg(path).stdin(Stdio::null());
        if let Some(password) = password.filter(|_| kind == Kind::Members) {
            input = format!("{password}\n").into_bytes();
            cmd.stdin(Stdio::piped());
        }
    }
    cmd.current_dir(files::for_programs(into))
        .stdout(report.try_clone()?);
    let ended = run(vec![cmd], &input, canceled).map_err(|e| match e.kind() {
        ErrorKind::NotFound if kind.needs_tar() => Failure::NoTar,
        _ => e.into(),
    })?;
    if unpacks {
        fs::remove_file(tar)?;
    }
    // 7-Zip has warnings, for example about data after the end.
    let code = ended.codes[0];
    if code == Some(0) || !kind.needs_tar() && code == Some(1) {
        return Ok(Ignored::new());
    }
    if !kind.needs_tar()
        && code == Some(2)
        && !ended.cut
        && let Some(links) = ignored_links(&ended.errors, error_count(&mut report)?)
    {
        return Ok(links);
    }
    if kind == Kind::Members && password.is_none() && code == Some(255) {
        return Err(Failure::Password { wrong: false });
    }
    Err(ended.failure(into))
}

/// Links that 7-Zip did not make, with the targets of those that lead inside.
pub type Ignored = HashMap<PathBuf, Option<PathBuf>>;

/// How many errors 7-Zip counts at the end of its report.
fn error_count(report: &mut File) -> io::Result<Option<usize>> {
    let size = report.seek(SeekFrom::End(0))?;
    report.seek(SeekFrom::Start(size.saturating_sub(100)))?;
    let mut end = Vec::new();
    report.read_to_end(&mut end)?;
    let end = String::from_utf8_lossy(&end);
    let count = end.trim_end().rsplit_once("\nSub items Errors: ");
    Ok(count.and_then(|(_, count)| count.parse().ok()))
}

/// The links in the errors of 7-Zip if there are no other errors. None if there
/// is any doubt about a name.
fn ignored_links(errors: &str, count: Option<usize>) -> Option<Ignored> {
    let lines: Vec<_> = errors
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    // A name with a line break could pretend to be another message.
    if count != Some(lines.len()) {
        return None;
    }
    let links = lines.into_iter().map(|line| {
        let text = line.strip_prefix("ERROR: Dangerous link ")?;
        let (inside, link) = if let Some(link) = text.strip_prefix("path was ignored : ") {
            (false, link)
        } else {
            // 7-Zip never makes a link to a link.
            (true, text.strip_prefix("via another link was ignored : ")?)
        };
        let (name, target) = link.split_once(" : ")?;
        // The name can end with a colon.
        let clear = !target.contains(" : ") && !target.starts_with(": ");
        clear.then(|| (name.into(), inside.then(|| target.into())))
    });
    links.collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    SevenZip,
    TarGz,
    TarXz,
    TarZst,
}

impl Format {
    /// 7-Zip does not write zstd, and the tar of macOS and Windows needs the
    /// same program for it.
    pub fn available() -> Vec<Self> {
        let mut all = vec![Self::Zip, Self::SevenZip, Self::TarGz, Self::TarXz];
        if find("zstd").is_some() {
            all.push(Self::TarZst);
        }
        all
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZip => "7z",
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::TarZst => "tar.zst",
        }
    }

    /// The name that people know.
    pub fn label(self) -> &'static str {
        match self {
            Self::Zip => "ZIP",
            other => other.extension(),
        }
    }

    pub fn encrypts(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZip)
    }

    /// 7-Zip refuses other passwords for ZIP, and its prompt ends at a line.
    pub fn accepts(self, password: &str) -> bool {
        match self {
            Self::Zip => password.len() < 100 && password.bytes().all(|b| matches!(b, b' '..=b'~')),
            _ => !password.contains(char::is_control),
        }
    }
}

/// How much time to spend on a small archive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Fast,
    #[default]
    Normal,
    Smallest,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Normal, Self::Smallest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Normal => "Normal",
            Self::Smallest => "Smallest",
        }
    }

    fn options(self, format: Format) -> &'static [&'static str] {
        match (self, format) {
            (Self::Fast, Format::TarZst) => &["-1"],
            (Self::Normal, Format::TarZst) => &["-3"],
            // Higher levels need more memory to unpack.
            (Self::Smallest, Format::TarZst) => &["-19"],
            (Self::Fast, _) => &["-mx=1"],
            // With many processors it can take several gigabytes. By itself 7-Zip
            // uses fewer of them to stay below 80% of the memory, which leaves
            // too little for other programs.
            (Self::Normal, Format::SevenZip | Format::TarXz) => &["-mx=5", "-mmemuse=p60"],
            (Self::Normal, _) => &["-mx=5"],
            // By itself this level takes a dictionary of 256 MiB, and more than
            // ten times as much memory for every two threads.
            (Self::Smallest, Format::SevenZip | Format::TarXz) => &["-mx=9", "-md=64m", "-mmt=2"],
            (Self::Smallest, _) => &["-mx=9"],
        }
    }
}

pub struct Lock<'a> {
    pub password: &'a str,
    pub hide_names: bool,
}

/// Write `names`, which are below `folder`, to a new file. `output` is below it
/// as well.
pub fn compress(
    folder: &Path,
    names: &[PathBuf],
    output: &Path,
    format: Format,
    level: Level,
    lock: Option<Lock>,
    canceled: &AtomicBool,
) -> Result<(), Failure> {
    let program = seven_zip().ok_or(Failure::NoSevenZip)?;
    let seven = |args: &[&str]| {
        let mut cmd = preview::command(&program);
        // Store links as links.
        cmd.args(["a", "-bd", "-bso0", "-bsp0", "-sccUTF-8", "-snl", "-spd"])
            .args(args)
            .current_dir(files::for_programs(folder))
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        cmd
    };
    let mut input = Vec::new();
    let mut last = None;
    let mut written = output.to_owned();
    let mut first = match format {
        Format::Zip | Format::SevenZip => {
            let kind = if format == Format::Zip {
                "-tzip"
            } else {
                "-t7z"
            };
            let mut cmd = seven(&[kind]);
            cmd.args(level.options(format));
            cmd
        }
        _ => {
            // 7-Zip wants a name even if it writes to its output.
            written = output.with_file_name("stream");
            let mut packer = match format {
                Format::TarGz => seven(&["-tgzip", "-si", "-so"]),
                Format::TarXz => seven(&["-txz", "-si", "-so"]),
                _ => {
                    let program =
                        find("zstd").ok_or_else(|| io::Error::from(ErrorKind::NotFound))?;
                    let mut cmd = preview::command(program);
                    cmd.args(["-q", "-c"]);
                    cmd
                }
            };
            packer.args(level.options(format));
            if format != Format::TarZst {
                packer.arg("--").arg(&written);
            }
            packer.stdout(File::create_new(folder.join(output))?);
            last = Some(packer);
            let mut tar = seven(&["-ttar", "-so"]);
            tar.stdout(Stdio::piped());
            tar
        }
    };
    if let Some(lock) = lock.filter(|_| format.encrypts()) {
        // The prompt can ask twice. A password in an argument is public.
        input = format!("{0}\n{0}\n", lock.password).into_bytes();
        first.arg("-p").stdin(Stdio::piped());
        if format == Format::Zip {
            first.arg("-mem=AES256");
        } else if lock.hide_names {
            first.arg("-mhe=on");
        }
    }
    if cfg!(windows) {
        // Many names do not fit into a command line there.
        let list = output.with_file_name("names");
        let mut file = File::create_new(folder.join(&list))?;
        for name in names {
            writeln!(file, "\"{}\"", name.display())?;
        }
        let mut option = OsStr::new("-i@").to_owned();
        option.push(list);
        first.arg(option).arg("--").arg(written);
    } else {
        first.arg("--").arg(written).args(names);
    }
    let commands = [first].into_iter().chain(last).collect();
    let ended = run(commands, &input, canceled)?;
    if ended.codes.iter().all(|code| *code == Some(0)) {
        return Ok(());
    }
    Err(ended.failure(folder))
}

/// Dropping them ends them.
struct Helpers(Vec<Child>);

impl Drop for Helpers {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct Ended {
    codes: Vec<Option<i32>>,
    errors: String,
    /// Some errors are missing.
    cut: bool,
}

const WRONG: &str = "Wrong password";

impl Ended {
    fn failure(self, folder: &Path) -> Failure {
        if self.errors.contains(WRONG) {
            return Failure::Password { wrong: true };
        }
        // Windows translates its message.
        let full = ["No space left", "quota exceeded"]
            .iter()
            .any(|text| self.errors.contains(text));
        if full || files::free_space(folder).is_ok_and(|free| free < 1 << 20) {
            return Failure::DiskFull;
        }
        let lines = self.errors.lines().map(str::trim);
        let lines = lines.filter(|line| !line.is_empty() && !line.contains("Removing leading"));
        Failure::Helper(lines.take(3).collect::<Vec<_>>().join(" "))
    }
}

/// Run helpers, each with the output of the one before it, until all have
/// ended. Ends them if the user cancels or a password is wrong.
fn run(mut commands: Vec<Command>, input: &[u8], canceled: &AtomicBool) -> io::Result<Ended> {
    #[cfg(test)]
    tests::RUN.with_borrow_mut(|run| run.push((format!("{commands:?}"), input.to_vec())));
    let (mut pipe, sink) = io::pipe()?;
    let mut helpers = Helpers(Vec::new());
    for cmd in &mut commands {
        if let Some(before) = helpers.0.last_mut() {
            cmd.stdin(before.stdout.take().unwrap());
        }
        cmd.stderr(sink.try_clone()?);
        process::in_background(cmd);
        let child = cmd.spawn()?;
        helpers.0.push(child);
        process::adopt(helpers.0.last().unwrap())?;
    }
    // Only the helpers may keep the pipe open.
    drop((commands, sink));
    let errors = Arc::new(Mutex::new(Vec::new()));
    let kept = errors.clone();
    let reader = std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(count @ 1..) = pipe.read(&mut buffer) {
            let mut kept = kept.lock().unwrap();
            let room = ERRORS - kept.len();
            kept.extend_from_slice(&buffer[..count.min(room)]);
        }
    });
    let text = || String::from_utf8_lossy(&errors.lock().unwrap()).into_owned();
    if let Some(mut stdin) = helpers.0[0].stdin.take() {
        // A helper that has ended says why.
        let _ = stdin.write_all(input);
    }
    loop {
        if canceled.load(Ordering::Relaxed) {
            return Err(ErrorKind::Interrupted.into());
        }
        let mut codes = Vec::new();
        for child in &mut helpers.0 {
            codes.extend(child.try_wait()?.map(|status| status.code()));
        }
        if codes.len() == helpers.0.len() {
            let _ = reader.join();
            return Ok(Ended {
                codes,
                errors: text(),
                cut: errors.lock().unwrap().len() >= ERRORS,
            });
        }
        // 7-Zip would go on with the other files.
        if !input.is_empty() && text().contains(WRONG) {
            let codes = vec![None; helpers.0.len()];
            return Ok(Ended {
                codes,
                errors: WRONG.into(),
                cut: false,
            });
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Every folder of a tree with its contents, without following links. `root`
/// itself comes first, and entries directly inside it have the depth 0. The
/// contents of a folder come only if `visit` says so.
pub fn walk(
    root: &Path,
    mut visit: impl FnMut(&Path, &fs::Metadata, usize) -> io::Result<bool>,
) -> io::Result<()> {
    let info = root.symlink_metadata()?;
    let mut folders = Vec::new();
    if visit(root, &info, 0)? && info.is_dir() {
        folders.push((root.to_owned(), 0));
    }
    while let Some((folder, depth)) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            let info = path.symlink_metadata()?;
            if visit(&path, &info, depth)? && info.is_dir() {
                folders.push((path, depth + 1));
            }
        }
    }
    Ok(())
}

/// What a list tells about one member.
#[derive(Debug, PartialEq, Eq)]
pub struct Member<'a> {
    pub name: &'a str,
    /// Where a link leads.
    pub target: Option<&'a str>,
    pub size: u64,
    pub is_dir: bool,
}

/// The member in a row of tar.
pub fn tar_row(line: &str) -> Option<Member<'_>> {
    let (size, name) = if BSD { bsd_row(line) } else { gnu_row(line) }?;
    let arrow = match line.as_bytes().first() {
        Some(b'l') => Some(" -> "),
        Some(b'h') => Some(" link to "),
        _ => None,
    };
    let link = arrow.and_then(|arrow| name.split_once(arrow));
    Some(Member {
        name: link.map_or(name, |(name, _)| name),
        target: link.map(|(_, target)| target),
        size,
        is_dir: line.starts_with('d'),
    })
}

fn gnu_row(line: &str) -> Option<(u64, &str)> {
    // Mode, numeric owner/group, size, date, time, then the entire name including spaces.
    let mut fields = line.split_ascii_whitespace();
    let size = fields.nth(2)?;
    // Device entries have no data and list "major,minor" in the size column.
    let size = if line.starts_with(['b', 'c']) {
        0
    } else {
        size.parse().ok()?
    };
    let time = fields.nth(1)?;
    let (_, name) = line.split_once(time)?;
    Some((size, name.strip_prefix(' ')?))
}

/// The tar of macOS prints rows like ls.
fn bsd_row(line: &str) -> Option<(u64, &str)> {
    // Mode, links, numeric owner and group, size, month, day, time or year, then the name.
    let mut rest = line;
    let mut size = "";
    for i in 0..8 {
        let (field, next) = rest.trim_start().split_once(' ')?;
        if i == 4 {
            size = field;
        }
        rest = next;
    }
    // Device entries have no data and list "major,minor" in the size column.
    let size = if line.starts_with(['b', 'c']) {
        0
    } else {
        size.parse().ok()?
    };
    Some((size, rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// The commands that this thread has run, with their environment, and
        /// what they got through the pipe.
        pub static RUN: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(vec![]) };
    }

    #[test]
    fn a_password_is_in_the_pipe_and_on_no_command_line() {
        const PASSWORD: &str = "open sesame 7";
        let go = AtomicBool::new(false);
        for format in [Format::Zip, Format::SevenZip] {
            let dir = tempfile::tempdir().unwrap();
            let [from, into, other] = ["from", "into", "other"].map(|name| {
                let path = dir.path().join(name);
                fs::create_dir(&path).unwrap();
                path
            });
            fs::write(from.join("note"), "secret").unwrap();
            let lock = Lock {
                password: PASSWORD,
                hide_names: true,
            };
            let (names, output) = (["note".into()], format!("packed.{}", format.extension()));
            RUN.take();
            let made = compress(
                &from,
                &names,
                output.as_ref(),
                format,
                Level::Fast,
                Some(lock),
                &go,
            );
            assert!(made.is_ok());
            let packed = from.join(&output);
            let file = File::open(&packed).unwrap();
            let open =
                |into: &Path, password| extract(&packed, &file, Kind::Members, into, password, &go);
            assert!(matches!(
                open(&other, None),
                Err(Failure::Password { wrong: false })
            ));
            assert!(open(&into, Some(PASSWORD)).is_ok());
            assert_eq!(fs::read(into.join("note")).unwrap(), b"secret");
            let run = RUN.take();
            assert_eq!(run.len(), 3);
            for (commands, _) in &run {
                assert!(!commands.contains(PASSWORD), "{commands}");
            }
            let given = |at: usize| String::from_utf8_lossy(&run[at].1).contains(PASSWORD);
            assert_eq!([given(0), given(1), given(2)], [true, false, true]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_what_7_zip_calls_damaged_is_damaged() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let home = tempfile::tempdir().unwrap();
        let program = home.path().join("7zz");
        // macOS opens it again by its name.
        let file = fs::File::create_new(home.path().join("log")).unwrap();
        for (script, kind) in [
            (
                "echo 'ERROR: Data Error : a' >&2; exit 2",
                ErrorKind::InvalidData,
            ),
            (
                "echo 'errno=28 : No space left' >&2; exit 2",
                ErrorKind::Other,
            ),
            ("kill -9 $$", ErrorKind::Other),
        ] {
            fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
            // Another test can start a program while this one is still open to write.
            let error = loop {
                match unpack_with(&program, &file, 100).unwrap_err() {
                    e if e.kind() == ErrorKind::ExecutableFileBusy => {}
                    e => break e,
                }
            };
            assert_eq!(error.kind(), kind, "{script}");
        }
    }

    #[test]
    fn lines_of_windows_separate_the_records_too() {
        let text = b"Path = a\r\nSize = 1\r\n\r\nPath = b\r\nSize = 2\r\n\r\n";
        assert_eq!(
            unix_lines(text),
            b"Path = a\nSize = 1\n\nPath = b\nSize = 2\n\n"
        );
    }

    #[test]
    fn private_characters_of_7_zip_are_bytes_again() {
        let name = "a/\u{efcd}\u{efbc}é项.txt";
        assert_eq!(
            *unescape(name.as_bytes()),
            *b"a/\xcd\xbc\xc3\xa9\xe9\xa1\xb9.txt"
        );
        for name in ["é项".as_bytes(), b"\xcd\xee"] {
            assert_eq!(*unescape(name), *name);
        }
    }

    #[test]
    fn only_clear_messages_name_the_links_that_7_zip_left_out() {
        let line = "ERROR: Dangerous link path was ignored : ";
        let via = "ERROR: Dangerous link via another link was ignored : ";
        assert_eq!(
            ignored_links(
                &format!("\n{line}a b : ../../x\r\n{via}d/c : ../y\r\n"),
                Some(2)
            ),
            Some(Ignored::from([
                ("a b".into(), None),
                ("d/c".into(), Some("../y".into()))
            ]))
        );
        for (text, count) in [
            (format!("{line}a : b : ../../x\n"), Some(1)),
            (format!("{line}a : : ../../x\n"), Some(1)),
            (format!("{line}a\nb : ../../x\n"), Some(1)),
            // The target of the only link contains the second message.
            (format!("{line}a : ../../x\n{line}b : ../../x\n"), Some(1)),
            (format!("{line}a : ../../x\n"), None),
            (
                format!("{line}a : ../../x\nERROR: Data Error : b\n"),
                Some(2),
            ),
        ] {
            assert_eq!(ignored_links(&text, count), None, "{text}");
        }
    }

    #[test]
    fn the_last_line_counts_the_errors() {
        for (text, count) in [
            (
                "Comment = \nSub items Errors: 9\n\nSub items Errors: 2\r\n",
                Some(2),
            ),
            ("\nSub items Errors: 2\nmore\n", None),
            ("", None),
        ] {
            let mut file = tempfile::tempfile().unwrap();
            file.write_all(text.as_bytes()).unwrap();
            assert_eq!(error_count(&mut file).unwrap(), count, "{text}");
        }
    }

    #[test]
    fn tar_listing_accepts_device_entries() {
        for (line, expected) in [
            (
                "crw-r--r-- 0/0            8,13 2023-11-14 23:13 dev/null",
                (0, "dev/null"),
            ),
            (
                "-rw-r--r-- 0/0              13 2023-11-14 23:13 a b",
                (13, "a b"),
            ),
        ] {
            assert_eq!(gnu_row(line), Some(expected));
        }
        assert!(gnu_row("-rw-r--r-- 0/0 8,13 2023-11-14 23:13 name").is_none());
    }

    #[test]
    fn a_row_of_tar_tells_links_and_folders_apart() {
        let row = |kind: &str, name: &str| {
            if BSD {
                format!("{kind}rwxr-xr-x  0 0      0           0 Nov 14 23:13 {name}")
            } else {
                format!("{kind}rwxr-xr-x 0/0               0 2023-11-14 23:13 {name}")
            }
        };
        for (kind, text, name, target) in [
            ("d", "a b/", "a b/", None),
            ("l", "a -> ../b", "a", Some("../b")),
            ("h", "a link to b", "a", Some("b")),
            ("-", "a -> b", "a -> b", None),
        ] {
            let expected = Member {
                name,
                target,
                size: 0,
                is_dir: kind == "d",
            };
            assert_eq!(tar_row(&row(kind, text)), Some(expected));
        }
    }

    #[test]
    fn rows_of_the_macos_tar_keep_spaces_in_names() {
        for (line, expected) in [
            (
                "-rw-r--r--  0 501    20         13 Nov 14 23:13  a  b",
                (13, " a  b"),
            ),
            (
                "drwxr-xr-x  0 0      0           0 Nov  4  2023 folder/",
                (0, "folder/"),
            ),
            (
                "crw-r--r--  0 0      0         8,13 Nov 14 23:13 null",
                (0, "null"),
            ),
        ] {
            assert_eq!(bsd_row(line), Some(expected));
        }
        assert_eq!(bsd_row("-rw-r--r-- 0"), None);
    }
}
