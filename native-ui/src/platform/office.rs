//! Office documents as PDF files, converted by the LibreOffice of the system.
//! A document can be hostile. LibreOffice gets a copy of it in a private folder
//! and settings that forbid macros and anything outside of the document. It
//! never sees the profile of the user or talks to a running LibreOffice.
use super::{
    files::{self, Inspect as _, Metadata, MetadataExt as _},
    preview,
    process::{self, Group, Processes},
};
use std::{
    env, fs,
    fs::File,
    io::{self, ErrorKind, Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, TryLockError, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use url::Url;

/// The largest document.
const SIZE: u64 = 256 << 20;
/// The largest file that LibreOffice may write. A sheet of a million numbers
/// makes a PDF file of 267 MiB.
const OUTPUT: u64 = 512 << 20;
/// The kernel of Linux counts addresses. For that sheet they were 2.1 GiB, with
/// 1.4 GiB in use. The other systems count what is in use.
const MEMORY: u64 = if cfg!(target_os = "linux") { 4 } else { 2 } << 30;
const PATIENCE: Duration = Duration::from_secs(120);
/// LibreOffice sets up a new profile and wants to be started again.
const AGAIN: i32 = 81;

pub const RTF: &str = "application/rtf";

/// The group in the registry of LibreOffice, the name and the value. Active
/// content stays on, because without it charts are missing.
const SETTINGS: &[(&str, &str, &str)] = &[
    (SCRIPTING, "DisableMacrosExecution", "true"),
    (SCRIPTING, "DisablePythonRuntime", "true"),
    (SCRIPTING, "DisableOLEAutomation", "true"),
    // Pictures and objects outside of the document, on the web or on this
    // computer. No folder is trusted in a new profile.
    (SCRIPTING, "BlockUntrustedRefererLinks", "true"),
    // Never, which the two programs count differently.
    ("Calc/Content/Update", "Link", "1"),
    ("Writer/Content/Update", "Link", "0"),
];
const SCRIPTING: &str = "Common/Security/Scripting";

/// The program itself. A script or a launcher of a Snap or Flatpak has none
/// beside it. Those cannot read a private temporary folder.
fn program() -> Option<&'static Path> {
    static PROGRAM: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || {
        if cfg!(target_os = "macos") {
            Some("/Applications/LibreOffice.app/Contents/MacOS/soffice".into())
        } else if cfg!(windows) {
            let programs = PathBuf::from(env::var_os("ProgramFiles")?);
            Some(programs.join(r"LibreOffice\program\soffice.exe"))
        } else {
            let link =
                super::archive::find("soffice").or_else(|| super::archive::find("libreoffice"))?;
            Some(
                files::canonicalize(&link)
                    .ok()?
                    .with_file_name("soffice.bin"),
            )
        }
    };
    let program = PROGRAM.get_or_init(|| find().filter(|path: &PathBuf| path.is_file()));
    program.as_deref()
}

/// Looks for the program once and does not start it.
pub fn installed() -> bool {
    program().is_some()
}

/// Whether the pages of a PDF file can be shown.
pub fn poppler() -> bool {
    ["pdfinfo", "pdftoppm"]
        .iter()
        .all(|name| super::archive::find(name).is_some())
}

/// The type of a document that can be converted. `mime` comes from the first
/// bytes, which do not tell a document from any other ZIP or OLE file.
pub fn document(file: &File, mime: &'static str) -> Option<&'static str> {
    if !installed() {
        return None;
    }
    match mime {
        RTF => Some(mime),
        // Without a preview the names in the archive stay.
        "application/zip" if poppler() => office_zip(file),
        "application/msword" | "application/x-ole-storage" => ole(file).ok()?,
        _ if mime.starts_with("application/vnd.oasis.opendocument.")
            || mime.starts_with("application/vnd.openxmlformats-officedocument.") =>
        {
            Some(mime)
        }
        _ => None,
    }
}

fn office_zip(file: &File) -> Option<&'static str> {
    let file = files::reopen(file).ok()?;
    if file.metadata().ok()?.len() > SIZE {
        return None;
    }
    let zip = zip::ZipArchive::new(io::BufReader::new(file)).ok()?;
    zip.index_for_name("[Content_Types].xml")?;
    zip.file_names().find_map(|name| {
        Some(match name.ok()?.split_once('/')?.0 {
            "word" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "xl" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "ppt" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            _ => return None,
        })
    })
}

/// The first names in an OLE file, which can also be an installer or a mail.
fn ole(file: &File) -> io::Result<Option<&'static str>> {
    let mut file = files::reopen(file)?;
    let mut header = [0; 512];
    file.read_exact(&mut header)?;
    // A sector has 512 or 4096 bytes. The header takes the first one.
    let sector = 1 << header[0x1e].clamp(9, 12);
    let directory = u32::from_le_bytes(header[0x30..0x34].try_into().unwrap());
    file.seek(SeekFrom::Start((u64::from(directory) + 1) * sector))?;
    let mut entries = Vec::new();
    file.take(4096).read_to_end(&mut entries)?;
    Ok(entries.as_chunks::<128>().0.iter().find_map(|entry| {
        let name = entry[..64].as_chunks().0.iter();
        let name = name.map(|unit| u16::from_le_bytes(*unit));
        let name: Vec<_> = name.take_while(|unit| *unit != 0).collect();
        Some(match String::from_utf16_lossy(&name).as_str() {
            "WordDocument" => "application/msword",
            "Workbook" | "Book" => "application/vnd.ms-excel",
            "PowerPoint Document" => "application/vnd.ms-powerpoint",
            // A newer document with a password.
            "EncryptedPackage" => "application/x-ole-storage",
            _ => return None,
        })
    }))
}

