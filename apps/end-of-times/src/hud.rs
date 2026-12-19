//! The run's HUD: an elapsed-time clock and a screen-edge marker pointing toward the closest
//! enemy, with its distance. Also an FPS counter, shown in every screen (menu included), not
//! just in a run. Kept out of `run::RunPlugin` and never added under `MinimalPlugins` — same
//! reasoning as `world.rs`: this loads the pixel font through a real `AssetServer` and projects
//! world positions through a real `Camera`/`Window`, neither of which exist headless.

use core::time::Duration;

use bevy::camera::Camera;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::text::{FontSize, FontSmoothing};
use bevy::window::{PrimaryWindow, Window};

use crate::iso::{GroundPosition, PX_PER_M_ACROSS, PX_PER_M_DEEP, PX_PER_M_UP};
use crate::run::{
    AppState, BUILDING_FOOTPRINT_HALF_M, BUILDING_MAX_HEALTH, Enemy, Health, MainBuilding,
};

const PIXEL_FONT: &str = "fonts/PressStart2P-Regular.ttf";
const TEXT_PRIMARY: Color = Color::srgb(0.93, 0.89, 0.95);
/// Also the enemy marker/distance-text color: torch orange, the one warm accent the art
/// direction allows, so the warning reads against the cool night.
const WARNING_COLOR: Color = Color::srgb(0.95, 0.56, 0.28);

const TIMER_FONT_SIZE: f32 = 20.0;
const DISTANCE_FONT_SIZE: f32 = 12.0;
const FPS_FONT_SIZE: f32 = 14.0;
/// Shown in place of a real reading before `FrameTimeDiagnosticsPlugin` has a delta to average
/// (the very first frame) or if it ever reports no value.
const FPS_PLACEHOLDER: &str = "-- FPS";

/// How far from the window's edge the enemy marker stops, so it always stays fully on screen
/// instead of clipping against the border.
const EDGE_MARGIN_PX: f32 = 24.0;
/// Placeholder marker sprite: a flat rectangle standing in for real directional-indicator art.
const MARKER_SIZE: Vec2 = Vec2::new(20.0, 8.0);
/// Drawn far above the ground/building/enemies so the marker is never occluded by them.
const MARKER_Z: f32 = 100.0;
/// How far, in screen pixels, the distance text sits inward (toward the screen center) from the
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

#[derive(Component, Debug)]
struct FpsText;

#[derive(Component, Debug)]
struct BuildingHpTooltip;

/// How far from the cursor the building HP tooltip is offset, so the text doesn't sit directly
/// under (and get obscured by) the pointer.
const HP_TOOLTIP_CURSOR_OFFSET: Vec2 = Vec2::new(16.0, 16.0);
const HP_TOOLTIP_FONT_SIZE: f32 = 14.0;

