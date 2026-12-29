//! Dresses the game in its baked art (`art.rs`): the tiled ground, the Town center in its age's
//! look with its firelit ground layer and burning fires, the units' and monsters' animated sprite
//! sheets, and the still trees, ore heaps, farms and buildings, in the run and in the main menu's
//! scene alike (`menu.rs` spawns the same markers the run does).
//!
//! Kept out of `run::RunPlugin` and never added under `MinimalPlugins` — same reasoning as
//! `lib.rs`'s own split between `configure` and `run`: this needs the real asset/render
//! pipeline (a working `AssetServer`), which only `DefaultPlugins` sets up, so `run.rs`'s tests
//! never have to pay for it.

use core::time::Duration;
use std::collections::HashSet;

use bevy::prelude::*;

use crate::art::{Art, Clip, Join, TREE_MIX, load_art};
use crate::buildings::{Building, Structure};
use crate::economy::{Activity, Facing, Farm, ResourceKind, ResourceNode, Route, Unit};
use crate::iso::{GroundPosition, to_screen};
use crate::map::SplitMix64;
use crate::menu::{Lurker, TorchIcon};
use crate::monsters::{Enemy, MonsterKind, Striking};
use crate::nav::cell_of;
use crate::run::{Age, Fallen, TownCenter};
use crate::skills::Upgrades;

/// `ground.png`'s size: one tile, 32 m along each of the ground's diagonal axes.
pub(crate) const GROUND_TILE_PX: Vec2 = Vec2::new(1024.0, 512.0);
const GROUND_Z: f32 = -10.0;

/// The building's ground layer (its moon shadow and its fires' light pools) sits on the
/// ground, under every grunt, rather than at the building's own depth.
const BUILDING_GROUND_Z: f32 = GROUND_Z + 1.0;
/// Flames draw just in front of the building they burn on.
const FLAME_Z: f32 = 0.001;

/// The rows of a unit's or monster's sheet, one per facing, in [`direction_sector`] order.
const DIRECTIONS: usize = 8;
/// How long the fallen take to fade out at the end of their `run::FALLEN_LIFETIME`.
const FALLEN_FADE: Duration = Duration::from_millis(1500);

/// Draws the ground and dresses entities in their art, whichever screen spawned them. See the
/// module doc comment for why this is separate from [`crate::run::RunPlugin`].
#[derive(Debug, Default)]
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (load_art, spawn_ground).chain())
            .add_systems(
                PostUpdate,
                keep_ground_under_view.before(TransformSystems::Propagate),
            )
            .add_systems(
                Update,
                (
                    dress_town_center,
                    dress_monsters,
                    dress_lurkers,
                    dress_torch_icons,
                    dress_units,
                    dress_resource_nodes,
                    dress_farms,
                    dress_buildings,
                    pick_monster_clips,
                    pick_unit_clips,
                    play_deaths,
                    turn_figures,
                    show_farm_progress,
                    show_buildings,
                    advance_clips,
                    fade_fallen,
                )
                    .chain(),
            );
    }
}

/// Marks the ground sprite, which [`keep_ground_under_view`] keeps under the camera.
#[derive(Component, Debug)]
struct Ground;

/// Where the ground goes and how big it is, for a view centred on `view_centre` reaching
/// `view_half` each way: whole tiles round the tile corner nearest the view's centre, with a
/// tile to spare past each edge. The corner keeps the tiles on the same lattice wherever the
/// view goes, the one whose corner sits under the building's centre, where the bake lines the
/// building's own ground layer up with the tile.
fn ground_layout(view_centre: Vec2, view_half: Vec2) -> (Vec2, Vec2) {
    let centre = (view_centre / GROUND_TILE_PX).round() * GROUND_TILE_PX;
    // The corner is at most half a tile from the view's centre; the spare tile covers that.
    let half_tiles = (view_half / GROUND_TILE_PX).ceil() + 1.0;
    (centre, 2.0 * half_tiles * GROUND_TILE_PX)
}

/// One `Sprite` repeating the ground tile ([`SpriteImageMode::Tiled`]) rather than one entity
/// per tile. Spawned once and kept: the menu's scene and every run stand on it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_ground(mut commands: Commands, art: Res<Art>) {
    commands.spawn((
        Ground,
        Sprite {
            image: art.ground.clone(),
            image_mode: SpriteImageMode::Tiled {
                tile_x: true,
                tile_y: true,
                stretch_value: 1.0,
            },
            custom_size: Some(GROUND_TILE_PX * 2.0),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, GROUND_Z),
    ));
}

