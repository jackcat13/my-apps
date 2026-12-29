//! Which keys the player's keyboard has where. The camera moves with the four keys under the left
//! hand wherever a layout puts them, so it reads positions (`KeyCode`); a shortcut is the letter
//! printed on the key, so it reads what was [`Typed`]. [`Layout`] only names the camera's keys on
//! screen: ZQSD on a French keyboard, WASD on the others.

use bevy::input::InputSystems;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

/// The letters pressed this frame, in lower case. `ButtonInput<Key>` is no use for this: letting go
/// of `Shift` before the letter leaves the capital held for good.
#[derive(Resource, Debug, Default)]
pub(crate) struct Typed(Vec<char>);

impl Typed {
    pub(crate) fn has(&self, letter: char) -> bool {
        self.0.contains(&letter)
    }
}

/// How the keyboard is laid out, as far as naming the camera's keys goes.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Layout {
    #[default]
    Qwerty,
    Azerty,
}

impl Layout {
    /// A first guess from the system's language (`fr-FR`, `en_US.UTF-8`…), until a key is pressed
    /// that tells: France and Belgium type on AZERTY, Canada and Switzerland don't.
    pub(crate) fn of_locale(locale: &str) -> Self {
        let mut parts = locale.split(['-', '_', '.', '@']);
        let language = parts.next().unwrap_or_default().to_lowercase();
        let regions: Vec<String> = parts.map(str::to_uppercase).collect();
        let is_in = |region: &str| regions.iter().any(|part| part == region);
        let french = language == "fr" && !is_in("CA") && !is_in("CH");
        if french || is_in("BE") {
            Self::Azerty
        } else {
            Self::Qwerty
        }
    }

    /// The layout that types `letter` with the key at `position`, for the keys that differ.
    fn typing(position: KeyCode, letter: char) -> Option<Self> {
        match (position, letter) {
            (KeyCode::KeyW, 'z')
            | (KeyCode::KeyA, 'q')
            | (KeyCode::KeyQ, 'a')
            | (KeyCode::KeyZ, 'w')
            | (KeyCode::Semicolon, 'm') => Some(Self::Azerty),
            (KeyCode::KeyW, 'w')
            | (KeyCode::KeyA, 'a')
            | (KeyCode::KeyQ, 'q')
            | (KeyCode::KeyM, 'm') => Some(Self::Qwerty),
            _ => None,
        }
    }

    /// The keys that move the camera, as printed on the keyboard.
    pub(crate) const fn camera_keys(self) -> &'static str {
        match self {
            Self::Qwerty => "WASD",
            Self::Azerty => "ZQSD",
        }
    }
}

/// Reads the keyboard, in every state.
#[derive(Debug, Default)]
pub struct KeysPlugin;

impl Plugin for KeysPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Typed>()
            .init_resource::<Layout>()
            .add_systems(PreUpdate, read_letters.after(InputSystems));
    }
}

fn read_letters(
    mut presses: MessageReader<KeyboardInput>,
    mut typed: ResMut<Typed>,
    mut layout: ResMut<Layout>,
) {
    typed.0.clear();
    for press in presses.read() {
        if !press.state.is_pressed() || press.repeat {
            continue;
        }
        let Some(letter) = letter(&press.logical_key, press.key_code) else {
            continue;
        };
        typed.0.push(letter);
        if let Some(told) = Layout::typing(press.key_code, letter) {
            layout.set_if_neq(told);
        }
    }
}

/// The letter a key types, in lower case. On a keyboard that types no Latin letters (Russian,
/// Greek), the one its position has on a US keyboard, which those also print.
fn letter(key: &Key, position: KeyCode) -> Option<char> {
    let Key::Character(typed) = key else {
        return None;
    };
    let typed = typed.chars().next()?;
    if typed.is_ascii() {
        return typed
            .is_ascii_alphabetic()
            .then(|| typed.to_ascii_lowercase());
    }
    LATIN
        .iter()
        .find_map(|&(code, letter)| (code == position).then_some(letter))
}

/// The letters the game's shortcuts use, where a US keyboard has them.
const LATIN: [(KeyCode, char); 10] = [
    (KeyCode::KeyB, 'b'),
    (KeyCode::KeyF, 'f'),
    (KeyCode::KeyH, 'h'),
    (KeyCode::KeyI, 'i'),
    (KeyCode::KeyL, 'l'),
    (KeyCode::KeyM, 'm'),
    (KeyCode::KeyO, 'o'),
    (KeyCode::KeyP, 'p'),
    (KeyCode::KeyT, 't'),
    (KeyCode::KeyV, 'v'),
];

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{LATIN, Layout, Typed};
    use crate::control;
    use crate::testing::{press, whole_game};

    #[test]
    fn the_system_language_guesses_the_layout() {
        for french in ["fr-FR", "fr_FR.UTF-8", "fr", "nl-BE", "fr-Latn-FR"] {
            assert_eq!(Layout::of_locale(french), Layout::Azerty, "{french}");
        }
        for other in ["en-US", "en_GB.UTF-8", "fr-CA", "fr-CH", "de-DE", "C", ""] {
            assert_eq!(Layout::of_locale(other), Layout::Qwerty, "{other}");
        }
    }

    #[test]
    fn typing_a_letter_tells_the_layout_whatever_the_system_said() {
        let mut app = whole_game(0);
        for (position, typed, layout) in [
            (KeyCode::KeyW, "z", Layout::Azerty),
            (KeyCode::KeyV, "v", Layout::Azerty),
            (KeyCode::KeyA, "A", Layout::Qwerty),
            (KeyCode::Semicolon, "m", Layout::Azerty),
        ] {
            press(&mut app, position, typed);
            assert_eq!(*app.world().resource::<Layout>(), layout, "{typed}");
        }
    }

    #[test]
    fn a_letter_counts_once_by_what_it_types_not_where_it_is() {
        let mut app = whole_game(0);
        let has = |app: &App, letter| app.world().resource::<Typed>().has(letter);

        press(&mut app, KeyCode::Semicolon, "M");
        assert!(has(&app, 'm'));
        app.update();
        assert!(!has(&app, 'm'));

        press(&mut app, KeyCode::KeyM, ",");
        assert!(!has(&app, 'm'));
        press(&mut app, KeyCode::KeyV, "м");
        assert!(has(&app, 'v'), "a Russian keyboard's V key");
    }

    #[test]
    fn every_shortcut_can_be_pressed_on_a_keyboard_with_no_latin_letters() {
        for (letter, does) in control::shortcuts() {
            assert!(LATIN.iter().any(|&(_, latin)| latin == letter), "{does}");
        }
    }
}