/// Owns the in-run HUD (the elapsed-time clock, the closest-enemy edge marker and the
/// hover-over-building HP tooltip) and the always-on FPS counter. See the module doc comment
/// for why this is separate from `run::RunPlugin`.
#[derive(Debug, Default)]
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .init_resource::<RunElapsed>()
            .add_systems(Startup, spawn_fps_counter)
            .add_systems(Update, update_fps_text)
            .add_systems(OnEnter(AppState::InRun), (spawn_hud, reset_run_elapsed))
            .add_systems(
                Update,
                (
                    tick_run_elapsed,
                    update_timer_text,
                    update_enemy_marker,
                    update_building_hp_tooltip,
                )
                    .chain()
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

/// Spawned once at startup, independent of `AppState` — the FPS counter is a dev/perf overlay,
/// useful in the menu as much as mid-run, so unlike `spawn_hud`'s entities it has no
/// `DespawnOnExit` and isn't tied to `OnEnter(AppState::InRun)`.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_fps_counter(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            right: Val::Px(12.0),
            ..default()
        },
        Text::new(FPS_PLACEHOLDER),
        TextFont {
            font: asset_server.load(PIXEL_FONT).into(),
            font_size: FontSize::Px(FPS_FONT_SIZE),
            font_smoothing: FontSmoothing::None,
            ..default()
        },
        TextColor(TEXT_PRIMARY),
        FpsText,
    ));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn update_fps_text(diagnostics: Res<DiagnosticsStore>, mut texts: Query<&mut Text, With<FpsText>>) {
    let Ok(mut text) = texts.single_mut() else {
        return;
    };
    let Some(fps) = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(bevy::diagnostic::Diagnostic::smoothed)
    else {
        text.0 = FPS_PLACEHOLDER.to_string();
        return;
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "an FPS reading is always small enough for an i64 label; a fractional frame \
                   rate doesn't matter for this HUD readout"
    )]
    {
        text.0 = format!("{} FPS", fps.round() as i64);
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
            font: pixel_font.clone().into(),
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

    // Hidden until `update_building_hp_tooltip` finds the cursor over the building.
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        Text::new(String::new()),
        TextFont {
            font: pixel_font.into(),
            font_size: FontSize::Px(HP_TOOLTIP_FONT_SIZE),
            font_smoothing: FontSmoothing::None,
            ..default()
        },
        TextColor(TEXT_PRIMARY),
        Visibility::Hidden,
        BuildingHpTooltip,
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
    enemies: Query<(&Transform, &GroundPosition), With<Enemy>>,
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

    let closest = enemies
        .iter()
        .min_by(|(_, a), (_, b)| a.0.length_squared().total_cmp(&b.0.length_squared()));
    let Some((closest, ground)) = closest else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    let Ok(enemy_viewport) = camera.world_to_viewport(camera_transform, closest.translation) else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    let viewport_size = Vec2::new(window.width(), window.height());
    // The marker is an off-screen-threat indicator: once the closest enemy is actually visible
    // on screen there's nothing left to point at, so hide it rather than drawing it right on
    // top of (or clamped just short of) the enemy itself.
    if is_onscreen(enemy_viewport, viewport_size) {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    }

    // The clamp pulls the marker back toward the *viewport's* center, not the building's — the
    // building only sat at the viewport center back when the camera never moved; now that
    // `crate::camera` pans it, anchoring on the building's own (possibly off-center, or even
    // off-screen) viewport position pulled the marker away from the edge instead of along it.
    let clamped_viewport = clamp_to_window_edge(viewport_size / 2.0, enemy_viewport, viewport_size);
    let Ok(marker_world) = camera.viewport_to_world_2d(camera_transform, clamped_viewport) else {
        *marker_visibility = Visibility::Hidden;
        *text_visibility = Visibility::Hidden;
        return;
    };

    // Pointed from the middle of the view, the same line the clamp above slid the marker along.
    let direction = closest.translation.truncate() - camera_transform.translation().truncate();
    let angle = direction.y.atan2(direction.x);
    marker_transform.translation = marker_world.extend(MARKER_Z);
    marker_transform.rotation = Quat::from_rotation_z(angle);
    *marker_visibility = Visibility::Visible;

    let inward = -direction.normalize_or_zero() * DISTANCE_TEXT_INSET;
    text_transform.translation = (marker_world + inward).extend(MARKER_Z);
    *text_visibility = Visibility::Visible;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "no grunt spawns more than a few hundred metres out, far inside i64; a \
                   fractional metre doesn't matter for this HUD readout"
    )]
    {
        text.0 = format!("{} m", ground.0.length().round() as i64);
    }
}

/// Whether a viewport-space `point` falls within the window's visible rectangle `[0, size]`.
fn is_onscreen(point: Vec2, size: Vec2) -> bool {
    point.x >= 0.0 && point.x <= size.x && point.y >= 0.0 && point.y <= size.y
}

