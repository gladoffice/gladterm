//! Sounds of Windows, which plays WAV files.
use crate::sound::{Source, player::failed};
use anyhow::{Result, ensure};
use gpui::{App, AppContext as _, Task};
use std::{ptr, time::Duration};
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT,
    WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose, waveOutOpen,
    waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};
use windows_core::{HSTRING, PCWSTR, PSTR};

/// A sound that still plays gives way to the new one.
pub fn play(source: Source, cx: &App) -> Task<Result<()>> {
    cx.background_spawn(async move {
        let flags = SND_ASYNC | SND_NODEFAULT;
        let started = match &source {
            // SAFETY: the bytes are a whole WAV file and live as long as the program.
            Source::Builtin(bytes) => {
                unsafe { PlaySoundW(PCWSTR(bytes.as_ptr().cast()), None, flags | SND_MEMORY) }
                    .as_bool()
            }
            // SAFETY: the name ends with a zero and lives during the call.
            Source::File(path) => {
                unsafe { PlaySoundW(&HSTRING::from(path.as_path()), None, flags | SND_FILENAME) }
                    .as_bool()
            }
        };
        started.then_some(()).ok_or_else(|| source.broken())
    })
}

const HEADER: u32 = size_of::<WAVEHDR>() as u32;

/// Some sound that Windows plays. Neither part may move until it is done.
struct Block {
    header: Box<WAVEHDR>,
    sound: Vec<i16>,
}

impl Block {
    /// Windows returned the sound, or never had it.
    fn done(&self) -> bool {
        // SAFETY: the header is valid. Windows sets the flags on another thread.
        let flags = unsafe { ptr::read_volatile(&raw const *self.header) }.dwFlags;
        self.sound.is_empty() || flags & WHDR_DONE != 0
    }
}

/// Plays 16-bit sound. Dropping it ends the sound at once.
pub struct Output {
    device: HWAVEOUT,
    /// Windows plays them in turn.
    blocks: [Block; 4],
    next: usize,
    channels: usize,
}
// SAFETY: the functions of the device work on any thread, and the blocks belong
// to this value.
unsafe impl Send for Output {}

impl Output {
    pub fn open(rate: u32, channels: u16) -> Result<Self> {
        let frame = 2 * channels;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(frame),
            nBlockAlign: frame,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = HWAVEOUT::default();
        // SAFETY: both places live during the call. Nothing is called back.
        let status = unsafe {
            waveOutOpen(
                Some(&raw mut device),
                WAVE_MAPPER,
                &raw const format,
                None,
                None,
                CALLBACK_NULL,
            )
        };
        ensure!(status == 0, failed());
        Ok(Self {
            device,
            blocks: std::array::from_fn(|_| Block {
                header: Box::default(),
                sound: Vec::new(),
            }),
            next: 0,
            channels: channels.into(),
        })
    }

    /// Waits until most of the sound before was heard.
    pub async fn write(&mut self, sound: &[i16]) -> Result<()> {
        let next = self.next;
        self.wait(next).await;
        self.clear(next);
        let block = &mut self.blocks[next];
        block.sound.extend(sound);
        *block.header = WAVEHDR {
            lpData: PSTR(block.sound.as_mut_ptr().cast()),
            dwBufferLength: size_of_val(sound) as u32,
            ..WAVEHDR::default()
        };
        let header = &raw mut *block.header;
        // SAFETY: the block stays in its place until Windows returns it.
        let status = unsafe {
            match waveOutPrepareHeader(self.device, header, HEADER) {
                0 => waveOutWrite(self.device, header, HEADER),
                error => error,
            }
        };
        if status != 0 {
            self.clear(next);
            return Err(failed());
        }
        self.next = (next + 1) % self.blocks.len();
        Ok(())
    }

    async fn wait(&mut self, block: usize) {
        while !self.blocks[block].done() {
            async_io::Timer::after(Duration::from_millis(10)).await;
        }
    }

    /// Take back a block that Windows does not play.
    fn clear(&mut self, block: usize) {
        let block = &mut self.blocks[block];
        if !block.sound.is_empty() {
            // SAFETY: Windows is done with the block or never got it.
            unsafe { waveOutUnprepareHeader(self.device, &raw mut *block.header, HEADER) };
            block.sound.clear();
        }
    }

    /// Frames that were written but not heard yet.
    pub fn waiting(&self) -> u64 {
        let waiting = self.blocks.iter().filter(|block| !block.done());
        waiting
            .map(|block| (block.sound.len() / self.channels) as u64)
            .sum()
    }

    /// Waits for the rest of the sound.
    pub async fn end(mut self) -> Result<()> {
        for block in 0..self.blocks.len() {
            self.wait(block).await;
        }
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the device is open. After the reset it plays no block.
        unsafe { waveOutReset(self.device) };
        for block in 0..self.blocks.len() {
            self.clear(block);
        }
        // SAFETY: every block came back, and the device is not used again.
        unsafe { waveOutClose(self.device) };
    }
}
