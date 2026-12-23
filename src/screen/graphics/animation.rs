//! Frames of Kitty pictures. The service keeps what a program sent and the time.
//! The window puts the pixels together. No timer runs here.
use super::{Args, Graphics, MAX_DATA, WORK};
use crate::terminal::{Animation, Moment, Play, Step};
use base64::prelude::*;
use std::{rc::Rc, time::Instant};

/// Changes of the frames of one picture.
const STEPS: usize = 1024;
const GAP: u32 = 40;

pub(super) struct Motion {
    pub steps: Vec<(u64, Rc<String>)>,
    /// What all steps cost the window.
    pub work: usize,
    /// Everything but the steps.
    state: Animation,
    /// All rounds that a program asked for.
    loops: Option<u32>,
    since: Instant,
}

impl Motion {
    fn new(key: u64) -> Self {
        Self {
            steps: Vec::new(),
            work: 0,
            state: Animation {
                key,
                // The first frame has no time of its own until a program sets it.
                gaps: vec![0],
                ..Default::default()
            },
            loops: None,
            since: Instant::now(),
        }
    }

    pub fn frames(&self) -> usize {
        self.state.gaps.len()
    }

    fn now(&self) -> Moment {
        let passed = self.since.elapsed().as_millis() as u64;
        self.state.at(self.state.elapsed.saturating_add(passed))
    }

    /// Start the clock at the current frame, before a change that would
    /// otherwise also affect the time that already passed.
    fn settle(&mut self) {
        let now = self.now();
        self.state.frame = now.frame;
        self.state.elapsed = now.elapsed;
        self.state.loops = now.loops;
        self.state.version += 1;
        self.since = Instant::now();
    }

    pub fn view(&self) -> Animation {
        let passed = self.since.elapsed().as_millis() as u64;
        Animation {
            steps: self.steps.iter().map(|(key, _)| *key).collect(),
            elapsed: self.state.elapsed.saturating_add(passed),
            ..self.state.clone()
        }
    }
}

/// Zero means that the program left it out. Below zero, the frame is skipped.
fn gap(args: &Args) -> Option<u32> {
    match args.int("z") {
        0 => None,
        z => Some(z.max(0) as u32),
    }
}

impl Graphics {
    fn motion(&mut self, index: usize) -> &mut Motion {
        let picture = &mut self.files[index];
        let motion = picture
            .motion
            .get_or_insert_with(|| Motion::new(picture.key).into());
        motion.settle();
        motion
    }

