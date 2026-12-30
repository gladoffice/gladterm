//! Stand-in for every program of GladTerm in tests of the Windows packages. It
//! knows only what the installer and its test use. Never publish it.
use std::{
    env, fs, io,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio, exit},
    thread::sleep,
    time::Duration,
};

const DETACHED_PROCESS: u32 = 0x8;

fn wait(done: impl Fn() -> bool) -> bool {
    (0..100).any(|_| {
        sleep(Duration::from_millis(100));
        done()
    })
}

fn main() -> io::Result<()> {
    let program = env::current_exe()?;
    let name = program.file_stem().unwrap().to_string_lossy().into_owned();
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let state = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("GladTerm");
    fs::create_dir_all(&state)?;
    let sessions = state.join("placeholder-sessions");
    let stop = state.join("placeholder-stop");
    let list = || fs::read_to_string(&sessions).unwrap_or_default();
    match (name.as_str(), args.as_slice()) {
        ("gladtermd", _) => {
            fs::write(&sessions, "1\n2\n")?;
            while !stop.exists() {
                sleep(Duration::from_millis(50));
            }
            fs::remove_file(&sessions)?;
            fs::remove_file(&stop)?;
        }
        ("gladterm", ["--version" | "--help"]) => println!("GladTerm {name} placeholder"),
        ("gladterm", ["list"]) => {
            for id in list().lines() {
                println!("{id} pid 1 running detached");
            }
        }
        ("gladterm", ["close", id]) => {
            let left: Vec<_> = list()
                .lines()
                .filter(|s| s != id)
                .map(str::to_owned)
                .collect();
            fs::write(&sessions, left.join("\n"))?;
        }
        ("gladterm", ["stop"]) => {
            if !list().is_empty() {
                eprintln!("Close every session first.");
                exit(1);
            }
            fs::write(&stop, "")?;
            exit(!wait(|| !stop.exists()) as i32);
        }
        ("gladterm", ["--internal-end-sessions", folder]) => {
            let own = program.parent().unwrap().canonicalize()?;
            // Setup runs its own copy, so only the folder of the service matters.
            println!("{} for {folder}", own.display());
            fs::write(&sessions, "")?;
            fs::write(&stop, "")?;
            exit(!wait(|| !stop.exists()) as i32);
        }
        ("gladterm", ["fail"]) => {
            eprintln!("A placeholder error.");
            exit(1);
        }
        ("gladterm", _) => {
            // Show the test which folder and arguments arrived.
            fs::write(state.join("placeholder-arguments"), args.join("\n"))?;
            if !sessions.exists() {
                Command::new(program.with_file_name("gladtermd.exe"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(DETACHED_PROCESS)
                    .spawn()?;
                exit(!wait(|| sessions.exists()) as i32);
            }
        }
        _ => println!("{name} is a placeholder."),
    }
    Ok(())
}
