//! The settings: a panel over the run or the main menu that lists every control. `Esc` opens it in
//! a run once there is nothing left to cancel or deselect (`control.rs`), and the menu's button
//! opens it there (`menu.rs`); `Esc` or its own button closes it. The run is paused while it is
//! open: the virtual clock everything in it goes by stands still.

use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use crate::control;
use crate::keys::Layout;
use crate::menu::{BUTTON_OUTLINE, PIXEL_FONT, TEXT_SIZE, UI_PX, font_at, spawn_button, text};
use crate::palette::{EMBER4, EMBER5, PURPLE1, PURPLE3, PURPLE5, PURPLE6, VOID};
use crate::run::AppState;

/// Over everything else on screen.
const LAYER: GlobalZIndex = GlobalZIndex(10);
/// How dark the scene behind goes.
const BACKDROP_ALPHA: f32 = 0.6;
const PADDING: f32 = 12.0 * UI_PX;
const SECTION_GAP: f32 = 12.0 * UI_PX;
const ROW_GAP: f32 = 4.0 * UI_PX;
const BORDER: f32 = UI_PX;
/// Twice the text's size, so its pixels stay on the grid.
const TITLE_SIZE: f32 = 2.0 * TEXT_SIZE;
/// Wide enough for the longest key (`WASD / ARROWS`) and a gap.
const KEYS_WIDTH: f32 = 120.0 * UI_PX;

/// Whether the settings are showing.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum SettingsMenu {
    #[default]
    Closed,
    Open,
}

/// The button that closes the settings.
#[derive(Component, Debug)]
struct CloseButton;

/// The line naming the keys that move the camera, which depend on the keyboard.
#[derive(Component, Debug)]
struct CameraKeys;

/// Owns the settings panel, and the pause behind it.
#[derive(Debug, Default)]
pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<SettingsMenu>()
            .add_systems(
                OnEnter(SettingsMenu::Open),
                (spawn_settings, pause.run_if(in_state(AppState::InRun))),
            )
            .add_systems(OnExit(SettingsMenu::Open), resume)
            .add_systems(
                Update,
                (close_on_escape, name_camera_keys).run_if(in_state(SettingsMenu::Open)),
            )
            .add_observer(on_close);
    }
}

fn pause(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

fn resume(mut time: ResMut<Time<Virtual>>) {
    time.unpause();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn close_on_escape(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<NextState<SettingsMenu>>) {
    if keys.just_pressed(KeyCode::Escape) {
        settings.set(SettingsMenu::Closed);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "On<E> is a Bevy SystemParam (observer trigger); taken by value, not by reference"
)]
fn on_close(
    event: On<Activate>,
    buttons: Query<(), With<CloseButton>>,
    mut settings: ResMut<NextState<SettingsMenu>>,
) {
    if buttons.contains(event.entity) {
        settings.set(SettingsMenu::Closed);
    }
}

/// What moves the camera on this keyboard.
fn camera_keys(layout: Layout) -> String {
    format!("{} / ARROWS", layout.camera_keys())
}

/// Typing a letter can show the keyboard isn't the one first guessed.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn name_camera_keys(layout: Res<Layout>, mut lines: Query<&mut Text, With<CameraKeys>>) {
    for mut line in &mut lines {
        line.set_if_neq(Text::new(camera_keys(*layout)));
    }
}

/// What the mouse and the keys that aren't a command's do.
const CONTROLS: [(&str, &str); 7] = [
    ("SCREEN EDGE", "MOVE THE CAMERA"),
    ("LEFT CLICK", "SELECT"),
    ("LEFT DRAG", "SELECT SEVERAL UNITS"),
    ("RIGHT CLICK", "WALK, WORK OR FIGHT THERE"),
    ("SHIFT", "ADD TO THE SELECTION"),
    ("SHIFT", "KEEP LAYING OUT BUILDINGS"),
    ("ESC", "CANCEL, DESELECT, SETTINGS"),
];

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_settings(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    layout: Res<Layout>,
    state: Res<State<AppState>>,
) {
    let font = asset_server.load(PIXEL_FONT);
    let close = match state.get() {
        AppState::InRun => "RESUME",
        AppState::Menu | AppState::SkillTree => "BACK",
    };
    // Covers the screen, so nothing behind it can be clicked.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(VOID.with_alpha(BACKDROP_ALPHA)),
            LAYER,
            DespawnOnExit(SettingsMenu::Open),
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(SECTION_GAP),
                        padding: UiRect::all(Val::Px(PADDING)),
                        border: UiRect::all(Val::Px(BORDER)),
                        ..default()
                    },
                    BackgroundColor(PURPLE1),
                    BorderColor::all(PURPLE3),
                ))
                .with_children(|panel| {
                    panel
                        .spawn(text(&font, "SETTINGS", EMBER4))
                        .insert(font_at(&font, TITLE_SIZE));
                    panel.spawn(text(&font, "KEY BINDINGS", PURPLE5));
                    spawn_rows(panel, |rows| {
                        let camera = camera_keys(*layout);
                        spawn_row(rows, &font, (&camera, "MOVE THE CAMERA"), CameraKeys);
                        for binding in CONTROLS {
                            spawn_row(rows, &font, binding, ());
                        }
                    });
                    spawn_rows(panel, |rows| {
                        for (letter, does) in control::shortcuts() {
                            let key = letter.to_uppercase().to_string();
                            spawn_row(rows, &font, (&key, &does), ());
                        }
                    });
                    panel
                        .spawn(Node {
                            // The button's outline draws outside it.
                            margin: UiRect::left(Val::Px(BUTTON_OUTLINE)),
                            ..default()
                        })
                        .with_children(|line| {
                            spawn_button(line, &font, close).insert(CloseButton);
                        });
                });
        });
}