/// Shows the building's current/max HP next to the cursor while it hovers over the building (see
/// [`is_over_building`] for the shape that counts).
fn update_building_hp_tooltip(
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform)>,
    building: Query<&Health, With<MainBuilding>>,
    mut tooltip: Query<(&mut Node, &mut Text, &mut Visibility), With<BuildingHpTooltip>>,
) {
    let Ok((mut node, mut text, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    let (Ok(window), Ok((camera, camera_transform)), Ok(health)) =
        (windows.single(), camera.single(), building.single())
    else {
        *visibility = Visibility::Hidden;
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        *visibility = Visibility::Hidden;
        return;
    };
    let Ok(cursor_world) = camera.viewport_to_world_2d(camera_transform, cursor) else {
        *visibility = Visibility::Hidden;
        return;
    };

    // The Main building stands on the world origin.
    if !is_over_building(cursor_world) {
        *visibility = Visibility::Hidden;
        return;
    }

    node.left = Val::Px(cursor.x + HP_TOOLTIP_CURSOR_OFFSET.x);
    node.top = Val::Px(cursor.y + HP_TOOLTIP_CURSOR_OFFSET.y);
    text.0 = format!("{:.0}/{:.0} HP", health.current, BUILDING_MAX_HEALTH);
    *visibility = Visibility::Visible;
}

/// How tall the hover target reaches above the building's base, in metres: between the eaves
/// (4.5 m) and the roof's apex (7 m) in `tools/art-rig/eot/assets/main_building.py`, where the
/// roof narrows.
const BUILDING_HOVER_HEIGHT_M: f32 = 5.5;

/// Whether `offset`, in screen pixels from the building's centre (+y up), falls on the building
/// as drawn: its square base is a diamond on screen, and the hover target is that diamond swept
/// straight up by [`BUILDING_HOVER_HEIGHT_M`].
fn is_over_building(offset: Vec2) -> bool {
    // The diamond's half-height at this column: `run::BUILDING_FOOTPRINT_HALF_M` is half a side
    // of the square base, so its corners sit √2 times that out along the screen's axes.
    let half_height = PX_PER_M_DEEP
        * (core::f32::consts::SQRT_2 * BUILDING_FOOTPRINT_HALF_M
            - offset.x.abs() / PX_PER_M_ACROSS);
    half_height >= 0.0
        && offset.y >= -half_height
        && offset.y <= BUILDING_HOVER_HEIGHT_M * PX_PER_M_UP + half_height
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
    use core::f32::consts::SQRT_2;

    use super::{
        BUILDING_HOVER_HEIGHT_M, clamp_to_window_edge, format_mm_ss, is_onscreen, is_over_building,
    };
    use crate::iso::{PX_PER_M_UP, to_screen};
    use crate::run::BUILDING_FOOTPRINT_HALF_M;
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

    #[test]
    fn point_inside_the_viewport_is_onscreen() {
        let size = Vec2::new(800.0, 600.0);
        assert!(is_onscreen(size / 2.0, size));
        assert!(is_onscreen(Vec2::ZERO, size));
        assert!(is_onscreen(size, size));
    }

    #[test]
    fn point_outside_the_viewport_is_not_onscreen() {
        let size = Vec2::new(800.0, 600.0);
        assert!(!is_onscreen(Vec2::new(-10.0, 300.0), size));
        assert!(!is_onscreen(Vec2::new(810.0, 300.0), size));
        assert!(!is_onscreen(Vec2::new(400.0, -10.0), size));
        assert!(!is_onscreen(Vec2::new(400.0, 610.0), size));
    }

    #[test]
    fn hovering_counts_over_the_drawn_building_and_nowhere_else() {
        let corner = SQRT_2 * BUILDING_FOOTPRINT_HALF_M;
        let front = to_screen(Vec2::new(0.0, corner));
        let right = to_screen(Vec2::new(corner, 0.0));
        let top = Vec2::new(0.0, BUILDING_HOVER_HEIGHT_M * PX_PER_M_UP - front.y);

        assert!(is_over_building(Vec2::ZERO));
        assert!(is_over_building(front + Vec2::Y));
        assert!(!is_over_building(front - Vec2::Y));
        assert!(is_over_building(right - Vec2::X));
        assert!(!is_over_building(right + Vec2::X));
        assert!(is_over_building(top - Vec2::Y));
        assert!(!is_over_building(top + Vec2::Y));
    }
}
