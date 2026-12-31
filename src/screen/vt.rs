//! What GladTerm needs from a terminal engine. The code above it is the same for
//! every engine and compiled once for each, so nothing dispatches per command.
use super::{Replies, Size};
use std::{io, ops::Range};

/// How a program chose a color: not at all, by number or directly.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paint(u32);

pub enum Ink {
    Default,
    Index(u8),
    Rgb([u8; 3]),
}

impl Paint {
    pub fn index(i: u8) -> Self {
        Self(1 << 24 | u32::from(i))
    }
    pub fn rgb([r, g, b]: [u8; 3]) -> Self {
        Self(u32::from_be_bytes([2, r, g, b]))
    }
    pub fn ink(self) -> Ink {
        match self.0.to_be_bytes() {
            [1, _, _, i] => Ink::Index(i),
            [2, r, g, b] => Ink::Rgb([r, g, b]),
            _ => Ink::Default,
        }
    }
    /// The value alone. Cells of pictures keep numbers in their colors.
    pub fn number(self) -> u32 {
        self.0 & 0xff_ffff
    }
}

/// Bits of `Cell::style`. The kind of underline is the number in `CSI 4:n m`.
pub mod style {
    pub const BOLD: u16 = 1;
    pub const ITALIC: u16 = 2;
    pub const DIM: u16 = 4;
    pub const INVERSE: u16 = 16;
    pub const HIDDEN: u16 = 32;
    pub const STRIKE: u16 = 64;
    pub const UNDERLINE: u16 = 7 << 8;
}

/// One cell of a row. native/ghostty.c fills the same record.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    /// Zero for a cell without text.
    pub ch: u32,
    pub fg: Paint,
    pub bg: Paint,
    pub under: Paint,
    /// Combining marks: where they start in the row and how many.
    pub mark: u32,
    pub marks: u16,
    pub style: u16,
    /// The number of a link of this row, from one.
    pub link: u16,
    /// Zero for the rest of a wide character.
    pub width: u8,
    pub reserved: u8,
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<Cell>() == 28 && offset_of!(Cell, ch) == 0 && offset_of!(Cell, fg) == 4);
    assert!(offset_of!(Cell, bg) == 8 && offset_of!(Cell, under) == 12);
    assert!(offset_of!(Cell, mark) == 16 && offset_of!(Cell, marks) == 20);
    assert!(offset_of!(Cell, style) == 22 && offset_of!(Cell, link) == 24);
    assert!(offset_of!(Cell, width) == 26);
};

impl Cell {
    pub fn ch(&self) -> char {
        match self.ch {
            0 => ' ',
            ch => char::from_u32(ch).unwrap_or(' '),
        }
    }
    /// Whether the cell looks and reads like one that nobody wrote to.
    pub fn is_blank(&self) -> bool {
        matches!(self.ch, 0 | 9 | 32)
            && self.width == 1
            && (self.marks, self.link, self.under) == (0, 0, Paint::default())
    }
    pub fn has(&self, style: u16) -> bool {
        self.style & style != 0
    }
}

#[derive(Default)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub marks: Vec<char>,
    pub links: Vec<String>,
    /// The line goes on in the next row.
    pub wraps: bool,
}

impl Row {
    pub fn clear(&mut self) {
        self.cells.clear();
        self.marks.clear();
        self.links.clear();
        self.wraps = false;
    }

    pub fn marks(&self, cell: &Cell) -> &[char] {
        let start = cell.mark as usize;
        &self.marks[start..start + usize::from(cell.marks)]
    }
}

/// Reading the grid. Lines count from the top of the screen and are negative in
/// the history.
pub trait Grid {
    fn size(&self) -> Size;
    fn history(&self) -> usize;
    fn offset(&self) -> usize;
    /// Column and line.
    fn cursor(&self) -> (usize, i32);
    /// The next character starts a new row.
    fn wrap_pending(&self) -> bool;
    fn alternate(&self) -> bool;
    fn wraps(&self, line: i32) -> bool;
    /// Visit rows from top to bottom until `visit` says false.
    fn rows(&self, lines: Range<i32>, visit: &mut dyn FnMut(i32, &Row) -> bool);
}

pub enum Shape {
    Block,
    Underline,
    Beam,
}

/// The cells of one row of a picture.
pub struct Strip {
    pub line: i32,
    pub x: usize,
    pub cols: usize,
    pub id: u32,
    pub row: u32,
    /// Keep the background of the cells instead of taking that of the cursor.
    pub keep: bool,
}

pub trait Vt: Grid + Sized {
    /// Follows one row while others scroll.
    type Mark;
    /// Clears the primary screen and moves its text to the history.
    const CLEAR: &[u8];

    fn open(size: Size, replies: Replies) -> io::Result<Self>;
    /// Output of this size comes. Only a hint for the allocation.
    fn reserve(&mut self, _data: &[u8]) {}
    fn mark(&mut self, line: i32) -> Self::Mark;
    /// Where the row is now. Most rows are at `from` or not far above.
    fn find(&self, mark: &Self::Mark, from: i32) -> Option<i32>;
    /// Parse text or one complete command. Returns a mark for the row that was
    /// at `line`, and where it is now if this screen still has it.
    fn write(&mut self, data: &[u8], line: i32) -> (Self::Mark, Option<i32>);
    fn resize(&mut self, size: Size) -> io::Result<()>;
    /// Move rows from the top of the primary screen to the history, with empty
    /// ones at the bottom. The cursor stays in its line or goes to the top row.
    fn raise(&mut self, rows: u16);
    fn scroll(&mut self, delta: i32);
    fn clear_history(&mut self) -> io::Result<()>;
    /// Give memory back that an idle terminal does not need.
    fn compact(&mut self) -> bool;
    /// Whether this private mode is set.
    fn mode(&self, number: u16) -> bool;
    fn inserts(&self) -> bool;
    /// Drop all modes of the Kitty keyboard protocol, on both screens.
    fn forget_keyboard(&mut self);
    /// Flags of the Kitty keyboard protocol.
    fn keyboard(&self) -> u8;
    /// Nothing until a program chooses one, and whether it blinks.
    fn cursor_style(&self) -> (Option<Shape>, bool);
    /// A color that a program replaced: 0 to 255, text, background, cursor.
    fn color(&self, index: usize) -> Option<[u8; 3]>;
    /// A command has changed colors.
    fn recolored(&mut self) {}
    /// Undo what `CLEAR` did to the cursor.
    fn move_to(&mut self, _cursor: (usize, i32)) {}
    fn draw(&mut self, strip: Strip);
    /// Remove cells of SIXEL pictures from this column on.
    fn crop(&mut self, cols: usize);
}

/// Reverse index, insert line and scroll down carry the bottom row to the top.
/// They never change the history.
pub fn moves_down(command: &[u8]) -> bool {
    match command {
        [27, b'M'] => true,
        [27, b'[', params @ .., b'L' | b'T'] => !params.iter().any(u8::is_ascii_alphabetic),
        _ => false,
    }
}
