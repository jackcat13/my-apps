//! The run's HUD: an elapsed-time clock and a screen-edge marker pointing toward the closest
//! enemy, with its distance. Kept out of `run::RunPlugin` and never added under `MinimalPlugins`
//! — same reasoning as `world.rs`: this loads the pixel font through a real `AssetServer` and
//! projects world positions through a real `Camera`/`Window`, neither of which exist headless.

use core::time::Duration;

use bevy::camera::Camera;
use bevy::prelude::*;
use bevy::text::{FontSize, FontSmoothing};
use bevy::window::{PrimaryWindow, Window};

use crate::run::{AppState, BUILDING_POSITION, Enemy};

const PIXEL_FONT: &str = "fonts/PressStart2P-Regular.ttf";
const TEXT_PRIMARY: Color = Color::srgb(0.93, 0.89, 0.95);
/// Also the enemy marker/distance-text color — reads as a warning, matching `run.rs`'s
/// `DEATH_FLASH_COLOR` in spirit (both are HUD-only VFX, not world geometry).
const WARNING_COLOR: Color = Color::srgb(0.95, 0.56, 0.28);

const TIMER_FONT_SIZE: f32 = 20.0;
const DISTANCE_FONT_SIZE: f32 = 12.0;

/// How far from the window's edge the enemy marker stops, so it always stays fully on screen
/// instead of clipping against the border.
const EDGE_MARGIN_PX: f32 = 24.0;
/// Placeholder marker sprite, in the same spirit as `run.rs`'s `BUILDING_COLOR`/`ENEMY_COLOR` —
/// a flat rectangle standing in for real directional-indicator art.
const MARKER_SIZE: Vec2 = Vec2::new(20.0, 8.0);
/// Drawn far above the ground/building/enemies so the marker is never occluded by them.
const MARKER_Z: f32 = 100.0;
/// How far, in world units, the distance text sits inward (toward the screen center) from the
/// marker itself, so the two don't overlap.
const DISTANCE_TEXT_INSET: f32 = 20.0;

/// Time elapsed since the current run started; reset on every `OnEnter(AppState::InRun)` and
/// ticked every frame while in that state, independent of `run::EnemySpawnTimer`'s own elapsed
/// tracking (which drives spawn-rate ramping, not display).
#[derive(Resource, Debug, Default)]
struct RunElapsed(Duration);

#[derive(Component, Debug)]
struct RunTimerText;

#[derive(Component, Debug)]
struct EnemyMarker;

#[derive(Component, Debug)]
struct EnemyDistanceText;

/// Owns the in-run HUD: the elapsed-time clock and the closest-enemy edge marker. See the module
/// doc comment for why this is separate from `run::RunPlugin`.
#[derive(Debug, Default)]
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RunElapsed>()
            .add_systems(OnEnter(AppState::InRun), (spawn_hud, reset_run_elapsed))
            .add_systems(
                Update,
                (tick_run_elapsed, update_timer_text, update_enemy_marker)
                    .chain()
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

fn reset_run_elapsed(mut elapsed: ResMut<RunElapsed>) {
    *elapsed = RunElapsed::default();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T>/ResMut<T> are Bevy SystemParams; systems take them by value, not by reference"
)]
fn tick_run_elapsed(time: Res<Time>, mut elapsed: ResMut<RunElapsed>) {
    elapsed.0 = elapsed.0.saturating_add(time.delta());
}

fn format_mm_ss(elapsed: Duration) -> String {
    let total_secs = elapsed.as_secs();
    format!("{:02}:{:02}", total_secs / 60, total_secs % 60)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_hud(mut commands: Commands, asset_server: Res<AssetServer>) {
    let pixel_font = asset_server.load(PIXEL_FONT);

    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(12.0),
            ..default()
        },
        Text::new(format_mm_ss(Duration::ZERO)),
        TextFont {
            font: pixel_font.clone().into(),
            font_size: FontSize::Px(TIMER_FONT_SIZE),
            font_smoothing: FontSmoothing::None,
            ..default()
        },
        TextColor(TEXT_PRIMARY),
        RunTimerText,
        DespawnOnExit(AppState::InRun),
    ));

    // Both start hidden — `update_enemy_marker` only shows them once a run actually has an
    // enemy to point at (never true the very first frame, since enemies spawn on a timer).
    commands.spawn((
        Sprite::from_color(WARNING_COLOR, MARKER_SIZE),
        Transform::from_translation(Vec3::new(0.0, 0.0, MARKER_Z)),
        Visibility::Hidden,
        EnemyMarker,
        DespawnOnExit(AppState::InRun),
    ));
    commands.spawn((
        Text2d::new(String::new()),
        TextFont {
            font: pixel_font.into(),
            font_size: FontSize::Px(DISTANCE_FONT_SIZE),
            font_smoothing: FontSmoothing::None,
            ..default()
        },
        TextColor(WARNING_COLOR),
        Transform::from_translation(Vec3::new(0.0, 0.0, MARKER_Z)),
        Visibility::Hidden,
        EnemyDistanceText,
        DespawnOnExit(AppState::InRun),
    ));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn update_timer_text(elapsed: Res<RunElapsed>, mut texts: Query<&mut Text, With<RunTimerText>>) {
    let Ok(mut text) = texts.single_mut() else {
        return;
    };
    text.0 = format_mm_ss(elapsed.0);
}

