use async_io::Async;
use rustix::event::kqueue::{Event, EventFilter, EventFlags, VnodeEvents, kevent, kqueue};
use std::{
    fs::File,
    io,
    os::fd::{AsRawFd, OwnedFd},
    ptr::null_mut,
    time::Duration,
};

pub struct Watcher {
    queue: Async<OwnedFd>,
    // The queue drops its event when the file closes.
    _file: File,
}

impl Watcher {
    pub fn new(file: &File) -> io::Result<Self> {
        let file = file.try_clone()?;
        let queue = kqueue()?;
        let watch = Event::new(
            EventFilter::Vnode {
                vnode: file.as_raw_fd(),
                flags: VnodeEvents::WRITE
                    | VnodeEvents::EXTEND
                    | VnodeEvents::ATTRIBUTES
                    | VnodeEvents::RENAME
                    | VnodeEvents::DELETE,
            },
            EventFlags::ADD | EventFlags::CLEAR,
            null_mut(),
        );
        // SAFETY: the file stays open as long as the queue.
        unsafe { kevent(&queue, &[watch], &mut [] as &mut [Event], None)? };
        Ok(Self {
            // A queue has no blocking mode to change.
            queue: Async::new_nonblocking(queue)?,
            _file: file,
        })
    }

    /// Wait until the file was written, moved or deleted since the last call.
    pub async fn changed(&mut self) -> io::Result<()> {
        while !self.take()? {
            self.queue.readable().await?;
        }
        Ok(())
    }

    fn take(&self) -> io::Result<bool> {
        let mut events = Vec::with_capacity(1);
        // SAFETY: this only takes events and the file is still open.
        let found = unsafe {
            kevent(
                self.queue.get_ref(),
                &[],
                rustix::buffer::spare_capacity(&mut events),
                Some(Duration::ZERO),
            )?
        };
        Ok(found > 0)
    }
}
