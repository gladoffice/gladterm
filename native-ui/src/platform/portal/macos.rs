//! Screenshots and colors with the tools of macOS. The system asks for the
//! screen recording permission. Call these only for a user action.
use super::files;
use anyhow::{Context as _, Result, ensure};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
use std::{path::PathBuf, process::Command};

/// Let the user select an area or a window, then save the picture to `folder`.
/// None means that the user canceled.
pub async fn screenshot(folder: &str) -> Result<Option<PathBuf>> {
    let (file, path) = files::new_screenshot(folder)?;
    let status = Command::new("/usr/sbin/screencapture")
        .args(["-i", "-x", "-t", "png"])
        .arg(file.path())
        .status()?;
    // A canceled selection leaves the file empty. Its exit status varies.
    if file.path().metadata()?.len() == 0 {
        return Ok(None);
    }
    ensure!(status.success(), "The desktop returned no picture.");
    file.persist_noclobber(&path)?;
    Ok(Some(path))
}

/// Let the user pick one pixel. The result is 0xRRGGBB.
pub async fn pick_color() -> Result<Option<u32>> {
    let (sender, picked) = async_channel::bounded(1);
    DispatchQueue::main().exec_async(move || {
        let sampler = NSColorSampler::new();
        // The handler keeps the sampler alive until the user decides.
        let own = sampler.clone();
        let handler = RcBlock::new(move |color: *mut NSColor| {
            let _ = &own;
            // SAFETY: the system passes a live color, or null after a cancel.
            let _ = sender.try_send(unsafe { color.as_ref() }.map(rgb));
        });
        // SAFETY: this runs on the main thread, as AppKit requires.
        unsafe { sampler.showSamplerWithSelectionHandler(&handler) };
    });
    picked
        .recv()
        .await?
        .map(|color| color.context("The desktop returned no color."))
        .transpose()
}

fn rgb(color: &NSColor) -> Option<u32> {
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let channels = [
        color.redComponent(),
        color.greenComponent(),
        color.blueComponent(),
    ];
    Some(channels.iter().fold(0, |color, c| {
        color << 8 | (c.clamp(0., 1.) * 255.).round() as u32
    }))
}

#[test]
fn a_color_is_converted_to_srgb() {
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(1., 0.5, 0., 1.);
    assert_eq!(rgb(&color), Some(0xff8000));
}
