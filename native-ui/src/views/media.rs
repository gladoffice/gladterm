//! Static previews rendered from the file opened by the project browser.
use super::image::{Picture, from_bytes};
use crate::{
    i18n::{msg, tr},
    platform::preview,
};
use std::{fs::File, io::ErrorKind};

const INPUT: &str = "/proc/self/fd/0";
const MAX_PNG: usize = 16 * 1024 * 1024;

enum Format {
    Pdf,
    Font,
    Video(&'static str),
}

fn format(mime: &str) -> Option<Format> {
    Some(match mime {
        "application/pdf" => Format::Pdf,
        "application/font-sfnt" | "application/font-woff" => Format::Font,
        "video/mp4" | "video/x-m4v" | "video/quicktime" => Format::Video("mov"),
        "video/webm" | "video/x-matroska" => Format::Video("matroska"),
        "video/x-msvideo" => Format::Video("avi"),
        "video/x-ms-wmv" => Format::Video("asf"),
        "video/mpeg" => Format::Video("mpeg,mpegvideo"),
        "video/x-flv" => Format::Video("flv"),
        _ => return None,
    })
}

pub(super) fn supports(mime: &str) -> bool {
    format(mime).is_some()
}

fn failed() -> String {
    tr("Cannot render this preview. Check the file or open it in another app.").into()
}

fn run(file: &File, program: &str, args: &[&str], limit: usize) -> Result<Vec<u8>, String> {
    let output = preview::run(file, program, args, limit).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            let package = match program {
                "magick" => "ImageMagick",
                "pdfinfo" | "pdftoppm" => "Poppler",
                _ => "FFmpeg",
            };
            msg("Install {} to preview this file.", &[&package])
        } else {
            failed()
        }
    })?;
    if output.is_empty() {
        return Err(failed());
    }
    Ok(output)
}

pub(super) fn render(file: &File, mime: &str, page: usize) -> Result<(Picture, usize), String> {
    let (png, pages) = match format(mime).ok_or_else(failed)? {
        Format::Pdf => pdf(file, page)?,
        Format::Font => (font(file)?, 1),
        Format::Video(demuxers) => (first_frame(file, demuxers)?, 1),
    };
    Ok((from_bytes(&png), pages))
}

fn pdf(file: &File, page: usize) -> Result<(Vec<u8>, usize), String> {
    let info = run(file, "pdfinfo", &[INPUT], 256 * 1024)?;
    let pages = String::from_utf8_lossy(&info)
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("Pages:")?.trim().parse().ok())
        .filter(|pages| (1..=*pages).contains(&page))
        .ok_or_else(failed)?;
    let png = run(
        file,
        "pdftoppm",
        &[
            "-scale-to",
            "1536",
            "-f",
            &page.to_string(),
            "-singlefile",
            "-png",
            INPUT,
        ],
        MAX_PNG,
    )?;
    Ok((png, pages))
}

fn first_frame(file: &File, demuxers: &str) -> Result<Vec<u8>, String> {
    // Restrict both the container and the input protocol. A playlist must
    // never open another file or a network URL.
    run(
        file,
        "ffmpeg",
        &[
            "-nostdin",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "fd",
            "-format_whitelist",
            demuxers,
            "-i",
            "fd:",
            "-map",
            "0:V:0",
            "-frames:v",
            "1",
            "-vf",
            r"scale=min(1536\,iw):min(1536\,ih):force_original_aspect_ratio=decrease",
            "-threads",
            "1",
            "-c:v",
            "png",
            "-f",
            "image2pipe",
            "pipe:1",
        ],
        MAX_PNG,
    )
}

fn font(file: &File) -> Result<Vec<u8>, String> {
    run(
        file,
        "magick",
        &[
            "-limit",
            "thread",
            "1",
            "-limit",
            "disk",
            "0",
            "-font",
            INPUT,
            "-background",
            "#f6f7fb",
            "-fill",
            "#1d293b",
            "-pointsize",
            "140",
            "label:Aa Bb Cc 0123",
            "-pointsize",
            "46",
            "-interline-spacing",
            "15",
            "label:ABCDEFGHIJKLMNOPQRSTUVWXYZ\nabcdefghijklmnopqrstuvwxyz\n0123456789  !? @# $ & * ( )",
            "-append",
            "-bordercolor",
            "#f6f7fb",
            "-border",
            "55",
            "png24:-",
        ],
        MAX_PNG,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn previewing_a_two_color_movie_shows_its_first_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("movie.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                r"color=red:s=32x24:r=1:d=2,drawbox=color=blue:t=fill:enable=gte(n\,1)",
                "-threads",
                "1",
                "-c:v",
                "mpeg4",
            ])
            .arg(&path)
            .status();
        if matches!(&status, Err(e) if e.kind() == ErrorKind::NotFound) {
            return;
        }
        assert!(status.unwrap().success());
        let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
        let Some(Format::Video(demuxers)) = format(mime) else {
            panic!("Unexpected video type {mime}");
        };
        let png = first_frame(&File::open(&path).unwrap(), demuxers).unwrap();
        let pixels = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(pixels.dimensions(), (32, 24));
        assert!(
            pixels
                .pixels()
                .all(|p| p[0] > 245 && p[1] < 10 && p[2] < 10)
        );
        // Even a playlist disguised as the selected movie cannot load it.
        let list = dir.path().join("list.mp4");
        fs::write(&list, "ffconcat version 1.0\nfile movie.mp4\n").unwrap();
        assert!(render(&File::open(list).unwrap(), mime, 1).is_err());
    }
}