/// Projects the closest enemy's world position to the screen edge (clamped so the marker never
/// leaves the visible window), and points the marker at it — a classic off-screen-threat
/// indicator, since enemies spend most of a run outside the camera's view given how large
/// `run::ENEMY_SPAWN_RADIUS` is.
#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With/\
               Without filter at the call site"
)]
fn update_enemy_marker(
    enemies: Query<&Transform, With<Enemy>>,
    camera: Query<(&Camera, &GlobalTransform)>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut marker: Query<
        (&mut Transform, &mut Visibility),
        (
            With<EnemyMarker>,
            Without<EnemyDistanceText>,
            Without<Enemy>,
        ),
    >,
    mut distance_text: Query<
        (&mut Transform, &mut Visibility, &mut Text2d),
        (
            With<EnemyDistanceText>,
            Without<EnemyMarker>,
            Without<Enemy>,
        ),
    >,
) {
    let (
        Ok((mut marker_transform, mut marker_visibility)),
        Ok((mut text_transform, mut text_visibility, mut text)),
    ) = (marker.single_mut(), distance_text.single_mut())
    else {
        return;
    };
    let (Ok((camera, camera_transform)), Ok(window)) = (camera.single(), window.single()) else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    let closest = enemies.iter().min_by(|a, b| {
        a.translation
            .distance_squared(BUILDING_POSITION)
            .total_cmp(&b.translation.distance_squared(BUILDING_POSITION))
    });
    let Some(closest) = closest else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    let direction = (closest.translation - BUILDING_POSITION).truncate();
    let distance = direction.length();
    if distance <= f32::EPSILON {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    }

    let (Ok(center_viewport), Ok(enemy_viewport)) = (
        camera.world_to_viewport(camera_transform, BUILDING_POSITION),
        camera.world_to_viewport(camera_transform, closest.translation),
    ) else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    let clamped_viewport = clamp_to_window_edge(
        center_viewport,
        enemy_viewport,
        Vec2::new(window.width(), window.height()),
    );
    let Ok(marker_world) = camera.viewport_to_world_2d(camera_transform, clamped_viewport) else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    let angle = direction.y.atan2(direction.x);
    marker_transform.translation = marker_world.extend(MARKER_Z);
    marker_transform.rotation = Quat::from_rotation_z(angle);
    *marker_visibility = Visibility::Visible;

    let inward = -direction.normalize_or_zero() * DISTANCE_TEXT_INSET;
    text_transform.translation = (marker_world + inward).extend(MARKER_Z);
    *text_visibility = Visibility::Visible;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a world-space distance is always small enough for an i64 label; a fractional \
                   meter doesn't matter for this HUD readout"
    )]
    {
        text.0 = format!("{}", distance.round() as i64);
    }
}

/// Clamps `point` to the rectangle `[margin, size.x - margin] x [margin, size.y - margin]`,
/// moving it straight back toward `center` along the line between them — used so the enemy
/// marker sits on the window's edge rather than off-screen, without changing its direction from
/// `center`. If `point` is already inside that rectangle, it's returned unchanged.
fn clamp_to_window_edge(center: Vec2, point: Vec2, size: Vec2) -> Vec2 {
    let min = Vec2::splat(EDGE_MARGIN_PX);
    let max = size - Vec2::splat(EDGE_MARGIN_PX);
    if point.x >= min.x && point.x <= max.x && point.y >= min.y && point.y <= max.y {
        return point;
    }

    let delta = point - center;
    let t_for = |delta: f32, center: f32, min: f32, max: f32| -> f32 {
        if delta > f32::EPSILON {
            (max - center) / delta
        } else if delta < -f32::EPSILON {
            (min - center) / delta
        } else {
            f32::INFINITY
        }
    };
    let t = t_for(delta.x, center.x, min.x, max.x)
        .min(t_for(delta.y, center.y, min.y, max.y))
        .clamp(0.0, 1.0);
    center + delta * t
}

#[cfg(test)]
mod tests {
    use super::{clamp_to_window_edge, format_mm_ss};
    use bevy::prelude::Vec2;
    use core::time::Duration;

    #[test]
    fn formats_elapsed_time_as_minutes_and_seconds() {
        assert_eq!(format_mm_ss(Duration::ZERO), "00:00");
        assert_eq!(format_mm_ss(Duration::from_secs(65)), "01:05");
        assert_eq!(format_mm_ss(Duration::from_secs(3_661)), "61:01");
    }

    #[test]
    fn point_inside_the_window_is_returned_unchanged() {
        let size = Vec2::new(800.0, 600.0);
        let center = size / 2.0;
        let point = center + Vec2::new(10.0, 5.0);
        assert_eq!(clamp_to_window_edge(center, point, size), point);
    }

    #[test]
    fn point_outside_the_window_is_pulled_back_onto_its_edge() {
        let size = Vec2::new(800.0, 600.0);
        let center = size / 2.0;
        let far_point = center + Vec2::new(10_000.0, 0.0);
        let clamped = clamp_to_window_edge(center, far_point, size);
        assert!(clamped.x < size.x);
        assert!((clamped.y - center.y).abs() < f32::EPSILON);
    }
}
