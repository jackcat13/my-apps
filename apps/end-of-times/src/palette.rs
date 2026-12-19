//! The art's palette (`tools/art-rig/palette.hex`) as Bevy colours, by the names
//! `tools/art-rig/eot/palette.py` gives them. Every colour the UI or a gizmo draws comes from
//! here, so it sits with the baked sprites: a test holds each one to `palette.hex`. Only the
//! entries something draws with are listed.

use bevy::prelude::Color;

pub(crate) const VOID: Color = Color::srgb_u8(0x06, 0x05, 0x0a);
pub(crate) const VOID2: Color = Color::srgb_u8(0x0e, 0x0b, 0x16);
pub(crate) const PURPLE0: Color = Color::srgb_u8(0x16, 0x12, 0x24);
pub(crate) const PURPLE1: Color = Color::srgb_u8(0x20, 0x1b, 0x33);
pub(crate) const PURPLE2: Color = Color::srgb_u8(0x2c, 0x26, 0x45);
pub(crate) const PURPLE3: Color = Color::srgb_u8(0x3b, 0x34, 0x59);
pub(crate) const PURPLE5: Color = Color::srgb_u8(0x65, 0x5c, 0x8a);
pub(crate) const PURPLE6: Color = Color::srgb_u8(0x84, 0x7a, 0xa8);
pub(crate) const EARTH0: Color = Color::srgb_u8(0x1c, 0x17, 0x18);
pub(crate) const EARTH1: Color = Color::srgb_u8(0x2b, 0x22, 0x20);
pub(crate) const MOSS2: Color = Color::srgb_u8(0x4b, 0x54, 0x3b);
pub(crate) const EMBER0: Color = Color::srgb_u8(0x4a, 0x15, 0x10);
pub(crate) const EMBER1: Color = Color::srgb_u8(0x7d, 0x23, 0x16);
pub(crate) const EMBER2: Color = Color::srgb_u8(0xb8, 0x3d, 0x1b);
pub(crate) const EMBER4: Color = Color::srgb_u8(0xff, 0xaa, 0x3b);
pub(crate) const EMBER5: Color = Color::srgb_u8(0xff, 0xf0, 0xad);
pub(crate) const ESSENCE3: Color = Color::srgb_u8(0xeb, 0x94, 0xff);

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{
        EARTH0, EARTH1, EMBER0, EMBER1, EMBER2, EMBER4, EMBER5, ESSENCE3, MOSS2, PURPLE0, PURPLE1,
        PURPLE2, PURPLE3, PURPLE5, PURPLE6, VOID, VOID2,
    };

    #[test]
    fn every_colour_is_one_of_the_arts() {
        let palette: Vec<Color> = include_str!("../tools/art-rig/palette.hex")
            .lines()
            .filter_map(|line| Srgba::hex(line.trim()).ok())
            .map(Color::from)
            .collect();
        assert_eq!(palette.len(), 28, "palette.hex lists 28 colours");
        let used = [
            VOID, VOID2, PURPLE0, PURPLE1, PURPLE2, PURPLE3, PURPLE5, PURPLE6, EARTH0, EARTH1,
            MOSS2, EMBER0, EMBER1, EMBER2, EMBER4, EMBER5, ESSENCE3,
        ];
        for colour in used {
            assert!(palette.contains(&colour), "{colour:?} is off the palette");
        }
    }
}
