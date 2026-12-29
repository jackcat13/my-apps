//! Strategy-game-style camera panning during a run: holding an arrow key or one of the four keys
//! under the left hand (WASD, which a French keyboard prints as ZQSD), or pushing the cursor
//! against a screen edge (as in Civilization/StarCraft-style titles), scrolls the view around
//! the building. Kept out of `world.rs`/`hud.rs`'s module split since it needs neither the real
//! `AssetServer` nor the pixel font, but it does need a real `Window` to read the cursor
//! position, so it's still never added under `MinimalPlugins` — same reasoning as `hud.rs`'s
//! module doc comment.
//!
//! [`LookAt`] brings something to the middle of the screen, if it isn't in sight already.
//!
//! The main menu moves and zooms the same camera to frame its scene (`menu.rs`), so every run
//! starts by putting it back over the building at 1:1.

use core::f32::consts::SQRT_2;

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};

use crate::iso::{PX_PER_M_ACROSS, PX_PER_M_DEEP};
use crate::nav::MAP_HALF_M;
use crate::run::AppState;

/// World units the camera moves per second, holding one direction at full speed (keyboard or
/// edge-pan); diagonal movement is normalized so it isn't faster than a single axis.
const CAMERA_PAN_SPEED: f32 = 500.0;
/// How close the cursor has to get to a window edge, in pixels, before edge-panning kicks in.
const EDGE_PAN_MARGIN_PX: f32 = 24.0;
/// How far from the building at the world origin the camera can pan, in screen pixels each way:
/// out to the map's corners (`nav::MAP_HALF_M` along each model axis, so √2 times that along the
/// screen's), which also takes in the whole spawn ring.
const CAMERA_PAN_LIMIT: Vec2 = Vec2::new(
    MAP_HALF_M * SQRT_2 * PX_PER_M_ACROSS,
    MAP_HALF_M * SQRT_2 * PX_PER_M_DEEP,
);

/// How far inside the edges of the screen something has to be to count as in sight, in pixels.
const SIGHT_MARGIN_PX: f32 = 48.0;

/// Asks for a world point to be in sight.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub(crate) struct LookAt(pub(crate) Vec2);

