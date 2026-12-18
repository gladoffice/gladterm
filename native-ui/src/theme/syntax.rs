//! Store token roles independently of the palette so changing colors needs no parse.
use super::{Color, Theme};
use gpui::{Hsla, rgb};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Keyword,
    Function,
    Type,
    String,
    Number,
    Comment,
    Property,
    Fixed(u32),
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyntaxTheme {
    #[default]
    FollowInterface,
    Classic,
    Sky,
    Orchid,
    Ember,
    ForestGreen,
}

impl SyntaxTheme {
    pub const ALL: [Self; 6] = [
        Self::FollowInterface,
        Self::Classic,
        Self::Sky,
        Self::Orchid,
        Self::Ember,
        Self::ForestGreen,
    ];

    pub fn palette(self, theme: &Theme) -> Palette {
        // Keywords, functions, types, strings, numbers, comments and properties.
        let mut colors = match self {
            Self::FollowInterface | Self::Classic => [
                0xd4adff, 0x88c8ff, 0x72e0ce, 0xb9df91, 0xffc18c, 0x91a3ba, 0xffdd9d,
            ],
            Self::Sky => [
                0x79baff, 0xffda8c, 0x6ee5da, 0x9fe5bc, 0xd7b5ff, 0x8daac8, 0xa2d9ff,
            ],
            Self::Orchid => [
                0xf8a1db, 0xc3acff, 0x85e4f4, 0xf6d58c, 0xff9fa7, 0xa99bbf, 0x99dbcd,
            ],
            Self::Ember => [
                0xff967e, 0xffcb73, 0x98d9cd, 0xbadf92, 0xfab0e0, 0xb5a6a0, 0x9dceff,
            ],
            Self::ForestGreen => [
                0x86dec1, 0xbdec8d, 0xffd77f, 0x92d6ff, 0xf0ac9b, 0x92b2a1, 0xd8baff,
            ],
        }
        .map(Color);
        if self == Self::FollowInterface && theme.accent != Theme::default().accent {
            colors = colors.map(|color| color.mix(theme.accent, 22));
        }
        Palette(colors)
    }
}

#[derive(Clone, Copy)]
pub struct Palette([Color; 7]);

impl Palette {
    pub fn color(&self, ink: Ink) -> Color {
        self.0[match ink {
            Ink::Keyword => 0,
            Ink::Function => 1,
            Ink::Type => 2,
            Ink::String => 3,
            Ink::Number => 4,
            Ink::Comment => 5,
            Ink::Property => 6,
            Ink::Fixed(value) => return Color(value),
        }]
    }

    pub fn paint(&self, ink: Ink, light: bool) -> Hsla {
        let mut color = Hsla::from(rgb(self.color(ink).0));
        if light {
            color.l = 0.25;
        }
        color
    }
}