const FOLDER: &str = "gladterm-office-";

/// A folder for one conversion that other users cannot read. Its name tells
/// which process made it.
fn private_folder(root: &Path) -> io::Result<TempDir> {
    let prefix = format!("{FOLDER}{}-", std::process::id());
    let mut builder = tempfile::Builder::new();
    builder.prefix(&prefix);
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    builder.tempdir_in(root)
}

/// Remove what a process of this user left when it crashed, and what this one
/// could not remove while LibreOffice was still ending. Only for the thread that
/// has the turn.
fn sweep(root: &Path) -> io::Result<()> {
    let recent = recent();
    let in_use = |path: &Path| {
        let mut folders = recent.iter().filter_map(|pdf| pdf.folder.as_ref());
        folders.any(|folder| folder.path() == path)
    };
    for entry in fs::read_dir(root)?.flatten() {
        let name = entry.file_name();
        let maker = name.to_str().and_then(|name| name.strip_prefix(FOLDER));
        let maker = maker.and_then(|name| name.split_once('-')?.0.parse().ok());
        // This does not follow a link.
        let Some((pid, info)) = maker.and_then(|pid: u32| Some((pid, entry.metadata().ok()?)))
        else {
            continue;
        };
        #[cfg(unix)]
        if std::os::unix::fs::MetadataExt::uid(&info) != rustix::process::geteuid().as_raw() {
            continue;
        }
        let path = entry.path();
        let needed = if pid == std::process::id() {
            in_use(&path)
        } else {
            Processes::new().exists(pid)
        };
        if info.is_dir() && !needed {
            let _ = fs::remove_dir_all(path);
        }
    }
    Ok(())
}

type Version = (u64, u64, u64, Option<std::time::SystemTime>);

fn version(meta: &Metadata) -> Version {
    (meta.dev(), meta.ino(), meta.len(), meta.modified().ok())
}

/// A converted document. Dropping it deletes the PDF file.
#[derive(Debug)]
pub struct Pdf {
    pub file: File,
    of: Version,
    /// Linux can read a deleted file.
    folder: Option<TempDir>,
}