/// Lays the ground out under what the camera sees ([`ground_layout`]) rather than over the
/// whole map: Bevy cuts a tiled sprite into one quad per tile and draws them all, so a
/// screenful is a few dozen quads where the map would be hundreds. Writes only on a change, so
/// the tiles are cut again only when the view crosses a tile or the window resizes.
///
/// Runs before transforms propagate, so the ground moves the same frame the camera does. The
/// view's size can be a frame old after a resize; the spare tile hides that.
#[expect(
    clippy::type_complexity,
    reason = "Bevy query filters are idiomatically inline tuples"
)]
fn keep_ground_under_view(
    cameras: Query<(&Transform, &Projection), With<Camera2d>>,
    mut grounds: Query<(&mut Transform, &mut Sprite), (With<Ground>, Without<Camera2d>)>,
) {
    let Ok((camera, Projection::Orthographic(projection))) = cameras.single() else {
        return;
    };
    let (centre, size) = ground_layout(camera.translation.truncate(), projection.area.half_size());
    for (mut transform, mut sprite) in &mut grounds {
        if transform.translation.truncate() != centre {
            transform.translation = centre.extend(GROUND_Z);
        }
        if sprite.custom_size != Some(size) {
            sprite.custom_size = Some(size);
        }
    }
}

/// Plays one [`Clip`] of a sprite sheet, in the row for the way its entity faces.
#[derive(Component, Debug)]
struct ClipPlayer {
    columns: usize,
    row: usize,
    clip: Clip,
    frame: usize,
    /// How fast it plays: 1 as baked. A unit's walk keeps up with its pace.
    speed: f32,
    timer: Timer,
}

impl ClipPlayer {
    fn new(clip: Clip, columns: usize, row: usize) -> Self {
        Self {
            columns,
            row,
            clip,
            frame: 0,
            speed: 1.0,
            timer: Timer::new(clip.frame_time(), TimerMode::Repeating),
        }
    }

    /// Switches to `clip` from its first frame, unless it is already playing.
    fn play(&mut self, clip: Clip) {
        if self.clip == clip {
            return;
        }
        *self = Self::new(clip, self.columns, self.row);
    }

    /// Moves on by `delta`: a looping clip wraps round, any other holds its last frame.
    fn advance(&mut self, delta: Duration) {
        // In `f64`, so at normal speed whole milliseconds stay whole.
        self.timer.tick(delta.mul_f64(f64::from(self.speed)));
        for _ in 0..self.timer.times_finished_this_tick() {
            if self.frame + 1 < self.clip.frames {
                self.frame += 1;
            } else if self.clip.looping {
                self.frame = 0;
            }
        }
    }

    fn atlas_index(&self) -> usize {
        self.row * self.columns + self.clip.start + self.frame
    }
}

/// The clip a unit or monster plays once it falls: by then its `Unit` or `Enemy` is gone.
#[derive(Component, Debug)]
struct DeathClip(Clip);