/// Owns strategy-game-style camera panning during a run. See the module doc comment for why
/// this is separate from `run::RunPlugin`.
#[derive(Debug, Default)]
pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<LookAt>()
            .add_systems(OnEnter(AppState::InRun), reset_camera)
            .add_systems(
                Update,
                (pan_camera, look_at)
                    .chain()
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

/// Centres the camera on the building at one screen pixel per art pixel, wherever the menu or
/// the last run left it.
fn reset_camera(mut cameras: Query<(&mut Transform, &mut Projection), With<Camera2d>>) {
    for (mut transform, mut projection) in &mut cameras {
        transform.translation.x = 0.0;
        transform.translation.y = 0.0;
        if let Projection::Orthographic(orthographic) = projection.as_mut() {
            orthographic.scale = 1.0;
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn pan_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut Transform, With<Camera2d>>,
) {
    let Ok(mut transform) = cameras.single_mut() else {
        return;
    };

    let mut direction = keyboard_pan_direction(&keys);
    if let Ok(window) = windows.single() {
        direction += edge_pan_direction(window);
    }
    if direction == Vec2::ZERO {
        return;
    }

    let step = direction.normalize() * CAMERA_PAN_SPEED * time.delta_secs();
    let panned =
        (transform.translation.truncate() + step).clamp(-CAMERA_PAN_LIMIT, CAMERA_PAN_LIMIT);
    transform.translation.x = panned.x;
    transform.translation.y = panned.y;
}

fn look_at(
    mut asked: MessageReader<LookAt>,
    mut cameras: Query<(&mut Transform, &Projection), With<Camera2d>>,
) {
    let Some(&LookAt(point)) = asked.read().last() else {
        return;
    };
    for (mut transform, projection) in &mut cameras {
        let Projection::Orthographic(orthographic) = projection else {
            continue;
        };
        let away = point - transform.translation.truncate();
        if orthographic.area.inflate(-SIGHT_MARGIN_PX).contains(away) {
            continue;
        }
        let centre = point.clamp(-CAMERA_PAN_LIMIT, CAMERA_PAN_LIMIT);
        transform.translation.x = centre.x;
        transform.translation.y = centre.y;
    }
}

/// The keys that move the camera each way. The letters are positions, named as on a US keyboard:
/// the same four keys are ZQSD on an AZERTY one (`keys.rs` names them on screen).
const PAN_KEYS: [([KeyCode; 2], Vec2); 4] = [
    ([KeyCode::ArrowUp, KeyCode::KeyW], Vec2::Y),
    ([KeyCode::ArrowDown, KeyCode::KeyS], Vec2::NEG_Y),
    ([KeyCode::ArrowLeft, KeyCode::KeyA], Vec2::NEG_X),
    ([KeyCode::ArrowRight, KeyCode::KeyD], Vec2::X),
];

/// The keyboard pan direction, zero if none of [`PAN_KEYS`] are currently held.
fn keyboard_pan_direction(keys: &ButtonInput<KeyCode>) -> Vec2 {
    PAN_KEYS
        .into_iter()
        .filter(|&(either, _)| keys.any_pressed(either))
        .map(|(_, way)| way)
        .sum()
}

/// The push-to-edge pan direction for the cursor's current position in `window`; zero if the
/// cursor is away from every edge, or outside the window entirely (`Window::cursor_position` is
/// `None` then). Window space's Y axis grows downward, so the vertical edges are inverted
/// relative to world Y.
fn edge_pan_direction(window: &Window) -> Vec2 {
    let Some(cursor) = window.cursor_position() else {
        return Vec2::ZERO;
    };

    let mut direction = Vec2::ZERO;
    if cursor.x <= EDGE_PAN_MARGIN_PX {
        direction.x -= 1.0;
    }
    if cursor.x >= window.width() - EDGE_PAN_MARGIN_PX {
        direction.x += 1.0;
    }
    if cursor.y <= EDGE_PAN_MARGIN_PX {
        direction.y += 1.0;
    }
    if cursor.y >= window.height() - EDGE_PAN_MARGIN_PX {
        direction.y -= 1.0;
    }
    direction
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;

    use super::{
        EDGE_PAN_MARGIN_PX, LookAt, edge_pan_direction, keyboard_pan_direction, look_at,
        reset_camera,
    };

    fn window_with_cursor_at(x: f32, y: f32) -> Window {
        let mut window = Window {
            resolution: (800, 600).into(),
            ..default()
        };
        window.set_cursor_position(Some(Vec2::new(x, y)));
        window
    }

    #[test]
    fn a_run_starts_over_the_building_at_one_to_one() {
        let mut world = World::new();
        let camera = world
            .spawn((
                Camera2d,
                Transform::from_xyz(-120.0, 50.0, 7.0),
                Projection::Orthographic(OrthographicProjection {
                    scale: 0.5,
                    ..OrthographicProjection::default_2d()
                }),
            ))
            .id();

        world
            .run_system_once(reset_camera)
            .expect("reset_camera's params are always valid");

        let transform = world
            .get::<Transform>(camera)
            .expect("the camera has a Transform");
        assert_eq!(transform.translation, Vec3::new(0.0, 0.0, 7.0));
        let Some(Projection::Orthographic(orthographic)) = world.get::<Projection>(camera) else {
            panic!("the camera keeps its orthographic projection");
        };
        assert_eq!(orthographic.scale, 1.0);
    }

    #[test]
    fn the_camera_only_moves_to_what_is_out_of_sight() {
        let mut app = App::new();
        app.add_message::<LookAt>().add_systems(Update, look_at);
        let camera = app
            .world_mut()
            .spawn((
                Camera2d,
                Projection::Orthographic(OrthographicProjection {
                    area: Rect::from_center_size(Vec2::ZERO, Vec2::new(1280.0, 720.0)),
                    ..OrthographicProjection::default_2d()
                }),
            ))
            .id();
        for (point, centre) in [
            (Vec2::new(300.0, 200.0), Vec2::ZERO),
            (Vec2::new(700.0, 100.0), Vec2::new(700.0, 100.0)),
            (Vec2::new(500.0, 0.0), Vec2::new(700.0, 100.0)),
        ] {
            app.world_mut().write_message(LookAt(point));
            app.update();
            let transform = app.world().get::<Transform>(camera).expect("the camera");
            assert_eq!(
                transform.translation.truncate(),
                centre,
                "looking at {point}"
            );
        }
    }

    #[test]
    fn arrow_keys_pan_toward_the_key_pressed() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::ArrowUp);
        keys.press(KeyCode::ArrowRight);

        assert_eq!(keyboard_pan_direction(&keys), Vec2::new(1.0, 1.0));
    }

    #[test]
    fn the_keys_under_the_left_hand_pan_like_the_arrows() {
        for (letter, arrow) in [
            (KeyCode::KeyW, KeyCode::ArrowUp),
            (KeyCode::KeyA, KeyCode::ArrowLeft),
            (KeyCode::KeyS, KeyCode::ArrowDown),
            (KeyCode::KeyD, KeyCode::ArrowRight),
        ] {
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(letter);
            let by_letter = keyboard_pan_direction(&keys);
            keys.press(arrow);
            let by_both = keyboard_pan_direction(&keys);
            keys.release(letter);

            assert_ne!(by_letter, Vec2::ZERO, "{letter:?}");
            assert_eq!(by_letter, by_both, "holding both is no faster");
            assert_eq!(by_letter, keyboard_pan_direction(&keys), "{letter:?}");
        }
    }

    #[test]
    fn no_keys_held_pans_nowhere() {
        let keys = ButtonInput::<KeyCode>::default();

        assert_eq!(keyboard_pan_direction(&keys), Vec2::ZERO);
    }

    #[test]
    fn cursor_at_the_left_edge_pans_left() {
        let window = window_with_cursor_at(EDGE_PAN_MARGIN_PX, 300.0);

        assert_eq!(edge_pan_direction(&window), Vec2::new(-1.0, 0.0));
    }

    #[test]
    fn cursor_at_the_top_edge_pans_up_in_world_space() {
        // Window space Y grows downward, so the top edge (y near zero) must pan toward +Y.
        let window = window_with_cursor_at(400.0, EDGE_PAN_MARGIN_PX);

        assert_eq!(edge_pan_direction(&window), Vec2::new(0.0, 1.0));
    }

    #[test]
    fn cursor_away_from_every_edge_pans_nowhere() {
        let window = window_with_cursor_at(400.0, 300.0);

        assert_eq!(edge_pan_direction(&window), Vec2::ZERO);
    }

    #[test]
    fn cursor_outside_the_window_pans_nowhere() {
        let window = Window {
            resolution: (800, 600).into(),
            ..default()
        };

        assert_eq!(edge_pan_direction(&window), Vec2::ZERO);
    }
}