/// PDF files that a view still has.
static RECENT: Mutex<Vec<Weak<Pdf>>> = Mutex::new(Vec::new());
/// One conversion at a time, because each needs much memory.
static TURN: Mutex<()> = Mutex::new(());
static ENDING: AtomicBool = AtomicBool::new(false);

fn stopped() -> bool {
    process::load_canceled() || ENDING.load(Ordering::Relaxed)
}

/// None while another thread has it.
fn turn() -> Option<MutexGuard<'static, ()>> {
    match TURN.try_lock() {
        Ok(turn) => Some(turn),
        Err(TryLockError::Poisoned(turn)) => Some(turn.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

fn recent() -> Vec<Arc<Pdf>> {
    let mut recent = RECENT.lock().unwrap();
    recent.retain(|pdf| pdf.strong_count() > 0);
    recent.iter().filter_map(Weak::upgrade).collect()
}

/// Before this process ends, which does not close the views.
pub fn clean() {
    ENDING.store(true, Ordering::Relaxed);
    // LibreOffice would make its folder again. A slow disk can delay the end.
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut last = turn();
    while last.is_none() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
        last = turn();
    }
    for pdf in recent() {
        if let Some(folder) = &pdf.folder {
            let _ = fs::remove_dir_all(folder.path());
        }
    }
    if last.is_some() {
        let _ = sweep(&env::temp_dir());
    }
}

/// Convert a document, or use the PDF file that a view still has.
pub fn convert(file: &File) -> io::Result<Arc<Pdf>> {
    let of = version(&file.info()?);
    let _turn = loop {
        let turn = turn();
        // The view before this one can have converted the same document.
        if let Some(pdf) = recent().into_iter().find(|pdf| pdf.of == of) {
            return Ok(pdf);
        }
        if stopped() {
            return Err(ErrorKind::Interrupted.into());
        }
        match turn {
            Some(turn) => break turn,
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    let root = env::temp_dir();
    let _ = sweep(&root);
    let folder = private_folder(&root)?;
    let work = folder.path().join("work");
    let pdf = run(file, folder.path(), &work);
    // Not later, when the user closes the view.
    let _ = fs::remove_dir_all(work);
    let pdf = Arc::new(Pdf {
        file: pdf?,
        of,
        folder: (!cfg!(target_os = "linux")).then_some(folder),
    });
    RECENT.lock().unwrap().push(Arc::downgrade(&pdf));
    Ok(pdf)
}

/// The PDF file goes into `folder` and everything else into `work`.
fn run(file: &File, folder: &Path, work: &Path) -> io::Result<File> {
    // Under this name no lock file can appear beside the original.
    fs::create_dir(work)?;
    let document = work.join("document");
    copy(file, &document)?;
    let user = work.join("profile").join("user");
    fs::create_dir_all(&user)?;
    fs::write(user.join("registrymodifications.xcu"), settings())?;
    let profile = Url::from_file_path(work.join("profile"))
        .map_err(|()| io::Error::from(ErrorKind::InvalidInput))?;
    // The fonts of the user, and the list of them that is slow to make.
    #[cfg(target_os = "linux")]
    if let Some(home) = env::home_dir() {
        for name in [
            ".fonts",
            ".local/share/fonts",
            ".config/fontconfig",
            ".cache/fontconfig",
        ] {
            let link = work.join(name);
            fs::create_dir_all(link.parent().unwrap())?;
            std::os::unix::fs::symlink(home.join(name), link)?;
        }
    }
    let mut cmd = preview::command(program().ok_or(ErrorKind::NotFound)?);
    cmd.arg(format!("-env:UserInstallation={profile}"))
        .args(["--headless", "--norestore", "--nolockcheck", "--nodefault"])
        .args(["--nologo", "--convert-to", "pdf", "--outdir"])
        .args([folder, &document])
        .current_dir(work)
        .env("HOME", work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for name in ["TMPDIR", "TEMP", "TMP"] {
        cmd.env(name, work);
    }
    #[cfg(unix)]
    limit_files(&mut cmd);
    process::kill_with_parent(&mut cmd);
    process::limit_memory(&mut cmd, MEMORY);
    let mut status = Group::spawn(&mut cmd, Some(MEMORY))?.wait(PATIENCE, stopped)?;
    if status.code() == Some(AGAIN) {
        status = Group::spawn(&mut cmd, Some(MEMORY))?.wait(PATIENCE, stopped)?;
    }
    // It can end well without a result.
    let pdf = File::open(folder.join("document.pdf"));
    match pdf {
        Ok(pdf) if status.success() => {
            if pdf.metadata()?.len() > OUTPUT {
                return Err(ErrorKind::FileTooLarge.into());
            }
            Ok(pdf)
        }
        _ => Err(ErrorKind::InvalidData.into()),
    }
}

fn copy(file: &File, to: &Path) -> io::Result<()> {
    let mut from = files::reopen(file)?;
    let mut to = File::create_new(to)?;
    let mut size = 0;
    loop {
        if stopped() {
            return Err(ErrorKind::Interrupted.into());
        }
        let count = io::copy(&mut (&mut from).take(1 << 20), &mut to)?;
        size += count;
        if size > SIZE {
            return Err(ErrorKind::FileTooLarge.into());
        }
        if count == 0 {
            return Ok(());
        }
    }
}

fn settings() -> String {
    let mut text = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><oor:items xmlns:oor="http://openoffice.org/2001/registry">"#,
    );
    for (group, name, value) in SETTINGS {
        text += &format!(
            r#"<item oor:path="/org.openoffice.Office.{group}"><prop oor:name="{name}" oor:op="fuse"><value>{value}</value></prop></item>"#
        );
    }
    text + "</oor:items>"
}

/// Let the kernel stop a file that grows without an end.
#[cfg(unix)]
fn limit_files(cmd: &mut std::process::Command) {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: only a system call that changes this child runs after fork.
    unsafe {
        cmd.pre_exec(|| {
            let limit = libc::rlimit {
                rlim_cur: OUTPUT,
                rlim_max: OUTPUT,
            };
            match libc::setrlimit(libc::RLIMIT_FSIZE, &limit) {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        });
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{io::Write as _, net::TcpListener};
    use tempfile::NamedTempFile;

    const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

    // The file of `tempfile()` is locked on Windows and has no path on macOS,
    // so nothing could open it again.
    fn zipped(parts: &[(&str, &str)]) -> NamedTempFile {
        let mut zip = zip::ZipWriter::new(NamedTempFile::new().unwrap());
        for (name, text) in parts {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file(*name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap()
    }

    /// A text with a picture from this address.
    pub fn text_document(picture: &str) -> NamedTempFile {
        const NAMES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;
        zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            (
                "content.xml",
                &format!(
                    r#"<office:document-content {NAMES} office:version="1.3"><office:body><office:text><text:p>Hello<draw:frame svg:width="2cm" svg:height="2cm" text:anchor-type="as-char"><draw:image xlink:href="{picture}" xlink:type="simple"/></draw:frame></text:p></office:text></office:body></office:document-content>"#
                ),
            ),
            (
                "META-INF/manifest.xml",
                r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
            ),
        ])
    }

    #[test]
    fn only_a_zip_with_the_parts_of_a_document_is_one() {
        let types = ("[Content_Types].xml", "");
        // Python libraries write the document last.
        let word = [types, ("_rels/.rels", ""), ("docProps/core.xml", "")];
        let word = [&word[..], &[("word/document.xml", "")]].concat();
        assert_eq!(office_zip(zipped(&word).as_file()), Some(WORD));
        assert_eq!(office_zip(zipped(&word[1..]).as_file()), None);
        assert_eq!(
            office_zip(zipped(&[types, ("lib/word/a", "")]).as_file()),
            None
        );
    }

    #[test]
    fn an_ole_file_is_known_by_the_names_in_its_directory() {
        let kind = |name: &str| {
            let mut bytes = vec![0; 512 + 2 * 512];
            bytes[0x1e] = 9;
            bytes[0x30] = 1;
            for (at, unit) in name.encode_utf16().enumerate() {
                bytes[1024 + 128 + 2 * at..][..2].copy_from_slice(&unit.to_le_bytes());
            }
            let mut file = NamedTempFile::new().unwrap();
            file.write_all(&bytes).unwrap();
            ole(file.as_file()).unwrap()
        };
        assert_eq!(kind("WordDocument"), Some("application/msword"));
        assert_eq!(kind("Workbook"), Some("application/vnd.ms-excel"));
        assert_eq!(kind("EncryptedPackage"), Some("application/x-ole-storage"));
        assert_eq!(kind("__properties_version1.0"), None);
    }

    #[test]
    fn only_folders_that_nothing_uses_are_removed() {
        let root = tempfile::tempdir().unwrap();
        let own = private_folder(root.path()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = own.path().metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        let kept = own.path().to_owned();
        let pdf = Arc::new(Pdf {
            file: tempfile::tempfile().unwrap(),
            of: (0, 0, 0, None),
            folder: Some(own),
        });
        RECENT.lock().unwrap().push(Arc::downgrade(&pdf));
        let locked_before = private_folder(root.path()).unwrap().keep();
        let mut ended = std::process::Command::new(env::current_exe().unwrap())
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        ended.wait().unwrap();
        let name = format!("{FOLDER}{}", ended.id());
        let left = root.path().join(format!("{name}-a"));
        fs::create_dir_all(left.join("work")).unwrap();
        let others = [
            root.path().join(&name),
            root.path().join("gladterm-office-x-a"),
        ];
        for other in &others {
            fs::create_dir(other).unwrap();
        }
        #[cfg(unix)]
        let link = root.path().join(format!("{name}-b"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(&others[0], &link).unwrap();
        sweep(root.path()).unwrap();
        assert!(!left.exists() && !locked_before.exists() && kept.exists());
        assert!(others.iter().all(|path| path.exists()));
        #[cfg(unix)]
        assert!(link.is_symlink());
    }

    #[test]
    fn views_of_the_same_document_share_one_conversion() {
        if !installed() {
            return;
        }
        let document = text_document("Pictures/none.png");
        let pdfs = thread::scope(|scope| {
            let views = [(); 3].map(|()| scope.spawn(|| convert(document.as_file()).unwrap()));
            views.map(|view| view.join().unwrap())
        });
        assert!(pdfs.iter().all(|pdf| Arc::ptr_eq(pdf, &pdfs[0])));
        // Only the PDF file is left of the folder.
        if let Some(folder) = &pdfs[0].folder {
            assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn a_document_becomes_a_pdf_file_without_a_request_to_the_network() {
        if !installed() {
            return;
        }
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let address = format!("http://{}/a.png", server.local_addr().unwrap());
        let document = text_document(&address);
        let pdf = convert(document.as_file()).unwrap();
        let mut start = [0; 5];
        files::reopen(&pdf.file)
            .unwrap()
            .read_exact(&mut start)
            .unwrap();
        assert_eq!(&start, b"%PDF-");
        assert_eq!(server.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        // Another page of the same version needs no new conversion.
        assert!(Arc::ptr_eq(&pdf, &convert(document.as_file()).unwrap()));
    }

    #[test]
    fn a_damaged_document_is_an_error_and_a_canceled_one_ends_at_once() {
        if !installed() {
            return;
        }
        let damaged = zipped(&[("[Content_Types].xml", ""), ("word/document.xml", "")]);
        assert_eq!(
            convert(damaged.as_file()).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        let canceled = Arc::new(AtomicBool::new(false));
        let flag = canceled.clone();
        let load = thread::spawn(move || {
            process::cancelable(flag, || {
                convert(text_document("Pictures/none.png").as_file())
            })
        });
        thread::sleep(Duration::from_millis(100));
        canceled.store(true, Ordering::Relaxed);
        assert_eq!(
            load.join().unwrap().unwrap_err().kind(),
            ErrorKind::Interrupted
        );
    }
}