/// The Town center in the look of its age, plus its ground layer and its burning flames as children. The
/// flames start on different frames so they don't flicker in step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_town_center(
    mut commands: Commands,
    art: Res<Art>,
    buildings: Query<(Entity, &Age), Added<TownCenter>>,
) {
    for (building, &age) in &buildings {
        let look = art.town_center(age);
        commands
            .entity(building)
            .insert((Sprite::from_image(look.image.clone()), look.anchor))
            .with_children(|parent| {
                parent.spawn((
                    Sprite::from_image(look.ground.clone()),
                    look.ground_anchor,
                    Transform::from_xyz(0.0, 0.0, BUILDING_GROUND_Z),
                ));
                for (i, place) in look.flames.iter().enumerate() {
                    let mut flame = ClipPlayer::new(art.burn, art.flame.columns, 0);
                    // Half a cycle apart, shifted a frame every other flame, so neither the two
                    // torches nor the campfire's flames flicker in step.
                    flame.frame = (i * (art.burn.frames / 2) + i / 2) % art.burn.frames;
                    parent.spawn((
                        art.flame.sprite(flame.atlas_index()),
                        art.flame.anchor,
                        Transform::from_translation(place.extend(FLAME_Z)),
                        flame,
                    ));
                }
            });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_monsters(
    mut commands: Commands,
    art: Res<Art>,
    monsters: Query<(Entity, &Enemy, &GroundPosition), Added<Enemy>>,
) {
    for (monster, enemy, position) in &monsters {
        let look = art.monster(enemy.kind);
        let player = ClipPlayer::new(look.clips.walk, look.sheet.columns, facing_row(position.0));
        commands.entity(monster).insert((
            look.sheet.sprite(player.atlas_index()),
            look.sheet.anchor,
            player,
            DeathClip(look.clips.death),
        ));
    }
}

/// Each of the menu's grunts idles where it stands, facing the building. They start on different
/// frames of the clip so they don't sway in step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_lurkers(
    mut commands: Commands,
    art: Res<Art>,
    lurkers: Query<(Entity, &GroundPosition), Added<Lurker>>,
) {
    let grunt = art.monster(MonsterKind::Grunt);
    let idle = grunt.clips.idle;
    for (i, (lurker, position)) in lurkers.iter().enumerate() {
        let mut player = ClipPlayer::new(idle, grunt.sheet.columns, facing_row(position.0));
        player.frame = i % idle.frames;
        commands.entity(lurker).insert((
            grunt.sheet.sprite(player.atlas_index()),
            grunt.sheet.anchor,
            player,
        ));
    }
}

/// A torch flame drawn in the UI, burning like the ones on the building. The UI node sizes it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_torch_icons(
    mut commands: Commands,
    art: Res<Art>,
    icons: Query<Entity, Added<TorchIcon>>,
) {
    for icon in &icons {
        let flame = ClipPlayer::new(art.burn, art.flame.columns, 0);
        commands
            .entity(icon)
            .insert((art.flame.ui_image(flame.atlas_index()), flame));
    }
}

/// Each unit starts idling, facing the way it was spawned facing. They start on different
/// frames so a crowd doesn't sway in step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_units(
    mut commands: Commands,
    art: Res<Art>,
    units: Query<(Entity, &Unit, &Facing), Added<Unit>>,
) {
    for (i, (entity, unit, facing)) in units.iter().enumerate() {
        let look = art.unit(unit.role);
        let idle = look.clips.idle;
        let mut player = ClipPlayer::new(idle, look.sheet.columns, facing_row_of(facing.0));
        player.frame = i % idle.frames;
        commands.entity(entity).insert((
            look.sheet.sprite(player.atlas_index()),
            look.sheet.anchor,
            player,
            DeathClip(look.clips.death),
        ));
    }
}

/// A tree, picked from [`TREE_MIX`] by where it stands so a forest looks the same every time it
/// is drawn, or the ore heap for what the node holds.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_resource_nodes(
    mut commands: Commands,
    art: Res<Art>,
    nodes: Query<(Entity, &ResourceNode, &GroundPosition), Added<ResourceNode>>,
) {
    for (node, resource, position) in &nodes {
        let (sheet, frame) = if resource.kind == ResourceKind::Wood {
            let frame = art.tree_mix.get(tree_pick(position.0)).copied();
            (&art.trees, frame)
        } else {
            (&art.ores, art.ore_frames.frame(resource.kind))
        };
        let Some(frame) = frame else {
            warn!("no art for a {} node", resource.kind.name());
            continue;
        };
        commands
            .entity(node)
            .insert((sheet.sprite(frame), sheet.anchor));
    }
}

