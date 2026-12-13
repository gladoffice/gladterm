//! Exercise the very same Screen implementations as gladtermd. A PTY can merge
//! writes, so this test forces the split points directly at Screen::advance.
use crate::screen::{Engine, Frame, Size};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

fn replay(engine: Engine, size: Size, data: &[u8], chunk: usize) -> (Vec<Frame>, VecDeque<u8>) {
    let (mut screen, replies) = engine.open(size).unwrap();
    for piece in data.chunks(chunk) {
        screen.advance(piece);
    }
    screen.flush();
    let mut frames = vec![screen.frame(1, None).unwrap()];
    // Include all retrievable history, not just its row count.
    while frames.last().unwrap().offset < frames[0].history {
        let before = screen.offset();
        screen.scroll(i32::from(size.1));
        assert!(screen.offset() > before);
        frames.push(screen.frame(1, None).unwrap());
    }
    assert!(!replies.overflow.get());
    (frames, replies.queue.borrow().clone())
}

#[test]
#[ignore = "set ALACRITTY_REF to the packaged tests/ref directory"]
fn recording_frames_and_replies_survive_fixed_chunk_sizes() {
    let root = PathBuf::from(std::env::var_os("ALACRITTY_REF").unwrap());
    let mut count = 0;
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_dir() {
            continue;
        }
        let size: serde_json::Value =
            serde_json::from_slice(&fs::read(path.join("size.json")).unwrap()).unwrap();
        let size = Size(
            size["columns"].as_u64().unwrap() as u16,
            size["screen_lines"].as_u64().unwrap() as u16,
        );
        let data = fs::read(path.join("alacritty.recording")).unwrap();
        for (name, engine) in [("A", Engine::Alacritty), ("G", Engine::Ghostty)] {
            let (frames, replies) = replay(engine, size, &data, usize::MAX);
            for chunk in [1, 7, 128, 4096] {
                let (split, output) = replay(engine, size, &data, chunk);
                assert!(frames == split, "{name} {path:?} frames, chunk={chunk}");
                assert_eq!(replies, output, "{name} {path:?} replies, chunk={chunk}");
            }
        }
        count += 1;
    }
    assert_eq!(count, 45);
}