    /// Remember a step unless there is no room for it. Other pictures may go
    /// for it, so this returns the new index.
    fn step(&mut self, index: usize, step: Step, data: &str) -> Result<usize, &'static str> {
        let picture = &self.files[index];
        let (key, side) = (
            picture.key,
            picture.width as usize * picture.height as usize,
        );
        let steps = picture.motion.as_ref().map_or(0, |m| m.steps.len());
        let text = serde_json::to_string(&step).map_err(|_| "EINVAL:frame")? + "\n" + data;
        let adds = matches!(step, Step::Draw { frame, .. } if frame == picture.frames());
        let pixels = side * (picture.frames() + usize::from(adds));
        let work = picture.work() + step.work(side, picture.frames());
        if steps == STEPS
            || picture.bytes() + text.len() > MAX_DATA
            || pixels > crate::sixel::MAX_PIXELS
            || work > WORK
        {
            return Err("ENOSPC:frames");
        }
        self.serial += 1;
        let step = (self.serial, Rc::new(text));
        let motion = self.motion(index);
        motion.steps.push(step);
        motion.work = work;
        if adds {
            motion.state.gaps.push(GAP);
        }
        self.fit(key);
        self.files
            .iter()
            .position(|f| f.key == key)
            .ok_or("ENOENT:image")
    }

    /// Returns the number of the frame, counted from one.
    pub(super) fn frame(&mut self, args: &Args, data: &[u8]) -> Result<u32, &'static str> {
        let index = self.find(args).ok_or("ENOENT:image")?;
        let pixels = super::load(args, data)?;
        let picture = &self.files[index];
        let count = picture.frames();
        let at = (args.num("x"), args.num("y"));
        if u64::from(at.0) + u64::from(pixels.width) > picture.width.into()
            || u64::from(at.1) + u64::from(pixels.height) > picture.height.into()
        {
            return Err("EINVAL:bounds");
        }
        let frame = match args.num("r") as usize {
            0 => count,
            n => (n - 1).min(count),
        };
        let base = (args.num("c") as usize).checked_sub(1);
        if base.is_some_and(|base| base >= count) {
            return Err("ENOENT:frame");
        }
        let step = Step::Draw {
            frame,
            base,
            color: args.num("Y"),
            at,
            format: pixels.format,
            size: (pixels.width, pixels.height),
            replace: args.num("X") == 1,
        };
        let index = self.step(index, step, &BASE64_STANDARD.encode(pixels.data))?;
        if let Some(gap) = gap(args) {
            self.motion(index).state.gaps[frame] = gap;
        }
        Ok(frame as u32 + 1)
    }

    pub(super) fn compose(&mut self, args: &Args) -> Result<(), &'static str> {
        let index = self.find(args).ok_or("ENOENT:image")?;
        let picture = &self.files[index];
        let frame = |key| {
            let n = (args.num(key) as usize).checked_sub(1);
            n.filter(|n| *n < picture.frames()).ok_or("ENOENT:frame")
        };
        let (from, to) = (frame("r")?, frame("c")?);
        let or = |key, full| match args.num(key) {
            0 => full,
            n => n,
        };
        let (w, h) = (or("w", picture.width), or("h", picture.height));
        let source = (args.num("X"), args.num("Y"));
        let at = (args.num("x"), args.num("y"));
        let inside = |(x, y): (u32, u32)| {
            u64::from(x) + u64::from(w) <= picture.width.into()
                && u64::from(y) + u64::from(h) <= picture.height.into()
        };
        if !inside(source) || !inside(at) {
            return Err("EINVAL:bounds");
        }
        if from == to && source.0.abs_diff(at.0) < w && source.1.abs_diff(at.1) < h {
            return Err("EINVAL:overlap");
        }
        let step = Step::Copy {
            from,
            to,
            source,
            at,
            size: (w, h),
            replace: args.num("C") == 1,
        };
        self.step(index, step, "").map(|_| ())
    }

    pub(super) fn control(&mut self, args: &Args) -> Result<(), &'static str> {
        let index = self.find(args).ok_or("ENOENT:image")?;
        let frame = |key| (args.num(key) as usize).checked_sub(1);
        let motion = self.motion(index);
        let state = &mut motion.state;
        if let Some(gap) = gap(args)
            && let Some(slot) = frame("r").and_then(|n| state.gaps.get_mut(n))
        {
            *slot = gap;
        }
        if let Some(n) = frame("c").filter(|n| *n < state.gaps.len()) {
            (state.frame, state.elapsed) = (n, 0);
        }
        if let Some(loops) = args.num("v").checked_sub(1) {
            motion.loops = (loops > 0).then_some(loops);
            state.loops = motion.loops;
        }
        let play = match args.num("s") {
            1 => {
                state.loops = motion.loops;
                Play::Stopped
            }
            2 => Play::Loading,
            3 => Play::Looping,
            _ => return Ok(()),
        };
        if state.play == Play::Stopped {
            state.elapsed = 0;
        }
        state.play = play;
        Ok(())
    }

    /// `d=f` removes one frame. Without any other, `d=F` removes the picture.
    pub(super) fn remove_frame(&mut self, args: &Args, whole: bool) {
        let Some(index) = self.find(args) else {
            return;
        };
        let count = self.files[index].frames();
        let frame = (args.num("r").max(1) as usize).min(count) - 1;
        if count == 1 {
            if whole {
                let key = self.files[index].key;
                self.forget(key);
            }
        } else if let Ok(index) = self.step(index, Step::Remove { frame }, "")
            && let Some(motion) = &mut self.files[index].motion
        {
            let state = &mut motion.state;
            state.gaps.remove(frame);
            if state.frame > frame || state.frame == state.gaps.len() {
                state.frame -= 1;
            }
        }
    }
}