/// Which of [`TREE_MIX`] grows at `ground`: the same for the same cell, scattered across a forest.
fn tree_pick(ground: Vec2) -> usize {
    let cell = cell_of(ground);
    let key = u64::from(cell.x.cast_unsigned()) << 32 | u64::from(cell.y.cast_unsigned());
    let roll = SplitMix64::new(key).next_u64() % TREE_MIX.len() as u64;
    usize::try_from(roll).unwrap_or(0)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_farms(mut commands: Commands, art: Res<Art>, farms: Query<(Entity, &Farm), Added<Farm>>) {
    for (entity, farm) in &farms {
        commands
            .entity(entity)
            .insert((art.farm.sprite(art.farm_frame(*farm)), art.farm.anchor));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_farm_progress(art: Res<Art>, mut farms: Query<(&Farm, &mut Sprite), Changed<Farm>>) {
    for (farm, sprite) in &mut farms {
        show_frame(
            sprite.map_unchanged(|sprite| &mut sprite.texture_atlas),
            art.farm_frame(*farm),
        );
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_buildings(
    mut commands: Commands,
    art: Res<Art>,
    buildings: Query<(Entity, &Building), Added<Building>>,
) {
    for (entity, building) in &buildings {
        let sheet = art.structure(building.kind);
        // [`show_buildings`] lines a palisade up with its neighbours this same frame.
        let frame = art.structure_frame(*building, Join::AlongX);
        commands
            .entity(entity)
            .insert((sheet.sprite(frame), sheet.anchor));
    }
}

/// Swaps a site for the finished building, and turns every palisade section to meet the ones next
/// to it. Looks again only when a building is laid out, worked on or gone.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_buildings(
    art: Res<Art>,
    changed: Query<(), Changed<Building>>,
    mut gone: RemovedComponents<Building>,
    mut buildings: Query<(&Building, &GroundPosition, &mut Sprite)>,
) {
    if gone.read().count() == 0 && changed.is_empty() {
        return;
    }
    let palisade: HashSet<IVec2> = buildings
        .iter()
        .filter(|(building, ..)| building.kind == Structure::Palisade)
        .map(|(_, position, _)| cell_of(position.0))
        .collect();
    for (building, position, sprite) in &mut buildings {
        let join = join(cell_of(position.0), &palisade);
        show_frame(
            sprite.map_unchanged(|sprite| &mut sprite.texture_atlas),
            art.structure_frame(*building, join),
        );
    }
}

/// Which way the palisade section on `cell` runs, given every cell that holds one. A section
/// standing alone runs along X.
fn join(cell: IVec2, palisade: &HashSet<IVec2>) -> Join {
    let beside =
        |step: IVec2| palisade.contains(&(cell + step)) || palisade.contains(&(cell - step));
    match (beside(IVec2::X), beside(IVec2::Y)) {
        (true, true) => Join::Corner,
        (false, true) => Join::AlongY,
        (true | false, false) => Join::AlongX,
    }
}

/// Idles, walks, works, fights or lugs its load. Its steps keep up with the pace its skills give it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn pick_unit_clips(
    art: Res<Art>,
    upgrades: Res<Upgrades>,
    mut units: Query<(&Unit, &Route, &mut ClipPlayer)>,
) {
    for (unit, route, mut player) in &mut units {
        let activity = unit.activity(route);
        player.play(art.unit(unit.role).clips.for_activity(activity));
        player.speed = match activity {
            Activity::Walk | Activity::Carry => unit.role.pace(&upgrades),
            Activity::Idle | Activity::Work | Activity::Farm => 1.0,
        };
    }
}

/// Turns every unit and monster the way it last moved or struck. A fallen one keeps the way it fell.
fn turn_figures(mut figures: Query<(&Facing, &mut ClipPlayer)>) {
    for (facing, mut player) in &mut figures {
        player.row = facing_row_of(facing.0);
    }
}

/// The sheet row for a unit facing the ground direction `facing`.
fn facing_row_of(facing: Vec2) -> usize {
    direction_sector(to_screen(facing))
}

/// Walks while it walks, swings while it swings, and idles between two blows.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn pick_monster_clips(
    art: Res<Art>,
    mut monsters: Query<(&Enemy, Option<&Striking>, &mut ClipPlayer)>,
) {
    for (enemy, striking, mut player) in &mut monsters {
        let clips = art.monster(enemy.kind).clips;
        // One at the wall swings, then stands idle until its next swing: switching back to the
        // attack clip starts it from its first frame.
        player.play(match striking {
            Some(striking) if striking.is_swinging() => clips.attack,
            Some(_) => clips.idle,
            None => clips.walk,
        });
    }
}

/// Whoever has just fallen goes down.
fn play_deaths(mut fallen: Query<(&DeathClip, &mut ClipPlayer), Added<Fallen>>) {
    for (death, mut player) in &mut fallen {
        player.play(death.0);
    }
}

/// The sheet row facing a grunt standing at `ground` toward the building's centre.
fn facing_row(ground: Vec2) -> usize {
    facing_row_of(-ground)
}

/// Buckets a screen direction into one of 8 compass sectors, 45 degrees wide and centred on the
/// compass point, in the order the bake lays out a sheet's rows (`scene.DIRECTIONS` in
/// `tools/art-rig/eot/scene.py`): E, NE, N, NW, W, SW, S, SE, angle 0 = +X/east, 90 = +Y/north.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "normalized is in [0, 360), so the division result is in [0, 8) before the modulo"
)]
fn direction_sector(direction: Vec2) -> usize {
    let degrees = direction.y.atan2(direction.x).to_degrees();
    let normalized = (degrees + 360.0) % 360.0;
    (((normalized + 22.5) / 45.0) as usize) % DIRECTIONS
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn advance_clips(
    time: Res<Time>,
    mut players: Query<(&mut ClipPlayer, Option<&mut Sprite>, Option<&mut ImageNode>)>,
) {
    for (mut player, sprite, image) in &mut players {
        player.advance(time.delta());
        let atlas = sprite
            .map(|sprite| sprite.map_unchanged(|sprite| &mut sprite.texture_atlas))
            .or_else(|| image.map(|image| image.map_unchanged(|image| &mut image.texture_atlas)));
        if let Some(atlas) = atlas {
            show_frame(atlas, player.atlas_index());
        }
    }
}

/// Points a sprite's or UI image's atlas at frame `index`. Reads first, so one whose frame hasn't
/// changed isn't flagged as changed.
fn show_frame(mut atlas: Mut<Option<TextureAtlas>>, index: usize) {
    let stale = matches!(&*atlas, Some(atlas) if atlas.index != index);
    if stale && let Some(atlas) = atlas.as_mut() {
        atlas.index = index;
    }
}

fn fade_fallen(mut fallen: Query<(&Fallen, &mut Sprite)>) {
    for (fallen, mut sprite) in &mut fallen {
        let alpha = (fallen.remaining().as_secs_f32() / FALLEN_FADE.as_secs_f32()).min(1.0);
        sprite.color.set_alpha(alpha);
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;

    use super::{
        ClipPlayer, DIRECTIONS, DeathClip, FALLEN_FADE, GROUND_TILE_PX, GROUND_Z, Ground,
        direction_sector, ground_layout, join, keep_ground_under_view, play_deaths, tree_pick,
    };
    use crate::art::testing::{
        figure_rows, flame_frame_size, monster_clips, monster_columns, unit_clips,
    };
    use crate::art::{Join, TREE_MIX};
    use crate::balance::FIGHTER_SWING_SECS;
    use crate::economy::{Activity, Role, VILLAGER_SWING_SECS, VILLAGER_WALK_SPEED_M};
    use crate::menu::TORCH_ICON_SIZE;
    use crate::monsters::{ENEMY_STRIKE_TIME, MonsterKind};
    use crate::nav::cell_centre;
    use crate::run::{FALLEN_LIFETIME, Fallen};

    #[test]
    fn every_figures_sheet_has_a_row_per_direction() {
        assert!(figure_rows().iter().all(|&rows| rows == DIRECTIONS));
    }

    /// Each walk is baked for one speed and one stride (`tools/art-rig/eot/assets/`, `SPEED` and
    /// `CYCLE`); walking any faster or slower slides the feet.
    #[test]
    fn every_unit_and_monster_walks_at_the_pace_its_stride_was_baked_for() {
        for role in Role::ALL {
            let walk = unit_clips(role).for_activity(Activity::Walk);
            assert_eq!(walk.duration(), Duration::from_millis(800), "{role:?}");
        }
        assert!((VILLAGER_WALK_SPEED_M - 1.5).abs() < 1e-6);
        for (kind, cycle_ms, speed) in [
            (MonsterKind::Brute, 1280.0, 0.8),
            (MonsterKind::Scavenger, 2400.0, 1.227),
        ] {
            let walk = monster_clips(kind).walk.duration().as_secs_f32();
            // The manifests round clip rates to 0.1 fps, under 1% of either cycle.
            let drift = (walk * 1000.0 - cycle_ms).abs() / cycle_ms;
            assert!(drift < 0.01, "{kind:?} {walk}");
            assert!((kind.stats().speed - speed).abs() < 1e-3, "{kind:?}");
        }
    }

    /// A fighting unit plays its work clip and lands one blow per loop of it.
    #[test]
    fn a_unit_lands_one_blow_per_swing_of_its_work_clip() {
        for (role, swing) in [
            (Role::Villager, VILLAGER_SWING_SECS),
            (Role::Fighter, FIGHTER_SWING_SECS),
        ] {
            let work = unit_clips(role).for_activity(Activity::Work);
            assert!(
                (work.duration().as_secs_f32() - swing).abs() < 1e-6,
                "{role:?}"
            );
        }
    }

    #[test]
    fn a_palisade_section_lines_up_with_its_neighbours() {
        let cell = IVec2::new(4, 7);
        let with = |steps: &[IVec2]| {
            let cells = steps
                .iter()
                .map(|&step| cell + step)
                .chain([cell])
                .collect();
            join(cell, &cells)
        };
        assert_eq!(with(&[]), Join::AlongX);
        assert_eq!(with(&[IVec2::X, -IVec2::X]), Join::AlongX);
        assert_eq!(with(&[-IVec2::Y]), Join::AlongY);
        assert_eq!(with(&[-IVec2::X, IVec2::Y]), Join::Corner);
        assert_eq!(
            with(&[IVec2::ONE]),
            Join::AlongX,
            "a diagonal is not a neighbour"
        );
    }

    #[test]
    fn the_fallen_play_their_death_clip_at_its_own_speed() {
        let clips = monster_clips(MonsterKind::Brute);
        let mut world = World::new();
        let mut player = ClipPlayer::new(clips.walk, monster_columns(MonsterKind::Brute), 3);
        player.speed = 1.5;
        let fallen = world
            .spawn((player, DeathClip(clips.death), Fallen::new()))
            .id();

        world
            .run_system_once(play_deaths)
            .expect("play_deaths' params are always valid");

        let player = world
            .get::<ClipPlayer>(fallen)
            .expect("it still has its player");
        assert_eq!((player.clip, player.row), (clips.death, 3));
        assert!((player.speed - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_faster_walk_plays_its_clip_faster() {
        let walk = unit_clips(Role::Villager).for_activity(Activity::Walk);
        let mut player = ClipPlayer::new(walk, 1, 0);
        player.speed = 2.0;
        player.advance(walk.frame_time());
        assert_eq!(player.frame, 2);
    }

    #[test]
    fn a_tree_looks_the_same_wherever_its_cell_is_measured_from() {
        let cell = IVec2::new(40, 211);
        let centre = cell_centre(cell);
        let pick = tree_pick(centre);
        assert!(pick < TREE_MIX.len());
        assert_eq!(tree_pick(centre + Vec2::new(0.2, -0.2)), pick);
    }

    #[test]
    fn a_forest_mixes_every_kind_of_tree() {
        let mut seen = [false; TREE_MIX.len()];
        for x in 0..20 {
            for y in 0..20 {
                if let Some(slot) = seen.get_mut(tree_pick(cell_centre(IVec2::new(x, y)))) {
                    *slot = true;
                }
            }
        }
        assert!(seen.iter().all(|&seen| seen), "{seen:?}");
    }

    #[test]
    fn the_menus_torch_draws_every_flame_pixel_as_the_same_whole_square() {
        let cell = flame_frame_size().as_vec2();
        let scale = TORCH_ICON_SIZE / cell;

        assert_eq!(scale.x, scale.y, "{TORCH_ICON_SIZE} for a {cell} frame");
        assert_eq!(scale.x.fract(), 0.0, "{TORCH_ICON_SIZE} for a {cell} frame");
    }

    #[test]
    fn a_strike_lands_as_the_attack_clip_ends() {
        for kind in MonsterKind::ALL {
            let attack = monster_clips(kind).attack;
            assert_eq!(attack.duration(), ENEMY_STRIKE_TIME, "{kind:?}");
        }
    }

    #[test]
    fn the_fallen_finish_dying_before_they_fade() {
        let monsters = MonsterKind::ALL.map(|kind| monster_clips(kind).death);
        let units = Role::ALL.map(|role| unit_clips(role).death);
        for death in monsters.into_iter().chain(units) {
            assert!(!death.looping);
            assert!(death.duration() + FALLEN_FADE <= FALLEN_LIFETIME);
        }
    }

    #[test]
    fn the_ground_covers_the_view_on_the_buildings_tile_lattice() {
        let views = [
            (Vec2::ZERO, Vec2::new(640.0, 360.0)),
            (Vec2::new(511.0, -255.0), Vec2::new(640.0, 360.0)),
            (Vec2::new(-512.0, 256.0), Vec2::new(1920.0, 1080.0)),
            (Vec2::new(7_300.4, -3_650.9), Vec2::new(1_000.0, 2_000.0)),
            (Vec2::new(-90.0, 30.0), Vec2::new(2_560.0, 1_440.0)),
        ];
        for (view_centre, view_half) in views {
            let (centre, size) = ground_layout(view_centre, view_half);
            let reach = (view_centre - centre).abs() + view_half;
            assert!(
                (size / 2.0).cmpge(reach + GROUND_TILE_PX / 2.0).all(),
                "{size:?} round {centre:?} leaves the view {view_centre:?} ± {view_half:?} bare"
            );
            // An even number of whole tiles round a tile corner puts the corners on the
            // lattice through the world origin.
            let tiles = size / GROUND_TILE_PX;
            assert_eq!(tiles % 2.0, Vec2::ZERO, "{tiles:?} tiles");
            let corner = centre / GROUND_TILE_PX;
            assert_eq!(corner, corner.round(), "centred on {centre:?}");
        }
    }

    #[test]
    fn the_ground_follows_the_camera() {
        let mut world = World::new();
        let view = Vec2::new(2_000.0, -700.0);
        let mut projection = OrthographicProjection::default_2d();
        projection.area = Rect::from_center_half_size(Vec2::ZERO, Vec2::new(960.0, 540.0));
        world.spawn((
            Camera2d,
            Transform::from_translation(view.extend(5.0)),
            Projection::Orthographic(projection),
        ));
        let ground = world
            .spawn((
                Ground,
                Sprite::default(),
                Transform::from_xyz(0.0, 0.0, GROUND_Z),
            ))
            .id();

        world
            .run_system_once(keep_ground_under_view)
            .expect("keep_ground_under_view's params are always valid");

        let (centre, size) = ground_layout(view, Vec2::new(960.0, 540.0));
        let transform = world
            .get::<Transform>(ground)
            .expect("the ground has a Transform");
        assert_eq!(transform.translation, centre.extend(GROUND_Z));
        let sprite = world
            .get::<Sprite>(ground)
            .expect("the ground has a Sprite");
        assert_eq!(sprite.custom_size, Some(size));
    }

    #[test]
    fn the_ground_stays_put_while_the_view_stays_within_a_tile() {
        let view_half = Vec2::new(960.0, 540.0);
        let here = ground_layout(Vec2::new(100.0, 50.0), view_half);
        assert_eq!(ground_layout(Vec2::new(-200.0, -100.0), view_half), here);
        assert_ne!(ground_layout(Vec2::new(600.0, 50.0), view_half), here);
    }

    #[test]
    fn direction_sector_matches_the_bakes_row_order() {
        let cases = [
            (Vec2::new(1.0, 0.0), 0),
            (Vec2::new(1.0, 1.0), 1),
            (Vec2::new(0.0, 1.0), 2),
            (Vec2::new(-1.0, 1.0), 3),
            (Vec2::new(-1.0, 0.0), 4),
            (Vec2::new(-1.0, -1.0), 5),
            (Vec2::new(0.0, -1.0), 6),
            (Vec2::new(1.0, -1.0), 7),
        ];
        for (dir, expected) in cases {
            assert_eq!(direction_sector(dir), expected, "for direction {dir:?}");
        }
    }

    #[test]
    fn a_looping_clip_wraps_round_and_a_one_shot_holds_its_last_frame() {
        let clips = monster_clips(MonsterKind::Grunt);
        let (walk, death) = (clips.walk, clips.death);
        let columns = monster_columns(MonsterKind::Grunt);

        let mut player = ClipPlayer::new(walk, columns, 2);
        assert_eq!(player.atlas_index(), 2 * columns + walk.start);
        player.advance(walk.duration());
        assert_eq!(player.frame, 0);
        player.advance(walk.frame_time() * 3);
        assert_eq!(player.atlas_index(), 2 * columns + walk.start + 3);

        player.play(death);
        assert_eq!(player.frame, 0);
        player.advance(death.duration() + Duration::from_secs(1));
        assert_eq!(player.frame, death.frames - 1);
    }
}