fn spawn_rows(panel: &mut ChildSpawnerCommands, rows: impl FnOnce(&mut ChildSpawnerCommands)) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(ROW_GAP),
            ..default()
        })
        .with_children(rows);
}

/// One binding: its keys, marked with `mark`, and what they do.
fn spawn_row(
    rows: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    (keys, does): (&str, &str),
    mark: impl Bundle,
) {
    rows.spawn(Node::default()).with_children(|row| {
        row.spawn((
            text(font, keys, EMBER5),
            Node {
                width: Val::Px(KEYS_WIDTH),
                ..default()
            },
            mark,
        ));
        row.spawn(text(font, does, PURPLE6));
    });
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use bevy::ui_widgets::Activate;

    use super::{
        BORDER, CONTROLS, CameraKeys, CloseButton, KEYS_WIDTH, PADDING, ROW_GAP, SECTION_GAP,
        SettingsMenu, TITLE_SIZE, camera_keys,
    };
    use crate::control;
    use crate::keys::Layout;
    use crate::menu::{BUTTON_SIZE, TEXT_SIZE, UI_PX};
    use crate::run::AppState;
    use crate::testing::{frames, go_to, press, whole_game};

    fn is_open(app: &App) -> bool {
        *app.world().resource::<State<SettingsMenu>>().get() == SettingsMenu::Open
    }

    fn is_paused(app: &App) -> bool {
        app.world().resource::<Time<Virtual>>().is_paused()
    }

    fn escape(app: &mut App) {
        press(app, KeyCode::Escape, "");
        frames(app, 2);
    }

    #[test]
    fn escape_opens_the_settings_in_a_run_and_pauses_it_until_they_close() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::InRun);
        assert!(!is_paused(&app));

        escape(&mut app);
        assert!(is_open(&app));
        assert!(is_paused(&app));

        escape(&mut app);
        assert!(!is_open(&app));
        assert!(!is_paused(&app));
    }

    #[test]
    fn the_menu_opens_the_settings_too_and_escape_goes_back_to_it() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::Menu);
        app.world_mut()
            .resource_mut::<NextState<SettingsMenu>>()
            .set(SettingsMenu::Open);
        frames(&mut app, 2);
        assert!(is_open(&app));
        assert!(!is_paused(&app), "there is no run to pause");
        let mut lines = app.world_mut().query::<&Text>();
        assert!(lines.iter(app.world()).any(|line| line.0 == "BACK"));

        escape(&mut app);
        assert!(!is_open(&app));
        assert_eq!(
            *app.world().resource::<State<AppState>>().get(),
            AppState::Menu
        );
    }

    #[test]
    fn the_settings_button_closes_them_and_every_shortcut_is_listed() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::InRun);
        escape(&mut app);
        let mut lines = app.world_mut().query::<&Text>();
        let lines: Vec<String> = lines.iter(app.world()).map(|line| line.0.clone()).collect();
        for (letter, does) in control::shortcuts() {
            assert!(lines.contains(&letter.to_uppercase().to_string()), "{does}");
            assert!(lines.contains(&does), "{does}");
        }
        assert!(lines.contains(&"RESUME".to_owned()));

        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<CloseButton>>()
            .single(app.world())
            .expect("a button to close them");
        app.world_mut().trigger(Activate { entity });
        frames(&mut app, 2);
        assert!(!is_open(&app));
        assert!(!is_paused(&app));
    }

    #[test]
    fn the_camera_keys_are_named_as_the_keyboard_prints_them() {
        let mut app = whole_game(0);
        app.insert_resource(Layout::Azerty);
        go_to(&mut app, AppState::InRun);
        escape(&mut app);
        let named = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&Text, With<CameraKeys>>()
                .single(app.world())
                .expect("a line for the camera")
                .0
                .clone()
        };
        assert_eq!(named(&mut app), "ZQSD / ARROWS");

        press(&mut app, KeyCode::KeyW, "w");
        frames(&mut app, 1);
        assert_eq!(named(&mut app), "WASD / ARROWS");
    }

    #[test]
    fn the_panel_fits_the_smallest_window_the_game_is_made_for() {
        let letters = |line: &str| line.chars().map(|_| TEXT_SIZE).sum::<f32>();
        let mut keys = vec![camera_keys(Layout::Azerty)];
        let mut does: Vec<String> = control::shortcuts().map(|(_, does)| does).collect();
        for (key, what) in CONTROLS {
            keys.push(key.to_owned());
            does.push(what.to_owned());
        }
        for key in &keys {
            assert!(letters(key) < KEYS_WIDTH, "{key}");
        }
        let widest = does.iter().map(|line| letters(line)).fold(0.0, f32::max);
        assert!(KEYS_WIDTH + widest + 2.0 * PADDING < 1280.0);

        let rows = does.iter().map(|_| TEXT_SIZE + ROW_GAP).sum::<f32>() + TEXT_SIZE;
        let frame = 2.0 * (PADDING + BORDER) + 4.0 * SECTION_GAP;
        let height = frame + TITLE_SIZE + TEXT_SIZE + rows + BUTTON_SIZE.y;
        assert!(height < 720.0, "{height} px tall");
    }

    #[test]
    fn every_size_is_whole_pixels_of_the_font() {
        for size in [
            PADDING,
            SECTION_GAP,
            ROW_GAP,
            BORDER,
            TITLE_SIZE,
            KEYS_WIDTH,
        ] {
            assert_eq!(size % UI_PX, 0.0, "{size} px is off the {UI_PX} px grid");
        }
    }
}
