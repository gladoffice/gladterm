//! Jobs of Windows collect a program and everything it starts.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
                JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
                QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
            },
            Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
            },
        },
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
    },
    core::BOOL,
};

fn check(result: BOOL) -> io::Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub struct Job(OwnedHandle);

impl Job {
    /// A service started inside can always leave if it asks for that.
    pub fn new(limits: u32) -> io::Result<Self> {
        let mut record = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        record.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK | limits;
        // SAFETY: the new job has no name and is ours. The record has the size
        // and type of its class.
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self(OwnedHandle::from_raw_handle(job));
            check(SetInformationJobObject(
                job.handle(),
                JobObjectExtendedLimitInformation,
                (&raw const record).cast(),
                size_of_val(&record) as u32,
            ))?;
            Ok(job)
        }
    }

    pub fn handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }

    /// The caller keeps the process open.
    #[allow(dead_code)]
    pub fn add(&self, process: HANDLE) -> io::Result<()> {
        // SAFETY: the job is open. A bad process is only an error.
        check(unsafe { AssignProcessToJobObject(self.handle(), process) })
    }

    /// The running programs.
    fn members(&self) -> Vec<u32> {
        // The header has two 32-bit counters.
        let mut list = vec![0usize; 1025];
        // SAFETY: the system writes at most the given size.
        let result = unsafe {
            QueryInformationJobObject(
                self.handle(),
                JobObjectBasicProcessIdList,
                list.as_mut_ptr().cast(),
                size_of_val(&list[..]) as u32,
                null_mut(),
            )
        };
        if result == 0 {
            return Vec::new();
        }
        let count = (list[0] >> 32).min(list.len() - 1);
        list[1..=count].iter().map(|pid| *pid as u32).collect()
    }

    /// End what is left, such as a server without a console. Programs with a
    /// window of their own stay, because they can hold unsaved work.
    pub fn end(&self) {
        // A program can start another one in the meantime.
        for _ in 0..3 {
            let members = self.members();
            if members.is_empty() {
                return;
            }
            let keep = with_windows(&members);
            if keep.is_empty() {
                // SAFETY: the job handle stays open.
                unsafe { TerminateJobObject(self.handle(), 1) };
                return;
            }
            for pid in members.iter().filter(|pid| !keep.contains(pid)) {
                self.kill_member(*pid);
            }
        }
    }

    /// A member can have ended since the list was made, and its number can
    /// belong to another program. The open handle keeps the number.
    fn kill_member(&self, pid: u32) {
        let Some(process) = open(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION) else {
            return;
        };
        let mut member = 0;
        // SAFETY: both handles are open and the answer has the right type.
        unsafe {
            if IsProcessInJob(process.as_raw_handle(), self.handle(), &mut member) != 0
                && member != 0
            {
                TerminateProcess(process.as_raw_handle(), 1);
            }
        }
    }
}

pub fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: a new handle belongs to us.
    unsafe {
        let process = OpenProcess(access, 0, pid);
        (!process.is_null()).then(|| OwnedHandle::from_raw_handle(process))
    }
}

/// By the number alone. `Job::end` checks an older list.
#[allow(dead_code)]
pub fn kill(pid: u32) {
    if let Some(process) = open(pid, PROCESS_TERMINATE) {
        // SAFETY: the handle is open.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) };
    }
}

/// Those of the processes that show a window, with what they started.
fn with_windows(pids: &[u32]) -> Vec<u32> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0;
        // SAFETY: the caller passes its vector, which nobody else uses.
        unsafe {
            if IsWindowVisible(window) != 0 {
                GetWindowThreadProcessId(window, &mut pid);
                (&mut *(found as *mut Vec<u32>)).push(pid);
            }
        }
        1
    }
    let mut found: Vec<u32> = Vec::new();
    // SAFETY: the vector lives until the call returns.
    unsafe { EnumWindows(Some(visit), (&raw mut found) as LPARAM) };
    found.retain(|pid| pids.contains(pid));
    let table = snapshot();
    let mut next = 0;
    while let Some(parent) = found.get(next).copied() {
        next += 1;
        for entry in table.iter().filter(|entry| entry.parent == parent) {
            if pids.contains(&entry.pid) && !found.contains(&entry.pid) {
                found.push(entry.pid);
            }
        }
    }
    found
}

pub struct Entry {
    pub pid: u32,
    pub parent: u32,
    #[allow(dead_code)]
    pub name: String,
}

/// All processes.
pub fn snapshot() -> Vec<Entry> {
    let mut entries = Vec::new();
    // SAFETY: the new handle is ours. The record tells its size.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return entries;
        }
        let handle = OwnedHandle::from_raw_handle(handle);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(handle.as_raw_handle(), &mut entry);
        while more != 0 {
            let name = &entry.szExeFile;
            let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            entries.push(Entry {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&name[..len]).to_lowercase(),
            });
            more = Process32NextW(handle.as_raw_handle(), &mut entry);
        }
    }
    entries
}
