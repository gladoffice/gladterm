//! Sounds of macOS.
use crate::sound::{Source, player::failed};
use anyhow::{Result, ensure};
use async_channel::{Receiver, Sender};
use gpui::{App, Task};
use objc2::{AnyThread, rc::Retained};
use objc2_app_kit::NSSound;
use objc2_foundation::{NSData, NSString};
use std::{cell::RefCell, ffi::c_void, ptr, time::Duration};

thread_local! {
    /// The last sound, which must live while it plays.
    static PLAYING: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) };
}

pub fn play(source: Source, _: &App) -> Task<Result<()>> {
    let sound = match &source {
        Source::Builtin(bytes) => {
            NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(bytes))
        }
        Source::File(path) => NSSound::initWithContentsOfFile_byReference(
            NSSound::alloc(),
            &NSString::from_str(&path.to_string_lossy()),
            true,
        ),
    };
    let started = sound.as_ref().is_some_and(|sound| sound.play());
    if let Some(old) = PLAYING.replace(sound) {
        old.stop();
    }
    Task::ready(started.then_some(()).ok_or_else(|| source.broken()))
}

#[repr(C)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

/// The start of an `AudioQueueBuffer`.
#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    size: u32,
}

type Queue = *mut c_void;
type Done = unsafe extern "C" fn(user: *mut c_void, queue: Queue, buffer: *mut Buffer);

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(
        format: *const Format,
        done: Done,
        user: *mut c_void,
        run_loop: *const c_void,
        mode: *const c_void,
        flags: u32,
        queue: *mut Queue,
    ) -> i32;
    fn AudioQueueAllocateBuffer(queue: Queue, size: u32, buffer: *mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(
        queue: Queue,
        buffer: *mut Buffer,
        packets: u32,
        descriptions: *const c_void,
    ) -> i32;
    fn AudioQueueStart(queue: Queue, at: *const c_void) -> i32;
    fn AudioQueueDispose(queue: Queue, at_once: u8) -> i32;
}

/// `kAudioFormatLinearPCM`.
const PCM: u32 = u32::from_be_bytes(*b"lpcm");
/// Signed and packed integers in the byte order of the computer.
const SIGNED_PACKED: u32 = 4 | 8;
const BUFFERS: usize = 4;

/// A buffer of the queue that nobody else uses at the moment.
struct Free(*mut Buffer);
// SAFETY: any thread may fill a buffer that the queue does not play.
unsafe impl Send for Free {}

/// Plays 16-bit sound. Dropping it ends the sound at once.
pub struct Output {
    queue: Queue,
    free: Receiver<Free>,
    /// The queue returns its buffers here until it is disposed.
    done: Box<Sender<Free>>,
    /// Frames in one buffer.
    frames: u64,
    channels: usize,
    started: bool,
}
// SAFETY: the functions of audio queues work on any thread.
unsafe impl Send for Output {}

/// The queue calls this on a thread of its own.
unsafe extern "C" fn done(user: *mut c_void, _: Queue, buffer: *mut Buffer) {
    // SAFETY: the sender lives until the queue is disposed.
    let free = unsafe { &*user.cast::<Sender<Free>>() };
    let _ = free.try_send(Free(buffer));
}

impl Output {
    /// Later parts must not be longer than 50 ms.
    pub fn open(rate: u32, channels: u16) -> Result<Self> {
        let frame = 2 * u32::from(channels);
        let format = Format {
            rate: rate.into(),
            id: PCM,
            flags: SIGNED_PACKED,
            bytes_per_packet: frame,
            frames_per_packet: 1,
            bytes_per_frame: frame,
            channels: channels.into(),
            bits: 16,
            reserved: 0,
        };
        let (sender, free) = async_channel::bounded(BUFFERS);
        let mut output = Self {
            queue: ptr::null_mut(),
            free,
            done: Box::new(sender),
            frames: u64::from(rate / 20),
            channels: channels.into(),
            started: false,
        };
        let user = (&raw const *output.done).cast_mut().cast();
        // SAFETY: the format and the place of the result live during the call,
        // and the sender lives as long as the queue.
        let status = unsafe {
            AudioQueueNewOutput(
                &raw const format,
                done,
                user,
                ptr::null(),
                ptr::null(),
                0,
                &raw mut output.queue,
            )
        };
        ensure!(status == 0 && !output.queue.is_null(), failed());
        for _ in 0..BUFFERS {
            let mut buffer = ptr::null_mut();
            // SAFETY: the queue exists and owns the new buffer.
            let status = unsafe {
                AudioQueueAllocateBuffer(output.queue, rate / 20 * frame, &raw mut buffer)
            };
            ensure!(status == 0 && !buffer.is_null(), failed());
            let _ = output.done.try_send(Free(buffer));
        }
        Ok(output)
    }

    /// Waits until most of the sound before was heard.
    pub async fn write(&mut self, sound: &[i16]) -> Result<()> {
        let buffer = self.free.recv().await?;
        // SAFETY: the queue does not use this buffer, and the sound fits.
        let status = unsafe {
            ensure!(
                size_of_val(sound) <= (*buffer.0).capacity as usize,
                failed()
            );
            ptr::copy_nonoverlapping(sound.as_ptr(), (*buffer.0).data.cast(), sound.len());
            (*buffer.0).size = size_of_val(sound) as u32;
            AudioQueueEnqueueBuffer(self.queue, buffer.0, 0, ptr::null())
        };
        ensure!(status == 0, failed());
        if !self.started {
            // SAFETY: the queue exists.
            ensure!(
                unsafe { AudioQueueStart(self.queue, ptr::null()) } == 0,
                failed()
            );
            self.started = true;
        }
        Ok(())
    }

    /// Frames that were written but not heard yet.
    pub fn waiting(&self) -> u64 {
        (BUFFERS - self.free.len().min(BUFFERS)) as u64 * self.frames
    }

    /// Waits for the rest of the sound.
    pub async fn end(self) -> Result<()> {
        for _ in 0..BUFFERS {
            self.free.recv().await?;
        }
        // The device still plays what it took from the last buffer.
        async_io::Timer::after(Duration::from_millis(100)).await;
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if !self.queue.is_null() {
            // SAFETY: the queue exists and is not used again.
            unsafe { AudioQueueDispose(self.queue, 1) };
        }
    }
}
