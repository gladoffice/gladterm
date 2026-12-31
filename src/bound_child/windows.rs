//! Two jobs hold an agent. One has everything it starts, so that its helper can
//! end that when it leaves. The system closes the other one, which has only the
//! agent, even if somebody kills the helper. The rest of the agent then ends
//! with the terminal, whose own job has all of it. Neither job ends a program
//! just because it was started in there: it can have a window with unsaved work.
#[path = "../job.rs"]
mod job;

use job::Job;
use std::{io, sync::OnceLock};
use tokio::process::{Child, Command};
use windows_sys::Win32::System::{
    Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent},
    JobObjects::{JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK},
    Threading::CREATE_NEW_PROCESS_GROUP,
};

struct Jobs {
    everything: Job,
    agents: Job,
}

static JOBS: OnceLock<Jobs> = OnceLock::new();

fn jobs() -> io::Result<&'static Jobs> {
    if let Some(jobs) = JOBS.get() {
        return Ok(jobs);
    }
    let new = Jobs {
        everything: Job::new(0)?,
        // What an agent starts is only in the jobs around this one.
        agents: Job::new(
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        )?,
    };
    Ok(JOBS.get_or_init(|| new))
}

pub fn spawn(cmd: &mut Command) -> io::Result<Child> {
    let jobs = jobs()?;
    let mut child = cmd.spawn()?;
    let process = child.raw_handle().unwrap_or_default();
    // The inner job must come last.
    let added = jobs
        .everything
        .add(process)
        .and_then(|()| jobs.agents.add(process));
    // Without the jobs the agent must already have exited.
    if let Err(error) = added
        && child.try_wait()?.is_none()
    {
        child.start_kill()?;
        return Err(error);
    }
    Ok(child)
}

/// End what the agents of this helper left behind, except programs with windows.
pub fn end_rest() {
    if let Some(jobs) = JOBS.get() {
        jobs.everything.end();
    }
}

/// Windows needs no second process.
pub fn guarded() -> bool {
    false
}

/// Let the user's Ctrl+C reach only the program in the foreground.
#[allow(dead_code)]
pub fn in_group(cmd: &mut Command, foreground: bool) {
    if foreground {
        gladterm_control::ignore_interrupts();
    } else {
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
}

/// Wait for the exit of a program from `in_group`. Nothing on Windows stops it like Ctrl+Z.
pub async fn wait(tui: &mut Child) -> io::Result<std::process::ExitStatus> {
    tui.wait().await
}

/// Ask a program from `in_group` to end by itself.
#[allow(dead_code)]
pub fn ask_to_end(pid: u32) {
    // SAFETY: the call has no pointers. An error means that it has ended.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) };
}
