//! The system ends a job with its last handle, which only this process has.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
    sync::OnceLock,
};
use tokio::process::{Child, Command};
use windows_sys::Win32::System::{
    Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent},
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    },
    Threading::CREATE_NEW_PROCESS_GROUP,
};

fn job() -> io::Result<OwnedHandle> {
    // SAFETY: the new job is ours. The record has the size and type of its class.
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(job);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

pub fn spawn(cmd: &mut Command) -> io::Result<Child> {
    static JOB: OnceLock<OwnedHandle> = OnceLock::new();
    let job = match JOB.get() {
        Some(job) => job,
        None => {
            let new = job()?;
            JOB.get_or_init(|| new)
        }
    };
    let mut child = cmd.spawn()?;
    let process = child.raw_handle().unwrap_or_default();
    // SAFETY: both handles are open.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
        let error = io::Error::last_os_error();
        // Without a job the agent must already have exited.
        if child.try_wait()?.is_none() {
            child.start_kill()?;
            return Err(error);
        }
    }
    Ok(child)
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

/// Ask a program from `in_group` to end by itself.
#[allow(dead_code)]
pub fn ask_to_end(pid: u32) {
    // SAFETY: the call has no pointers. An error means that it has ended.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) };
}
