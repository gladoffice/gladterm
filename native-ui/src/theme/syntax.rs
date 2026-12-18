//! Store token roles independently of the palette so changing colors needs no parse.
use super::Color;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub keyword: Color,
    pub function: Color,
    pub r#type: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
    pub property: Color,
}
impl Palette {
    pub fn paint(self, ink: Ink, light: bool) -> Hsla {
        let c = match ink {
            Ink::Keyword => self.keyword,
            Ink::Function => self.function,
            Ink::Type => self.r#type,
            Ink::String => self.string,
            Ink::Number => self.number,
            Ink::Comment => self.comment,
            Ink::Property => self.property,
            Ink::Fixed(value) => {
                let mut color = Hsla::from(rgb(value));
                if light {
                    color.l = 0.25;
                }
                return color;
            }
        };
        rgb(c.0).into()
    }
}
